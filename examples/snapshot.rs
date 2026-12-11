//! Render scripted screens to HTML, to look at the UI without a terminal.
//! `cargo run --release --example snapshot -- <roms dir> <out prefix> [cols rows]`

use std::{fmt::Write as _, path::PathBuf};

use ratatui::{buffer::Buffer, layout::Rect, style::Color};
use ratboy::app::{Msg, SlotMode, State};
use ratcn::{
    Theme,
    runtime::{Event, EventResult, KeyCode, KeyEvent, Modifiers, MouseEvent, MouseKind},
};

fn hex(color: Color, fallback: &str) -> String {
    match color {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::Reset => fallback.into(),
        other => format!("{other:?}").to_lowercase(),
    }
}

fn html(buffer: &Buffer, theme: &Theme) -> String {
    let (dfg, dbg) = (hex(theme.foreground, "#ddd"), hex(theme.background, "#111"));
    let mut out = String::from(
        "<html><body style='margin:0;background:#000'><div style='font:15px/1 \"JetBrainsMono Nerd Font\",\"DejaVu Sans Mono\",monospace'>",
    );
    for y in 0..buffer.area.height {
        out.push_str("<div style='height:18px;line-height:18px;overflow:hidden;white-space:pre;display:flex'>");
        for x in 0..buffer.area.width {
            let cell = buffer.cell((x, y)).expect("cell");
            let (fg, bg) = (hex(cell.fg, &dfg), hex(cell.bg, &dbg));
            let bold = if cell.modifier.contains(ratatui::style::Modifier::BOLD) {
                "font-weight:bold;"
            } else {
                ""
            };
            let symbol = match cell.symbol() {
                "<" => "&lt;",
                ">" => "&gt;",
                "&" => "&amp;",
                s => s,
            };
            let _ = match symbol {
                "▀" => write!(
                    out,
                    "<span style='display:inline-block;flex:none;width:9px;height:18px;background:linear-gradient({fg} 50%,{bg} 50%)'></span>"
                ),
                "▄" => write!(
                    out,
                    "<span style='display:inline-block;flex:none;width:9px;height:18px;background:linear-gradient({bg} 50%,{fg} 50%)'></span>"
                ),
                _ => write!(
                    out,
                    "<span style='display:inline-block;flex:none;width:9px;height:18px;overflow:hidden;background:{bg};color:{fg};{bold}'>{symbol}</span>"
                ),
            };
        }
        out.push_str("</div>");
    }
    out.push_str("</div></body></html>");
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = PathBuf::from(&args[1]);
    let out = &args[2];
    let cols: u16 = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(120);
    let rows: u16 = args.get(4).and_then(|v| v.parse().ok()).unwrap_or(40);
    let theme = Theme::default_dark();
    let area = Rect::new(0, 0, cols, rows);
    let mut ratcn = ratboy::runtime();
    let mut state = State::new(dir);
    let shot = |name: &str, ratcn: &mut ratcn::runtime::Ratcn<State, Msg>, state: &mut State| {
        state.ensure_preview();
        let mut buffer = Buffer::empty(area);
        ratboy::draw(ratcn, state, &theme, &mut buffer, area);
        std::fs::write(format!("{out}-{name}.html"), html(&buffer, &theme)).expect("write");
    };
    let send = |ratcn: &mut ratcn::runtime::Ratcn<State, Msg>, state: &mut State, event: Event| {
        if let EventResult::Emit(msg) = ratcn.handle_event(event, state) {
            state.update(msg);
        }
    };
    let key = |code| {
        Event::Key(KeyEvent {
            code,
            modifiers: Modifiers::default(),
        })
    };
    shot("library", &mut ratcn, &mut state);
    send(&mut ratcn, &mut state, key(KeyCode::Down));
    send(&mut ratcn, &mut state, key(KeyCode::Down));
    shot("library2", &mut ratcn, &mut state);
    state.update(Msg::LaunchFocused);
    for _ in 0..400 {
        state.tick();
    }
    shot("play", &mut ratcn, &mut state);
    state.update(Msg::OpenMenu);
    shot("menu", &mut ratcn, &mut state);
    state.update(Msg::OpenSlots(SlotMode::Save));
    shot("slots", &mut ratcn, &mut state);
    state.update(Msg::SlotChosen(1));
    for _ in 0..120 {
        state.tick();
    }
    state.update(Msg::OpenSlots(SlotMode::Load));
    shot("slots-load", &mut ratcn, &mut state);
    state.update(Msg::SlotChosen(1));
    shot("loaded", &mut ratcn, &mut state);
    state.update(Msg::OpenSettings);
    shot("settings", &mut ratcn, &mut state);
    state.update(Msg::Menu(ratboy::app::MenuItem::Library));
    shot("library-after", &mut ratcn, &mut state);
    let _ = MouseEvent {
        kind: MouseKind::Moved,
        column: 0,
        row: 0,
        modifiers: Modifiers::default(),
    };
}
