//! Render scripted screens to HTML, to look at the UI without a terminal.
//! `cargo run --release --example snapshot -- <roms dir> <out prefix> [cols rows]`

use std::{fmt::Write as _, path::PathBuf, time::Duration};

use ratatui::{buffer::Buffer, layout::Rect, style::Color};
use ratboy::app::{Msg, SlotMode, State};
use ratcn::{
    Theme,
    runtime::{Event, KeyCode, KeyEvent, Modifiers, MouseEvent, MouseKind},
};

fn hex(color: Color, fallback: &str) -> String {
    match color {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::Reset => fallback.into(),
        other => format!("{other:?}").to_lowercase(),
    }
}

/// Which of a cell's eight pixels an octant glyph fills.
fn octant(symbol: &str) -> Option<usize> {
    let mut chars = symbol.chars();
    let c = chars.next().filter(|&c| c != ' ')?;
    ratatui::symbols::pixel::OCTANTS
        .iter()
        .position(|&glyph| glyph == c)
}

fn html(buffer: &Buffer, theme: &Theme) -> String {
    let (dfg, dbg) = (hex(theme.foreground, "#ddd"), hex(theme.background, "#111"));
    let mut out = String::from(
        "<html><meta charset=utf-8><body style='margin:0;background:#000'><div style='font:15px/1 \"JetBrainsMono Nerd Font\",\"DejaVu Sans Mono\",monospace'>",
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
                s if octant(s).is_some() => {
                    // Drawn, so no font needs to have them.
                    let bits = octant(s).unwrap_or_default();
                    let _ = write!(
                        out,
                        "<svg width=9 height=18 viewBox='0 0 2 4' preserveAspectRatio=none shape-rendering=crispEdges style='flex:none;background:{bg}'><path fill='{fg}' d='"
                    );
                    for bit in (0..8).filter(|bit| bits & (1 << bit) != 0) {
                        let _ = write!(out, "M{} {}h1v1h-1z", bit % 2, bit / 2);
                    }
                    write!(out, "'/></svg>")
                }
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
        let mut buffer = Buffer::empty(area);
        ratboy::draw(ratcn, state, &theme, &mut buffer, area);
        std::fs::write(format!("{out}-{name}.html"), html(&buffer, &theme)).expect("write");
    };
    let send = |ratcn: &mut ratcn::runtime::Ratcn<State, Msg>, state: &mut State, event: Event| {
        let _ = ratboy::route(ratcn, state, event);
    };
    let key = |code| {
        Event::Key(KeyEvent {
            code,
            modifiers: Modifiers::default(),
        })
    };
    for ms in [200, 1050, 1920, 2300, 3000, 3720, 4500, 5480, 5580] {
        state.menu.clock = Duration::from_millis(ms);
        shot(&format!("boot-{ms}"), &mut ratcn, &mut state);
    }
    state.menu.skip_boot();
    shot("library", &mut ratcn, &mut state);
    if state.games.is_empty() {
        return;
    }
    send(&mut ratcn, &mut state, key(KeyCode::Down));
    send(&mut ratcn, &mut state, key(KeyCode::Down));
    shot("library2", &mut ratcn, &mut state);
    send(&mut ratcn, &mut state, key(KeyCode::Char('f')));
    shot("library-full", &mut ratcn, &mut state);
    send(&mut ratcn, &mut state, key(KeyCode::Esc));
    shot("home-menu", &mut ratcn, &mut state);
    send(&mut ratcn, &mut state, key(KeyCode::Esc));
    send(&mut ratcn, &mut state, key(KeyCode::Char('f')));
    // The last game, lit up from the press that went there.
    send(&mut ratcn, &mut state, key(KeyCode::Home));
    send(&mut ratcn, &mut state, key(KeyCode::Up));
    state.menu.clock += Duration::from_millis(100);
    shot("library-last", &mut ratcn, &mut state);
    send(&mut ratcn, &mut state, key(KeyCode::Up));
    state.menu.clock += Duration::from_millis(2000);
    shot("library-slide", &mut ratcn, &mut state);
    state.update(Msg::LaunchFocused);
    for _ in 0..600 {
        state.tick();
    }
    send(&mut ratcn, &mut state, key(KeyCode::Right));
    send(&mut ratcn, &mut state, key(KeyCode::Char('x')));
    shot("play", &mut ratcn, &mut state);
    send(&mut ratcn, &mut state, key(KeyCode::Char('f')));
    shot("play-full", &mut ratcn, &mut state);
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
    send(&mut ratcn, &mut state, key(KeyCode::Char('f')));
    shot("library-back", &mut ratcn, &mut state);
    let _ = MouseEvent {
        kind: MouseKind::Moved,
        column: 0,
        row: 0,
        modifiers: Modifiers::default(),
    };
}
