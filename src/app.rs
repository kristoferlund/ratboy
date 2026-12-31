//! App state and the one function that changes it.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use ratatui::layout::Rect;
use ratcn::{
    Toast, ToasterState,
    runtime::{FocusState, KeyCode, KeyEvent, ModalState},
};

use crate::{
    device::{Device, Stage},
    emu::{Button, Emulator},
    library::{self, Game},
    menu::Menu,
    palette::PALETTES,
    store::{SLOTS, Settings, SlotInfo, now},
};

pub mod ids {
    pub const MENU: &str = "menu";
    pub const SLOTS: &str = "slots";
    pub const SETTINGS: &str = "settings";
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
    FullScreen,
    Settings,
    Reset,
    Library,
    Quit,
}

impl MenuItem {
    /// What the menu offers over a game, and over the list of games.
    pub const fn all(playing: bool) -> &'static [Self] {
        if playing {
            &[
                Self::Resume,
                Self::SaveState,
                Self::LoadState,
                Self::FullScreen,
                Self::Settings,
                Self::Reset,
                Self::Library,
                Self::Quit,
            ]
        } else {
            &[Self::Resume, Self::FullScreen, Self::Settings, Self::Quit]
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Resume => "Resume",
            Self::SaveState => "Save state",
            Self::LoadState => "Load state",
            Self::FullScreen => "Full screen",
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
            Self::FullScreen => "F",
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

pub struct State {
    pub focus: FocusState,
    pub modals: ModalState,
    /// The window, as last drawn.
    pub window: Rect,
    /// The screen alone, without the console around it. Not kept: ratboy
    /// always opens on the console.
    pub full_screen: bool,
    pub settings: Settings,
    pub toasts: ToasterState<'static>,

    pub roms_dir: PathBuf,
    pub games: Vec<Game>,
    /// The game under the cursor, by key, so it survives a rescan.
    focused_game: Option<String>,
    pub menu: Menu,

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
    /// The wheel on the home screen, in rows.
    MenuScrolled(isize),
    /// A game picked with the pointer.
    MenuPicked(usize),
    Launch(String),
    LaunchFocused,
    /// Between the console and the screen alone.
    FullScreen,
    /// A key for the console, whatever is on its screen.
    Key(KeyEvent),
    KeyReleased(KeyEvent),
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
        Self {
            focus: FocusState::intent([ids::SCREEN]),
            modals: ModalState::default(),
            window: Rect::default(),
            full_screen: false,
            settings: Settings::load(),
            toasts: ToasterState::new(),
            roms_dir,
            games,
            focused_game,
            menu: Menu::default(),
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

    /// Where the cursor is in the list of games.
    pub fn selected(&self) -> usize {
        self.focused_game
            .as_ref()
            .and_then(|key| self.games.iter().position(|game| &game.key() == key))
            .unwrap_or(0)
    }

    fn select(&mut self, index: usize) {
        if index != self.selected() {
            self.menu.moved();
        }
        self.focused_game = self.games.get(index).map(Game::key);
    }

    /// Move the cursor by `rows`, stopping at either end.
    fn move_by(&mut self, rows: isize) {
        let last = self.games.len().saturating_sub(1);
        self.select(self.selected().saturating_add_signed(rows).min(last));
    }

    /// The emulator is stopped while anything sits over it.
    pub fn running(&self) -> bool {
        self.play.is_some() && self.modals.top().is_none()
    }

    pub fn palette(&self) -> [[u8; 3]; 4] {
        PALETTES[self.settings.palette % PALETTES.len()].shades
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
            // Which it is goes by what is on now, not by what was drawn last: a
            // key pressed as a game starts must not start it again.
            Msg::Key(key) if self.play.is_some() => self.game_key(key),
            Msg::MenuPicked(_) | Msg::MenuScrolled(_) if self.play.is_some() => {}
            // Anything done while the logo shows only hurries it along.
            Msg::Key(_) | Msg::MenuPicked(_) | Msg::MenuScrolled(_) if self.menu.booting() => {
                self.menu.skip_boot();
                self.silence();
            }
            Msg::Key(key) if key.modifiers.any() => {}
            Msg::Key(key) => self.menu_key(key),
            Msg::MenuScrolled(rows) => self.move_by(rows),
            Msg::MenuPicked(index) => {
                self.select(index);
                self.update(Msg::LaunchFocused);
            }
            Msg::Launch(key) => self.launch(Path::new(&key)),
            Msg::LaunchFocused => {
                if let Some(game) = self.games.get(self.selected()) {
                    let path = game.path.clone();
                    self.launch(&path);
                }
            }
            Msg::FullScreen => self.toggle_full_screen(),
            Msg::KeyReleased(key) => {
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
                self.settings.detail = match index {
                    0 => None,
                    1 => Some(crate::store::Detail::Standard),
                    _ => Some(crate::store::Detail::High),
                };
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
        self.focus = FocusState::intent([ids::SCREEN]);
    }

    /// How the window is laid out now.
    pub fn stage(&self) -> Stage {
        let sharp = self.settings.scaling == crate::store::Scaling::Sharp;
        Stage::new(self.window, self.settings.detail(), self.full_screen, sharp)
    }

    /// Whether the window has room for the console. Without it the screen is
    /// alone either way.
    pub fn console_fits(&self) -> bool {
        Device::in_window(self.window, self.settings.detail()).is_some()
    }

    fn toggle_full_screen(&mut self) {
        if self.console_fits() {
            self.full_screen = !self.full_screen;
        } else {
            self.toast(
                Toast::info("No room for the console").with_description("Make the window bigger."),
            );
        }
    }

    /// Let `time` pass on the home screen, and play what is heard meanwhile.
    pub fn animate(&mut self, time: Duration) {
        for sound in self.menu.advance(time) {
            if let Some(audio) = &self.audio
                && self.settings.sound
            {
                audio.play(sound.samples());
            }
        }
    }

    /// Whether `button` is pressed, to light it on the console.
    pub fn lit(&self, button: Button) -> bool {
        self.play.as_ref().map_or_else(
            || self.menu.lit(button),
            |play| play.held.contains_key(&button),
        )
    }

    fn persist_settings(&mut self) {
        if self.settings.save().is_err() {
            self.toast(Toast::warning("Couldn't save settings"));
        }
    }

    fn launch(&mut self, path: &Path) {
        let _ = self.leave_game();
        // Leaving a game goes back to the list, not through the logo again.
        self.menu.skip_boot();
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
        let saved_ram = store.battery();
        self.start(game, emu, saved_ram);
    }

    /// Put a loaded game on the screen.
    pub(crate) fn start(&mut self, game: Game, mut emu: Emulator, saved_ram: Option<Vec<u8>>) {
        self.play = Some(Play {
            game,
            frame: emu.frame().to_vec(),
            emu,
            turbo: false,
            fps: 0,
            frames_this_second: 0,
            second_started: Instant::now(),
            held: HashMap::new(),
            saved_ram,
            last_autosave: Instant::now(),
            save_failing: false,
        });
        self.close_dialogs();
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
        self.focus = FocusState::intent([ids::SCREEN]);
        failed
    }

    fn menu(&mut self, item: MenuItem) {
        match item {
            MenuItem::Resume => self.close_dialogs(),
            MenuItem::SaveState => self.open_slots(SlotMode::Save),
            MenuItem::LoadState => self.open_slots(SlotMode::Load),
            MenuItem::FullScreen => {
                self.close_dialogs();
                self.toggle_full_screen();
            }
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

    /// The console's buttons on the home screen: up and down a game at a
    /// time and around the ends, left and right several, A or Start to play.
    fn menu_key(&mut self, key: KeyEvent) {
        const PAGE: isize = 5;
        let last = self.games.len().saturating_sub(1);
        let button = match key.code {
            KeyCode::Home => return self.select(0),
            KeyCode::End => return self.select(last),
            KeyCode::Esc => return self.update(Msg::OpenMenu),
            KeyCode::F(2) => return self.update(Msg::OpenSettings),
            KeyCode::PageUp => Some(Button::Left),
            KeyCode::PageDown => Some(Button::Right),
            KeyCode::Char(' ') => Some(Button::A),
            code => button_for(code),
        };
        let Some(button) = button else {
            return;
        };
        self.menu.press(button);
        match button {
            Button::Up if self.selected() == 0 => self.select(last),
            Button::Up => self.move_by(-1),
            Button::Down if self.selected() == last => self.select(0),
            Button::Down => self.move_by(1),
            Button::Left => self.move_by(-PAGE),
            Button::Right => self.move_by(PAGE),
            Button::A | Button::Start => self.update(Msg::LaunchFocused),
            Button::B | Button::Select => {}
        }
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
