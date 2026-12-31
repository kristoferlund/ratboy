//! ratboy's pieces, split from the binary so tools can drive them headless.

pub mod app;
pub mod audio;
pub mod device;
pub mod emu;
pub mod intro;
pub mod lcd;
pub mod library;
pub mod menu;
pub mod palette;
pub mod sfx;
pub mod store;
pub mod ui;
pub mod widgets;

use ratatui::{buffer::Buffer, layout::Rect, widgets::Widget};
use ratcn::{
    Theme, ToastPosition, ToasterWidget,
    runtime::{Event, EventResult, KeyCode, KeyEvent, Ratcn},
};

use app::{Msg, State, ids};

/// The runtime, wired to the app's focus and dialogs.
pub fn runtime() -> Ratcn<State, Msg> {
    Ratcn::new()
        .focus(|s: &State| &s.focus, Msg::Focus)
        .modals(|s: &State| &s.modals)
}

/// Draw one frame of the whole app.
pub fn draw(
    ratcn: &mut Ratcn<State, Msg>,
    state: &mut State,
    theme: &Theme,
    buffer: &mut Buffer,
    area: Rect,
) {
    state.window = area;
    let state = &*state;
    ratcn.render_into(buffer, area, state, theme, |ctx| ui::view(ctx, state, area));
    ToasterWidget::new(&state.toasts, state.clock())
        .themed(theme)
        .position(ToastPosition::BottomRight)
        .inset(2, 2)
        .render(area, buffer);
}

/// Route one input event through the components. Returns whether the screen
/// needs redrawing.
pub fn route(ratcn: &mut Ratcn<State, Msg>, state: &mut State, event: Event) -> bool {
    // Before the components, so it works over a dialog too. Nothing in ratboy
    // takes text, so no one is typing an F.
    if let Event::Key(key) = &event
        && matches!(key.code, KeyCode::Char('f' | 'F') | KeyCode::F(11))
        && !key.modifiers.ctrl
        && !key.modifiers.alt
    {
        state.update(Msg::FullScreen);
        return true;
    }
    let event = match event {
        // Up and Down go from one setting to the next, as Tab does. Left and
        // Right change the one in focus.
        Event::Key(key) if state.modals.is_open(ids::SETTINGS) && !key.modifiers.any() => {
            let code = match key.code {
                KeyCode::Up => KeyCode::BackTab,
                KeyCode::Down => KeyCode::Tab,
                code => code,
            };
            Event::Key(KeyEvent { code, ..key })
        }
        event => event,
    };
    match ratcn.handle_event(event, state) {
        EventResult::Emit(msg) => {
            state.update(msg);
            true
        }
        EventResult::Consumed => true,
        EventResult::Ignored => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use emu::Button;
    use ratcn::runtime::Modifiers;

    /// A folder with one do-nothing ROM in it, gone when dropped.
    struct Roms(std::path::PathBuf);

    impl Roms {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("ratboy-test-{}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("a folder");
            std::fs::write(dir.join("test.gb"), vec![0; 0x8000]).expect("a ROM");
            Self(dir)
        }
    }

    impl Drop for Roms {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn keys_reach_the_console_in_the_menu_and_in_a_game() {
        let roms = Roms::new();
        let mut ratcn = runtime();
        let mut state = State::new(roms.0.clone());
        let area = Rect::new(0, 0, 118, 60);
        let mut press = |state: &mut State, code| {
            let mut buffer = Buffer::empty(area);
            draw(&mut ratcn, state, &Theme::default_dark(), &mut buffer, area);
            let modifiers = Modifiers::default();
            route(&mut ratcn, state, Event::Key(KeyEvent { code, modifiers }));
        };
        // The first key only hurries the logo along.
        press(&mut state, KeyCode::Down);
        assert!(!state.menu.booting() && !state.lit(Button::Down));
        press(&mut state, KeyCode::Down);
        assert!(state.lit(Button::Down));
        // In and out of full screen, with the menu and settings in reach.
        press(&mut state, KeyCode::Char('f'));
        assert!(state.full_screen);
        press(&mut state, KeyCode::Esc);
        assert!(state.modals.is_open(app::ids::MENU));
        press(&mut state, KeyCode::Char('f'));
        assert!(!state.full_screen);
        press(&mut state, KeyCode::Esc);
        assert!(state.modals.top().is_none());
        press(&mut state, KeyCode::F(2));
        assert!(state.modals.is_open(app::ids::SETTINGS));
        let on = |state: &State| state.focus.path().last().map(|id| id.as_str().to_owned());
        press(&mut state, KeyCode::Down);
        assert_eq!(on(&state).as_deref(), Some("detail"));
        press(&mut state, KeyCode::Down);
        assert_eq!(on(&state).as_deref(), Some("scaling"));
        press(&mut state, KeyCode::Up);
        press(&mut state, KeyCode::Up);
        assert_eq!(on(&state).as_deref(), Some("palette"));
        press(&mut state, KeyCode::Esc);
        press(&mut state, KeyCode::Down);
        assert!(state.modals.top().is_none() && state.lit(Button::Down));

        // Started directly: launching would write to the player's own saves.
        let rom = std::fs::read(&state.games[0].path).expect("the ROM");
        let emu = emu::Emulator::new(&rom, None).expect("an emulator");
        state.start(state.games[0].clone(), emu, None);
        press(&mut state, KeyCode::Char('x'));
        assert!(state.lit(Button::A));
        press(&mut state, KeyCode::Esc);
        assert!(state.modals.is_open(app::ids::MENU));
        assert!(!state.lit(Button::A));
        press(&mut state, KeyCode::Esc);
        press(&mut state, KeyCode::Char('f'));
        assert!(state.full_screen && state.running());
        press(&mut state, KeyCode::Esc);
        assert!(state.modals.is_open(app::ids::MENU));
        press(&mut state, KeyCode::Esc);
        press(&mut state, KeyCode::Char('f'));
        assert!(!state.full_screen && state.running());
    }
}
