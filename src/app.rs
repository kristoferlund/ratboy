//! App state and the one function that changes it.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

use ratcn::{
    InputState, Toast, ToasterState,
    runtime::{FocusState, KeyCode, KeyEvent, ModalState},
};

use crate::{
    emu::{Button, Emulator},
    library::{self, Game},
    palette::PALETTES,
    store::{SLOTS, Settings, SlotInfo, now},
};

pub mod ids {
    pub const MENU: &str = "menu";
    pub const SLOTS: &str = "slots";
    pub const SETTINGS: &str = "settings";
    pub const GAMES: &str = "games";
    pub const SEARCH: &str = "search";
    pub const SCREEN: &str = "screen";
}

/// How long a press counts as held when the terminal never says it was let
/// go. Long enough to bridge the usual delay before key repeat starts
/// (500–660 ms), so a held direction does not stutter.
const HOLD_FIRST: Duration = Duration::from_millis(600);
/// How long a repeat keeps it held: a little over a typical repeat interval.
const HOLD_REPEAT: Duration = Duration::from_millis(90);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    Resume,
    SaveState,
    LoadState,
    Settings,
    Reset,
    Library,
    Quit,
}

impl MenuItem {
    pub const ALL: [Self; 7] = [
        Self::Resume,
        Self::SaveState,
        Self::LoadState,
        Self::Settings,
        Self::Reset,
        Self::Library,
        Self::Quit,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Resume => "Resume",
            Self::SaveState => "Save state",
            Self::LoadState => "Load state",
            Self::Settings => "Settings",
            Self::Reset => "Reset",
            Self::Library => "Back to library",
            Self::Quit => "Quit",
        }
    }

    pub const fn shortcut(self) -> &'static str {
        match self {
            Self::Resume => "Esc",
            Self::SaveState => "F5",
            Self::LoadState => "F9",
            Self::Settings => "F2",
            Self::Reset | Self::Library => "",
            Self::Quit => "Ctrl+C",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotMode {
    Save,
    Load,
}

/// The game being played.
pub struct Play {
    pub game: Game,
    pub emu: Emulator,
    pub frame: Vec<u8>,
    pub turbo: bool,
    /// Frames shown in the last whole second.
    pub fps: u32,
    frames_this_second: u32,
    second_started: Instant,
    /// Buttons held, and until when when the terminal reports no releases.
    held: HashMap<Button, Option<Instant>>,
    /// The battery RAM last written, so autosave writes only changes.
    saved_ram: Option<Vec<u8>>,
    last_autosave: Instant,
    save_failing: bool,
}

/// How often a changed battery save is written while playing, so a closed
/// window or a crash loses at most this much.
const AUTOSAVE: Duration = Duration::from_secs(5);

/// A title screen to render in the background, and what came of it.
struct PreviewJob {
    key: String,
    path: PathBuf,
    palette: [[u8; 3]; 4],
}

enum PreviewResult {
    Done(String, Option<Vec<u8>>),
    /// Passed over for a newer request; asked again if focused again.
    Skipped(String),
}

/// Renders title screens off the UI thread, always the most recent request
/// first, so sweeping through a list of new games never stalls the screen.
fn preview_worker() -> (Sender<PreviewJob>, Receiver<PreviewResult>) {
    let (job_tx, job_rx) = mpsc::channel::<PreviewJob>();
    let (result_tx, result_rx) = mpsc::channel();
    thread::spawn(move || {
        while let Ok(mut job) = job_rx.recv() {
            while let Ok(newer) = job_rx.try_recv() {
                if result_tx.send(PreviewResult::Skipped(job.key)).is_err() {
                    return;
                }
                job = newer;
            }
            let shot = title_screen(&job.path, job.palette);
            if result_tx.send(PreviewResult::Done(job.key, shot)).is_err() {
                return;
            }
        }
    });
    (job_tx, result_rx)
}

pub struct State {
    pub focus: FocusState,
    pub modals: ModalState,
    pub settings: Settings,
    pub toasts: ToasterState<'static>,

    pub roms_dir: PathBuf,
    pub games: Vec<Game>,
    pub search: InputState,
    pub focused_game: Option<String>,
    pub games_scroll: usize,
    /// Screenshots the library has read, by game key.
    pub previews: HashMap<String, Option<Vec<u8>>>,
    previews_pending: HashSet<String>,
    preview_jobs: Sender<PreviewJob>,
    preview_results: Receiver<PreviewResult>,

    pub play: Option<Play>,
    pub menu_focus: Option<MenuItem>,
    pub slot_mode: SlotMode,
    pub slot_cursor: usize,
    pub slots: [Option<SlotInfo>; SLOTS],
    /// Whether the terminal reports key releases, learned from the first one.
    pub releases: bool,
    /// The speakers, when there are any. Set by the binary; tools leave it
    /// empty and run silent.
    pub audio: Option<crate::audio::Audio>,
    pub quit: bool,
    started: Instant,
}

#[derive(Clone)]
pub enum Msg {
    Focus(FocusState),
    Search(InputState),
    GameFocused(String, usize),
    GamesScrolled(usize),
    Launch(String),
    LaunchFocused,
    /// Enter in the search: on to the first match.
    SearchDone,
    GameKey(KeyEvent),
    GameKeyReleased(KeyEvent),
    OpenMenu,
    /// The focused menu item, and the list's scroll offset, which a menu
    /// this short never needs.
    MenuFocused(MenuItem, usize),
    Menu(MenuItem),
    OpenSlots(SlotMode),
    SlotCursor(usize),
    SlotChosen(usize),
    OpenSettings,
    Palette(usize),
    Scaling(usize),
    Turbo(usize),
    ShowFps(bool),
    Sound(bool),
    Detail(usize),
    CloseDialog,
}

/// Fast-forward speeds the settings offer.
pub const TURBO_SPEEDS: [u8; 4] = [2, 3, 4, 8];

impl State {
    pub fn new(roms_dir: PathBuf) -> Self {
        let games = library::scan(&roms_dir);
        let focused_game = games.first().map(Game::key);
        let (preview_jobs, preview_results) = preview_worker();
        Self {
            focus: FocusState::intent([ids::GAMES]),
            previews_pending: HashSet::new(),
            preview_jobs,
            preview_results,
            modals: ModalState::default(),
            settings: Settings::load(),
            toasts: ToasterState::new(),
            roms_dir,
            games,
            search: InputState::default(),
            focused_game,
            games_scroll: 0,
            previews: HashMap::new(),
            play: None,
            menu_focus: Some(MenuItem::Resume),
            slot_mode: SlotMode::Save,
            slot_cursor: 0,
            slots: [None, None, None],
            releases: false,
            audio: None,
            quit: false,
            started: Instant::now(),
        }
    }

    /// Time since start, the clock toasts are kept on.
    pub fn clock(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn toast(&mut self, toast: Toast<'static>) {
        let now = self.clock();
        self.toasts.push(toast, now);
    }

    /// The games the search leaves visible.
    pub fn visible_games(&self) -> Vec<&Game> {
        let needle = self.search.value().trim().to_lowercase();
        self.games
            .iter()
            .filter(|game| needle.is_empty() || game.title.to_lowercase().contains(&needle))
            .collect()
    }

    pub fn focused_game(&self) -> Option<&Game> {
        let visible = self.visible_games();
        self.focused_game
            .as_ref()
            .and_then(|key| visible.iter().find(|game| &game.key() == key).copied())
            .or_else(|| visible.first().copied())
    }

    /// Move focus to the game list, onto the first match when `first`.
    fn focus_list(&mut self, first: bool) {
        if first {
            self.focused_game = self.visible_games().first().map(|game| game.key());
            self.games_scroll = 0;
        }
        self.focus = FocusState::intent([ids::GAMES]);
    }

    fn in_search(&self) -> bool {
        self.focus
            .path()
            .first()
            .is_some_and(|id| id.as_str() == ids::SEARCH)
    }

    /// A key the app takes before the components see it: Up on the first
    /// game, which the list would answer by staying put, moves up into the
    /// search. Returns whether it took the key.
    pub fn intercept_key(&mut self, key: KeyEvent) -> bool {
        if self.play.is_some()
            || self.modals.top().is_some()
            || key.modifiers.any()
            || key.code != KeyCode::Up
            || self.in_search()
        {
            return false;
        }
        let first = self.visible_games().first().map(|game| game.key());
        let on_first = first.is_none() || self.focused_game().map(Game::key) == first;
        if on_first {
            self.focus = FocusState::intent([ids::SEARCH]);
        }
        on_first
    }

    /// A key nothing on screen answered: the library's moves between the
    /// search and the list. Returns whether it did anything.
    pub fn unhandled_key(&mut self, key: KeyEvent) -> bool {
        if self.play.is_some() || self.modals.top().is_some() || key.modifiers.any() {
            return false;
        }
        let in_search = self.in_search();
        match key.code {
            KeyCode::Down if in_search => {
                self.focus_list(true);
                true
            }
            // Esc gives up the search and returns to the whole list.
            KeyCode::Esc if in_search => {
                self.search = InputState::default();
                self.focus_list(false);
                true
            }
            _ => false,
        }
    }

    /// The emulator is stopped while anything sits over it.
    pub fn running(&self) -> bool {
        self.play.is_some() && self.modals.top().is_none()
    }

    pub fn palette(&self) -> [[u8; 3]; 4] {
        PALETTES[self.settings.palette % PALETTES.len()].shades
    }

    /// Load the screenshot for the focused game, once.
    /// Ask for the focused game's title screen, once: the cover art the
    /// library shows, the same whatever was last played.
    pub fn ensure_preview(&mut self) {
        let Some(game) = self.focused_game() else {
            return;
        };
        let key = game.key();
        if self.previews.contains_key(&key) || self.previews_pending.contains(&key) {
            return;
        }
        let job = PreviewJob {
            key: key.clone(),
            path: game.path.clone(),
            palette: self.palette(),
        };
        if self.preview_jobs.send(job).is_ok() {
            self.previews_pending.insert(key);
        }
    }

    /// Take in finished title screens. Returns whether any arrived.
    pub fn poll_previews(&mut self) -> bool {
        let mut arrived = false;
        while let Ok(result) = self.preview_results.try_recv() {
            match result {
                PreviewResult::Done(key, shot) => {
                    self.previews_pending.remove(&key);
                    self.previews.insert(key, shot);
                    arrived = true;
                }
                PreviewResult::Skipped(key) => {
                    self.previews_pending.remove(&key);
                }
            }
        }
        arrived
    }

    /// Whether title screens are still being rendered.
    pub fn previews_pending(&self) -> bool {
        !self.previews_pending.is_empty()
    }

    /// Write the battery save if it changed and a while has passed.
    pub fn autosave(&mut self) {
        if let Some(play) = &self.play
            && play.last_autosave.elapsed() >= AUTOSAVE
        {
            self.flush_battery();
        }
    }

    /// Write the battery save now, if it changed since the last write.
    fn flush_battery(&mut self) {
        let Some(play) = &mut self.play else {
            return;
        };
        play.last_autosave = Instant::now();
        let Some(ram) = play.emu.battery_ram() else {
            return;
        };
        if play.saved_ram.as_ref() == Some(&ram) {
            return;
        }
        if play.game.store().save_battery(&ram).is_ok() {
            play.saved_ram = Some(ram);
            play.save_failing = false;
        } else if !std::mem::replace(&mut play.save_failing, true) {
            // Once per run of failures, not every few seconds.
            self.toast(Toast::warning("Couldn't write the save"));
        }
    }

    pub fn update(&mut self, msg: Msg) {
        match msg {
            // While playing with nothing open, the game keeps the keyboard:
            // a click on the Menu button must not leave it deaf after the
            // menu closes.
            Msg::Focus(_) if self.running() => {}
            Msg::Focus(focus) => self.focus = focus,
            Msg::Search(search) => {
                self.search = search;
                self.games_scroll = 0;
            }
            Msg::GameFocused(key, scroll) => {
                self.focused_game = Some(key);
                self.games_scroll = scroll;
            }
            Msg::GamesScrolled(scroll) => self.games_scroll = scroll,
            Msg::Launch(key) => self.launch(Path::new(&key)),
            Msg::SearchDone => self.focus_list(true),
            Msg::LaunchFocused => {
                if let Some(game) = self.focused_game() {
                    let path = game.path.clone();
                    self.launch(&path);
                }
            }
            Msg::GameKey(key) => self.game_key(key),
            Msg::GameKeyReleased(key) => {
                self.releases = true;
                if let (Some(button), Some(play)) = (button_for(key.code), self.play.as_mut()) {
                    play.held.remove(&button);
                    play.emu.set_button(button, false);
                }
            }
            Msg::OpenMenu => {
                self.flush_battery();
                self.release_all();
                self.menu_focus = Some(MenuItem::Resume);
                self.open(ids::MENU);
            }
            Msg::MenuFocused(item, _) => self.menu_focus = Some(item),
            Msg::Menu(item) => self.menu(item),
            Msg::OpenSlots(mode) => self.open_slots(mode),
            Msg::SlotCursor(slot) => self.slot_cursor = slot,
            Msg::SlotChosen(slot) => self.slot_chosen(slot),
            Msg::OpenSettings => {
                self.release_all();
                self.open(ids::SETTINGS);
            }
            Msg::Palette(index) => {
                self.settings.palette = index;
                let shades = self.palette();
                if let Some(play) = &mut self.play {
                    play.emu.set_palette(shades);
                    // Show the new colors on the paused game behind the dialog.
                    play.emu.run_frame();
                    play.frame = play.emu.frame().to_vec();
                }
                self.persist_settings();
            }
            Msg::Scaling(index) => {
                self.settings.scaling = if index == 0 {
                    crate::store::Scaling::Fit
                } else {
                    crate::store::Scaling::Sharp
                };
                self.persist_settings();
            }
            Msg::Turbo(index) => {
                self.settings.turbo = TURBO_SPEEDS[index.min(TURBO_SPEEDS.len() - 1)];
                self.persist_settings();
            }
            Msg::Detail(index) => {
                self.settings.detail = Some(if index == 0 {
                    crate::store::Detail::Standard
                } else {
                    crate::store::Detail::High
                });
                self.persist_settings();
            }
            Msg::Sound(on) => {
                self.settings.sound = on;
                self.silence();
                self.persist_settings();
            }
            Msg::ShowFps(show) => {
                self.settings.show_fps = show;
                self.persist_settings();
            }
            Msg::CloseDialog => self.close_dialogs(),
        }
    }

    fn open(&mut self, id: &'static str) {
        self.close_dialogs();
        self.modals
            .open(id, &mut self.focus)
            .expect("dialogs are opened one at a time");
    }

    fn close_dialogs(&mut self) {
        while self.modals.top().is_some() {
            self.modals.close(&mut self.focus);
        }
        if self.play.is_some() {
            self.focus = FocusState::intent([ids::SCREEN]);
        }
    }

    fn persist_settings(&mut self) {
        if self.settings.save().is_err() {
            self.toast(Toast::warning("Couldn't save settings"));
        }
    }

    fn launch(&mut self, path: &Path) {
        let _ = self.leave_game();
        let Some(game) = Game::read(path) else {
            self.toast(
                Toast::error("Not a Game Boy ROM").with_description(path.display().to_string()),
            );
            return;
        };
        let rom = match fs::read(path) {
            Ok(rom) => rom,
            Err(error) => {
                self.toast(
                    Toast::error("Couldn't read the ROM").with_description(error.to_string()),
                );
                return;
            }
        };
        let store = game.store();
        let mut emu = match Emulator::new(&rom, store.battery().as_deref()) {
            Ok(emu) => emu,
            Err(error) => {
                self.toast(Toast::error("Couldn't start the game").with_description(error));
                return;
            }
        };
        emu.set_palette(self.palette());
        let mut meta = store.meta();
        meta.last_played = Some(now());
        let _ = store.save_meta(&meta);
        self.play = Some(Play {
            game,
            frame: emu.frame().to_vec(),
            emu,
            turbo: false,
            fps: 0,
            frames_this_second: 0,
            second_started: Instant::now(),
            held: HashMap::new(),
            saved_ram: store.battery(),
            last_autosave: Instant::now(),
            save_failing: false,
        });
        self.close_dialogs();
        self.focus = FocusState::default();
    }

    /// Write the battery save and a screenshot, and drop the running game.
    /// Returns whether writing failed, for a caller that can no longer show
    /// a toast.
    pub fn leave_game(&mut self) -> bool {
        self.silence();
        let Some(mut play) = self.play.take() else {
            return false;
        };
        let store = play.game.store();
        let mut failed = false;
        if let Some(ram) = play.emu.battery_ram() {
            failed |= store.save_battery(&ram).is_err();
        }
        failed |= store.save_screenshot(&play.frame).is_err();
        if failed {
            self.toast(Toast::warning("Couldn't write the save"));
        }
        let key = play.game.key();
        // Rescan so the library shows the game as just played, at the top.
        self.games = library::scan(&self.roms_dir);
        self.focused_game = Some(key);
        self.games_scroll = 0;
        self.focus = FocusState::intent([ids::GAMES]);
        failed
    }

    fn menu(&mut self, item: MenuItem) {
        match item {
            MenuItem::Resume => self.close_dialogs(),
            MenuItem::SaveState => self.open_slots(SlotMode::Save),
            MenuItem::LoadState => self.open_slots(SlotMode::Load),
            MenuItem::Settings => self.open(ids::SETTINGS),
            MenuItem::Reset => {
                self.close_dialogs();
                self.silence();
                if let Some(play) = &mut self.play {
                    play.emu.reset();
                    play.emu
                        .set_palette(PALETTES[self.settings.palette % PALETTES.len()].shades);
                }
                self.toast(Toast::info("Game reset"));
            }
            MenuItem::Library => {
                self.close_dialogs();
                let _ = self.leave_game();
            }
            MenuItem::Quit => self.quit = true,
        }
    }

    fn open_slots(&mut self, mode: SlotMode) {
        let Some(play) = &self.play else {
            return;
        };
        let store = play.game.store();
        self.slots = std::array::from_fn(|slot| store.slot(slot));
        self.slot_mode = mode;
        // Start on the slot most worth acting on: the newest save to load, or
        // the first free one (else the oldest) to save into.
        let newest = (0..SLOTS)
            .filter(|&s| self.slots[s].is_some())
            .max_by_key(|&s| self.slots[s].as_ref().map_or(0, |info| info.saved_at));
        self.slot_cursor = match mode {
            SlotMode::Load => newest.unwrap_or(0),
            SlotMode::Save => (0..SLOTS)
                .find(|&s| self.slots[s].is_none())
                .or_else(|| {
                    (0..SLOTS)
                        .min_by_key(|&s| self.slots[s].as_ref().map_or(0, |info| info.saved_at))
                })
                .unwrap_or(0),
        };
        self.release_all();
        self.open(ids::SLOTS);
    }

    fn slot_chosen(&mut self, slot: usize) {
        let mode = self.slot_mode;
        let Some(play) = &mut self.play else {
            return;
        };
        let store = play.game.store();
        let toast = match mode {
            SlotMode::Save => match play.emu.save_state() {
                Ok(state) => match store.save_slot(slot, &state, &play.frame) {
                    Ok(()) => Toast::success(format!("Saved to slot {}", slot + 1)),
                    Err(error) => Toast::error("Couldn't save").with_description(error.to_string()),
                },
                Err(error) => Toast::error("Couldn't save").with_description(error),
            },
            SlotMode::Load => match store.slot_state(slot) {
                None => Toast::info(format!("Slot {} is empty", slot + 1)),
                Some(state) => match play.emu.load_state(&state) {
                    Ok(()) => {
                        play.emu.run_frame();
                        let _ = play.emu.take_audio();
                        play.frame = play.emu.frame().to_vec();
                        Toast::success(format!("Loaded slot {}", slot + 1))
                    }
                    Err(error) => Toast::error("Couldn't load").with_description(error),
                },
            },
        };
        self.silence();
        self.close_dialogs();
        self.toast(toast);
    }

    fn game_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => return self.update(Msg::OpenMenu),
            KeyCode::F(5) => return self.update(Msg::OpenSlots(SlotMode::Save)),
            KeyCode::F(9) => return self.update(Msg::OpenSlots(SlotMode::Load)),
            KeyCode::F(2) => return self.update(Msg::OpenSettings),
            KeyCode::Tab => {
                if let Some(play) = &mut self.play {
                    play.turbo = !play.turbo;
                }
                return;
            }
            _ => {}
        }
        let releases = self.releases;
        let (Some(button), Some(play)) = (button_for(key.code), self.play.as_mut()) else {
            return;
        };
        // Without releases, a press holds for a moment and each repeat holds
        // it a moment longer.
        let until = (!releases).then(|| {
            let hold = if play.held.contains_key(&button) {
                HOLD_REPEAT
            } else {
                HOLD_FIRST
            };
            Instant::now() + hold
        });
        play.held.insert(button, until);
        play.emu.set_button(button, true);
    }

    /// Stop whatever sound is queued, after a jump in the game.
    fn silence(&self) {
        if let Some(audio) = &self.audio {
            audio.clear();
        }
    }

    fn release_all(&mut self) {
        if let Some(play) = &mut self.play {
            for (button, _) in play.held.drain() {
                play.emu.set_button(button, false);
            }
        }
    }

    /// Let go of buttons whose guessed hold has run out.
    pub fn expire_holds(&mut self, now: Instant) {
        if let Some(play) = &mut self.play {
            let expired: Vec<Button> = play
                .held
                .iter()
                .filter(|(_, until)| until.is_some_and(|until| until <= now))
                .map(|(button, _)| *button)
                .collect();
            for button in expired {
                play.held.remove(&button);
                play.emu.set_button(button, false);
            }
        }
    }

    /// When the next guessed hold runs out.
    pub fn next_hold_expiry(&self) -> Option<Instant> {
        self.play.as_ref()?.held.values().flatten().min().copied()
    }

    /// Run one display frame's worth of emulation: one frame, or several
    /// while fast-forwarding.
    pub fn tick(&mut self) {
        if !self.running() {
            return;
        }
        let turbo = self.settings.turbo;
        let Some(play) = &mut self.play else {
            return;
        };
        let frames = if play.turbo { turbo } else { 1 };
        for _ in 0..frames {
            play.emu.run_frame();
        }
        play.frame.clear();
        play.frame.extend_from_slice(play.emu.frame());
        let samples = play.emu.take_audio();
        if let Some(audio) = &self.audio {
            // Turbo would play the music sped up into a squeal: mute it.
            if self.settings.sound && !play.turbo {
                audio.push(&samples);
            } else {
                audio.clear();
            }
        }
        play.frames_this_second += 1;
        if play.second_started.elapsed() >= Duration::from_secs(1) {
            play.fps = play.frames_this_second;
            play.frames_this_second = 0;
            play.second_started = Instant::now();
        }
    }
}

