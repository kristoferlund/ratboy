//! ratboy: a Game Boy emulator for the terminal, built with ratcn.

use std::{
    io,
    path::PathBuf,
    process::ExitCode,
    time::{Duration, Instant},
};

use ratboy::{
    app::{Msg, State},
    store,
};
use ratcn::{
    Theme,
    runtime::{Event, EventResult},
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
    let (dir, launch) = match arg {
        Some(path) if path.is_file() => (
            path.parent()
                .map_or_else(|| PathBuf::from("."), PathBuf::from),
            Some(path),
        ),
        Some(path) => (path, None),
        None => (store::default_roms_dir(), None),
    };
    match run(dir, launch) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ratboy: {error}");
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

fn run(dir: PathBuf, launch: Option<PathBuf>) -> io::Result<()> {
    let _quiet = QuietStdout::new();
    let mut state = State::new(dir);
    if let Some(path) = launch {
        state.update(Msg::Launch(path.to_string_lossy().into_owned()));
    }
    let mut ratcn = ratboy::runtime();
    let mut session = Session::open(SessionOptions::new().mouse().paste().key_releases())?;
    let theme = Theme::default_dark();

    let mut next_frame = Instant::now();
    let mut stale = true;
    let mut title = String::new();
    loop {
        let now = Instant::now();
        state.expire_holds(now);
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
        if state.toasts.prune_expired(state.clock()) {
            stale = true;
        }

        if stale {
            state.ensure_preview();
            session.terminal_mut().draw(|frame| {
                let area = frame.area();
                ratboy::draw(&mut ratcn, &state, &theme, frame.buffer_mut(), area);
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

        let Some(event) = session.next(wait)? else {
            continue;
        };
        let event = match event {
            SessionEvent::ThemeChanged(_) => continue,
            SessionEvent::Input(event) => event,
        };
        if is_quit(&event) {
            break;
        }
        stale |= matches!(event, termina::Event::WindowResized(..));
        if let Ok(event) = Event::try_from(event) {
            match ratcn.handle_event(event, &state) {
                EventResult::Emit(msg) => {
                    state.update(msg);
                    stale = true;
                }
                EventResult::Consumed => stale = true,
                EventResult::Ignored => {}
            }
        }
        if state.quit {
            break;
        }
    }
    state.leave_game();
    Ok(())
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
