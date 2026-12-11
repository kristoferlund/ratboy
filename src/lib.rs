//! ratboy's pieces, split from the binary so tools can drive them headless.

pub mod app;
pub mod audio;
pub mod emu;
pub mod library;
pub mod palette;
pub mod store;
pub mod ui;
pub mod widgets;

use ratatui::{buffer::Buffer, layout::Rect, widgets::Widget};
use ratcn::{
    Theme, ToastPosition, ToasterWidget,
    runtime::{Event, EventResult, Ratcn},
};

use app::{Msg, State, ids};

/// The runtime, wired to the app's focus and dialogs.
pub fn runtime() -> Ratcn<State, Msg> {
    Ratcn::new()
        .focus(|s: &State| &s.focus, Msg::Focus)
        .modals(|s: &State| &s.modals)
        .focus_key('/', [ids::SEARCH])
}

/// Draw one frame of the whole app.
pub fn draw(
    ratcn: &mut Ratcn<State, Msg>,
    state: &State,
    theme: &Theme,
    buffer: &mut Buffer,
    area: Rect,
) {
    ratcn.render_into(buffer, area, state, theme, |ctx| ui::view(ctx, state, area));
    ToasterWidget::new(&state.toasts, state.clock())
        .themed(theme)
        .position(ToastPosition::BottomRight)
        .inset(2, 2)
        .render(area, buffer);
}

/// Route one input event: through the components first, then, for a key
/// none of them answered, the app's own moves. Returns whether the screen
/// needs redrawing.
pub fn route(ratcn: &mut Ratcn<State, Msg>, state: &mut State, event: Event) -> bool {
    let key = match &event {
        Event::Key(key) => Some(*key),
        _ => None,
    };
    if key.is_some_and(|key| state.intercept_key(key)) {
        return true;
    }
    match ratcn.handle_event(event, state) {
        EventResult::Emit(msg) => {
            state.update(msg);
            true
        }
        EventResult::Consumed => true,
        EventResult::Ignored => key.is_some_and(|key| state.unhandled_key(key)),
    }
}