/// What a game shows a few seconds after power-on, for a library preview of
/// a game that has never been played. Emulation runs far faster than real
/// time, so this costs a blink.
fn title_screen(path: &Path, palette: [[u8; 3]; 4]) -> Option<Vec<u8>> {
    // Past the boot animation, and long enough for most games to reach
    // their title.
    const SECONDS: usize = 7;
    let rom = fs::read(path).ok()?;
    let mut emu = Emulator::new(&rom, None).ok()?;
    emu.set_palette(palette);
    for _ in 0..SECONDS * 60 {
        emu.run_frame();
    }
    Some(emu.frame().to_vec())
}

/// The console button a key plays.
pub const fn button_for(code: KeyCode) -> Option<Button> {
    Some(match code {
        KeyCode::Up | KeyCode::Char('w' | 'W') => Button::Up,
        KeyCode::Down | KeyCode::Char('s' | 'S') => Button::Down,
        KeyCode::Left | KeyCode::Char('a' | 'A') => Button::Left,
        KeyCode::Right | KeyCode::Char('d' | 'D') => Button::Right,
        KeyCode::Char('x' | 'X' | 'k' | 'K') => Button::A,
        KeyCode::Char('z' | 'Z' | 'j' | 'J') => Button::B,
        KeyCode::Enter => Button::Start,
        KeyCode::Backspace => Button::Select,
        _ => return None,
    })
}
