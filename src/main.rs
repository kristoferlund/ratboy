//! ratboy: a Game Boy emulator for the terminal, built with ratcn.

use std::{
    io::{self, Write as _},
    path::PathBuf,
    process::ExitCode,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use ratboy::{
    app::{Msg, State},
    store,
};
use ratcn::{
    Theme,
    runtime::Event,
    terminal::{Session, SessionEvent, SessionOptions, termina},
};

/// The Game Boy's frame rate: 4194304 Hz / 70224 cycles per frame.
const FRAME: Duration = Duration::from_nanos(16_742_706);

fn main() -> ExitCode {
    let arg = std::env::args_os().nth(1).map(PathBuf::from);
    if arg
        .as_ref()
        .is_some_and(|arg| arg == "-h" || arg == "--help")
    {
        println!(
            "Usage: ratboy [ROM or folder of ROMs]\n\nWithout an argument, ROMs are read from {}.",
            store::default_roms_dir().display()
        );
        return ExitCode::SUCCESS;
    }
    if arg
        .as_ref()
        .is_some_and(|arg| arg == "-V" || arg == "--version")
    {
        println!("ratboy {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let (dir, launch) = match arg {
        Some(path) if path.is_file() => {
            // A bare file name has an empty parent: that means here.
            let dir = path
                .parent()
                .filter(|dir| !dir.as_os_str().is_empty())
                .map_or_else(|| PathBuf::from("."), PathBuf::from);
            (dir, Some(path))
        }
        Some(path) => (path, None),
        None => (store::default_roms_dir(), None),
    };
    match run(dir, launch) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "ratboy: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Points stdout at /dev/null until dropped.
///
/// The emulator core prints diagnostics straight to stdout, which would
/// scribble over the screen. With stdout elsewhere the terminal session opens
/// `/dev/tty` for itself, so the UI is unaffected and the chatter vanishes.
struct QuietStdout(libc::c_int);

impl QuietStdout {
    fn new() -> Option<Self> {
        // SAFETY: plain descriptor calls on stdout and a file opened here; the
        // saved copy is restored and closed in `drop`.
        unsafe {
            let saved = libc::dup(libc::STDOUT_FILENO);
            let null = libc::open(c"/dev/null".as_ptr(), libc::O_WRONLY);
            if saved < 0 || null < 0 {
                return None;
            }
            libc::dup2(null, libc::STDOUT_FILENO);
            libc::close(null);
            Some(Self(saved))
        }
    }
}

impl Drop for QuietStdout {
    fn drop(&mut self) {
        // SAFETY: restores the descriptor saved in `new`.
        unsafe {
            libc::dup2(self.0, libc::STDOUT_FILENO);
            libc::close(self.0);
        }
    }
}

/// Set by SIGHUP and SIGTERM — a closed window, a logout, a `kill` — so the
/// loop can stop and save instead of dying with the game unsaved.
static SHUTDOWN: AtomicBool = AtomicBool::new(false);

extern "C" fn request_shutdown(_: libc::c_int) {
    SHUTDOWN.store(true, Ordering::Relaxed);
}

fn run(dir: PathBuf, launch: Option<PathBuf>) -> io::Result<()> {
    let _quiet = QuietStdout::new();
    // SAFETY: the handler only stores to an atomic, which is signal-safe.
    unsafe {
        let handler = request_shutdown as extern "C" fn(libc::c_int) as libc::sighandler_t;
        libc::signal(libc::SIGHUP, handler);
        libc::signal(libc::SIGTERM, handler);
    }
    let mut state = State::new(dir);
    // Before the terminal session: a sound system that prints while it
    // opens prints to the shell, not over the UI.
    state.audio = ratboy::audio::Audio::open();
    if let Some(path) = launch {
        state.update(Msg::Launch(path.to_string_lossy().into_owned()));
    }
    let mut session = match Session::open(SessionOptions::new().mouse().paste().key_releases()) {
        Ok(session) => session,
        Err(error) => {
            let _ = state.leave_game();
            return Err(error);
        }
    };
    let result = drive(&mut state, &mut session);
    // Whatever ended the loop — quit, a closed terminal, an I/O error — save
    // first: restoring a terminal that has gone away can panic, and the game
    // must be on disk before that is attempted.
    let failed = state.leave_game();
    drop(session);
    if failed {
        // Not `eprintln!`, which panics when stderr is a closed terminal.
        let _ = writeln!(
            io::stderr(),
            "ratboy: couldn't write the save for the last game"
        );
    }
    result
}

/// Draw, wait, route, and run the game, until the player quits or the
/// terminal goes away.
fn drive(state: &mut State, session: &mut Session) -> io::Result<()> {
    let mut ratcn = ratboy::runtime();
    let theme = Theme::default_dark();

    let mut next_frame = Instant::now();
    let (mut last_menu_frame, mut next_menu_frame) = (next_frame, next_frame);
    let mut stale = true;
    let mut title = String::new();
    loop {
        if SHUTDOWN.load(Ordering::Relaxed) {
            return Ok(());
        }
        let now = Instant::now();
        state.expire_holds(now);
        state.autosave();
        if state.running() {
            // Catch up on missed frames, but never by more than a few: after a
            // stall the game resumes instead of racing.
            let mut ran = 0;
            while next_frame <= now && ran < 4 {
                state.tick();
                next_frame += FRAME;
                ran += 1;
                stale = true;
            }
            if next_frame <= now {
                next_frame = now + FRAME;
            }
        } else {
            next_frame = now;
        }
        if state.play.is_none() && now >= next_menu_frame {
            // Never by more than a few frames, so a stall does not skip the
            // logo.
            state.animate((now - last_menu_frame).min(Duration::from_millis(100)));
            last_menu_frame = now;
            next_menu_frame = now + state.menu.frame();
            stale = true;
        }
        if state.toasts.prune_expired(state.clock()) {
            stale = true;
        }

        if stale {
            session.terminal_mut().draw(|frame| {
                let area = frame.area();
                ratboy::draw(&mut ratcn, state, &theme, frame.buffer_mut(), area);
            })?;
            session.set_pointer_shape(ratcn.pointer_shape())?;
            let wanted = state.play.as_ref().map_or_else(
                || "ratboy".to_owned(),
                |play| format!("{} · ratboy", play.game.title),
            );
            if wanted != title {
                session.set_title(&wanted)?;
                title = wanted;
            }
            stale = false;
        }

        let mut wait: Option<Duration> = None;
        let mut sooner =
            |deadline: Duration| wait = Some(wait.map_or(deadline, |w| w.min(deadline)));
        if state.running() {
            sooner(next_frame.saturating_duration_since(Instant::now()));
        }
        if let Some(expiry) = state.next_hold_expiry() {
            sooner(expiry.saturating_duration_since(Instant::now()));
        }
        if let Some(expiry) = state.toasts.time_until_next_expiry(state.clock()) {
            sooner(expiry);
        }
        if state.play.is_none() {
            sooner(next_menu_frame.saturating_duration_since(Instant::now()));
        }
        // Wake now and then regardless, to notice a shutdown signal.
        sooner(Duration::from_millis(500));

        let event = match session.next(wait) {
            Ok(event) => event,
            // A signal interrupted the wait; the top of the loop handles it.
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        let Some(event) = event else {
            continue;
        };
        let event = match event {
            SessionEvent::ThemeChanged(_) => continue,
            SessionEvent::Input(event) => event,
        };
        if is_quit(&event) {
            return Ok(());
        }
        stale |= matches!(event, termina::Event::WindowResized(..));
        if let Ok(event) = Event::try_from(event) {
            stale |= ratboy::route(&mut ratcn, state, event);
        }
        if state.quit {
            return Ok(());
        }
    }
}

/// Ctrl+C quits from anywhere.
fn is_quit(event: &termina::Event) -> bool {
    use termina::event::{KeyCode, KeyEventKind, Modifiers};
    matches!(
        event,
        termina::Event::Key(key)
            if key.kind == KeyEventKind::Press
                && key.code == KeyCode::Char('c')
                && key.modifiers.contains(Modifiers::CONTROL)
    )
}
