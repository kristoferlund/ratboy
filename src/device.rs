//! The console around the screen, in ASCII.

use ratatui::{
    buffer::Buffer,
    layout::{Margin, Rect},
    style::{Color, Modifier, Style},
};
use ratcn::Theme;

use crate::{
    emu::Button,
    store::Detail,
    widgets::{fit_screen, lerp, rgb},
};

/// Columns the shell and the bezel take beside the screen, both sides.
const SIDES: u16 = 10;
/// Rows they take above and below it: shell, bezel, label, bezel, shell.
const FRAME: u16 = 5;
/// Rows of buttons, at the tightest.
const CONTROLS: u16 = 6;
/// The fewest pixel rows a screen is any use with.
const READABLE: u16 = 60;
/// The pixel rows worth having before the shell's shape matters.
const PREFERRED: u16 = 88;
/// From this many rows and columns the buttons are drawn large.
const LARGE: (u16, u16) = (11, 58);
/// A pressed button.
const GLOW: Color = Color::Rgb(0xf8, 0xd0, 0x30);
/// The narrowest shell with room for every button.
const MIN_WIDTH: u16 = 46;

/// How the window is laid out: the console around the screen, or the screen
/// alone, as large as it gets. Either way the last row or so is for hints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage {
    pub device: Option<Device>,
    /// Where the menu and the games are drawn.
    pub screen: Rect,
    /// Everything above the footer.
    pub room: Rect,
    pub footer: Rect,
}

impl Stage {
    /// Full screen when asked for, and when the window is too small for the
    /// console: better a picture to see than buttons to look at. `sharp`
    /// keeps a full screen to whole multiples of the game's pixels.
    pub fn new(area: Rect, detail: Detail, full_screen: bool, sharp: bool) -> Self {
        if !full_screen && let Some(device) = Device::in_window(area, detail) {
            return Self {
                device: Some(device),
                screen: device.screen,
                room: console_room(area),
                footer: Rect {
                    y: area.bottom() - 2,
                    height: 1,
                    ..area
                },
            };
        }
        let room = Rect {
            height: area.height.saturating_sub(1),
            ..area
        };
        Self {
            device: None,
            screen: fit_screen(room, detail, sharp).area,
            room,
            footer: Rect {
                y: room.bottom(),
                height: area.height - room.height,
                ..area
            },
        }
    }
}

/// The window without a margin, the footer, and the row above that.
fn console_room(area: Rect) -> Rect {
    let page = area.inner(Margin::new(3, 1));
    Rect {
        height: page.height.saturating_sub(2),
        ..page
    }
}

/// Where the shell and its screen go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Device {
    shell: Rect,
    screen: Rect,
}

impl Device {
    /// The one a window has room for, if any.
    pub fn in_window(area: Rect, detail: Detail) -> Option<Self> {
        Self::fit(console_room(area), detail)
    }

    /// The largest one that fits `room`, centered in it. `None` where its
    /// screen would be too small to read or its buttons would not fit.
    fn fit(room: Rect, detail: Detail) -> Option<Self> {
        let (cw, ch) = detail.cell();
        let wide = room.width.checked_sub(SIDES)?;
        let high = room.height.checked_sub(FRAME + CONTROLS)?;

        // As large a screen as leaves the shell taller than it is wide, but
        // in a short window the picture comes before the proportions.
        let columns = |rows: u16| (rows * ch * 10 / 9).div_ceil(cw);
        let shapely = |rows: u16| (columns(rows) + SIDES) * 27 <= room.height * 40;
        let rows = (0..=high)
            .rev()
            .find(|&rows| columns(rows) <= wide && (rows * ch <= PREFERRED || shapely(rows)))?;
        let width = columns(rows) + SIDES;
        if rows * ch < READABLE || width < MIN_WIDTH {
            return None;
        }
        // The rest goes to the buttons, up to the real one's proportions.
        let controls = (width * 4 / 5)
            .saturating_sub(rows + FRAME)
            .clamp(CONTROLS, CONTROLS + high - rows);
        let height = rows + FRAME + controls;
        let shell = Rect::new(
            room.x + (room.width - width) / 2,
            room.y + (room.height - height) / 2,
            width,
            height,
        );
        Some(Self {
            shell,
            screen: Rect::new(shell.x + SIDES / 2, shell.y + 2, columns(rows), rows),
        })
    }

    /// Draw everything but the screen, with the buttons `lit` says are
    /// pressed lit up.
    pub fn paint(&self, buf: &mut Buffer, lit: impl Fn(Button) -> bool, theme: &Theme) {
        let mut pen = Pen {
            buf,
            shell: self.shell,
            from: rgb(theme.primary),
            to: rgb(theme.accent),
        };
        let muted = theme.muted_foreground;
        let (w, h) = (self.shell.width, self.shell.height);
        pen.frame(0, 0, w, h, None);
        pen.round_corner();

        // The bezel, a power light, and the name under the screen.
        let bezel_h = self.screen.height + 3;
        pen.frame(2, 1, w - 4, bezel_h, Some(theme.border));
        let label_y = self.screen.height + 2;
        pen.text(5, label_y, "o", Color::Rgb(0xf8, 0x40, 0x50));
        pen.text(7, label_y, "POWER", muted);
        let name = "R A T B O Y";
        let name_x = (w - name.len() as u16) / 2;
        if name_x > 13 {
            pen.shaded(name_x, label_y, name);
        }

        self.paint_controls(&mut pen, bezel_h + 1, lit, theme);
    }

    fn paint_controls(&self, pen: &mut Pen, top: u16, lit: impl Fn(Button) -> bool, theme: &Theme) {
        let (w, h) = (self.shell.width, self.shell.height);
        let line = theme.muted_foreground;
        let color = |button| if lit(button) { GLOW } else { line };
        let rows = h - 1 - top;
        let large = rows >= LARGE.0 && w >= LARGE.1;
        let y = top
            + if large {
                (rows - 10) / 2
            } else {
                (rows - CONTROLS) / 2
            };

        // D-pad, each arm lit by its own direction.
        let x = w / 12 + 2;
        if large {
            for (dy, up, down) in [
                (0, ".-----.", "'-----'"),
                (1, "|  ^  |", "|  v  |"),
                (2, "'     '", ".     ."),
            ] {
                pen.button(x + 6, y + dy, up, color(Button::Up));
                pen.button(x + 6, y + 6 - dy, down, color(Button::Down));
            }
            for (dy, left, right) in [
                (2, ".-----", "-----."),
                (3, "|  <", ">  |"),
                (4, "'-----", "-----'"),
            ] {
                let right_x = x + 19 - right.len() as u16;
                pen.button(x, y + dy, left, color(Button::Left));
                pen.button(right_x, y + dy, right, color(Button::Right));
            }
            pen.text(x + 9, y + 3, "o", theme.border);
        } else {
            pen.button(x + 4, y, ".---.", color(Button::Up));
            pen.button(x + 4, y + 1, "' ^ '", color(Button::Up));
            pen.button(x, y + 1, ".---", color(Button::Left));
            pen.button(x, y + 2, "| <", color(Button::Left));
            pen.button(x, y + 3, "'---", color(Button::Left));
            pen.text(x + 6, y + 2, "o", theme.border);
            pen.button(x + 9, y + 1, "---.", color(Button::Right));
            pen.button(x + 10, y + 2, "> |", color(Button::Right));
            pen.button(x + 9, y + 3, "---'", color(Button::Right));
            pen.button(x + 4, y + 3, ". v .", color(Button::Down));
            pen.button(x + 4, y + 4, "'---'", color(Button::Down));
        }

        // B and A, A the higher.
        let (shape, step, drop): (&[&str], _, _) = if large {
            (
                &[
                    "  .---.  ",
                    " /     \\ ",
                    "|       |",
                    " \\     / ",
                    "  '---'  ",
                ],
                11,
                2,
            )
        } else {
            (&[" .-. ", "(   )", " '-' "], 7, 1)
        };
        let across = shape[0].len() as u16;
        let left = w - w / 12 - 2 - across - step;
        for (button, name, dx, dy) in [(Button::B, "B", 0, drop), (Button::A, "A", step, 0)] {
            for (row, line) in (0..).zip(shape) {
                pen.button(left + dx, y + dy + row, line, color(button));
            }
            let middle = shape.len() as u16 / 2;
            pen.text(
                left + dx + across / 2,
                y + dy + middle,
                name,
                if lit(button) { GLOW } else { theme.foreground },
            );
        }

        // Clear of the d-pad, which reaches further in on a small shell.
        let middle = w / 2 + if large { 0 } else { 2 };
        let below = y + if large { 8 } else { 4 };
        for (button, name, x) in [
            (Button::Select, "SELECT", middle - 8),
            (Button::Start, "START", middle + 2),
        ] {
            pen.button(x, below, "(====)", color(button));
            pen.text(x, below + 1, name, line);
        }

        // Speaker slots, where there is room beside the rounded corner.
        if large {
            for (dy, slots) in (0..).zip(["  / / / /", " / / / / ", "/ / / /  "]) {
                pen.text(w - 17, h - 5 + dy, slots, theme.border);
            }
        }
    }
}

/// Writes on the shell, in its own coordinates.
struct Pen<'a> {
    buf: &'a mut Buffer,
    shell: Rect,
    from: [u8; 3],
    to: [u8; 3],
}

impl Pen<'_> {
    fn text(&mut self, x: u16, y: u16, text: &str, color: Color) {
        self.styled(x, y, text, |_| Style::default().fg(color));
    }

    /// Part of a button, filled in while it glows.
    fn button(&mut self, x: u16, y: u16, text: &str, color: Color) {
        if color == GLOW {
            let lead = text.len() - text.trim_start().len();
            let inside = text.trim().replace(' ', ":");
            self.text(x + lead as u16, y, &inside, color);
        } else {
            self.text(x, y, text, color);
        }
    }

    /// In the logo's colors, by how far across the shell each letter is.
    fn shaded(&mut self, x: u16, y: u16, text: &str) {
        let (from, to, w) = (self.from, self.to, f32::from(self.shell.width.max(2) - 1));
        self.styled(x, y, text, |x| {
            Style::default()
                .fg(lerp(from, to, f32::from(x) / w))
                .add_modifier(Modifier::BOLD)
        });
    }

    fn styled(&mut self, x: u16, y: u16, text: &str, style: impl Fn(u16) -> Style) {
        for (dx, c) in (0..).zip(text.chars()) {
            let at = (self.shell.x + x + dx, self.shell.y + y);
            if c != ' '
                && let Some(cell) = self.buf.cell_mut(at)
            {
                cell.set_char(c).set_style(style(x + dx));
            }
        }
    }

    /// The one corner of the shell that curves wide, bottom right.
    fn round_corner(&mut self) {
        let (w, h) = (self.shell.width, self.shell.height);
        for (x, y, text) in [
            (w - 1, h - 3, "\0"),
            (w - 1, h - 2, "\0"),
            (w - 6, h - 1, "\0\0\0\0\0\0"),
        ] {
            for (dx, _) in (0..).zip(text.chars()) {
                if let Some(cell) = self.buf.cell_mut((self.shell.x + x + dx, self.shell.y + y)) {
                    cell.set_symbol(" ");
                }
            }
        }
        self.shaded(w - 2, h - 3, "/");
        self.shaded(w - 5, h - 2, "_.'");
        self.shaded(w - 6, h - 1, "'");
    }

    /// A box with its corners rounded off.
    fn frame(&mut self, x: u16, y: u16, w: u16, h: u16, color: Option<Color>) {
        let mut put = |x, y, text: &str| match color {
            Some(color) => self.text(x, y, text, color),
            None => self.shaded(x, y, text),
        };
        let edge = "-".repeat(usize::from(w - 2));
        put(x, y, &format!(".{edge}."));
        put(x, y + h - 1, &format!("'{edge}'"));
        for row in y + 1..y + h - 1 {
            put(x, row, "|");
            put(x + w - 1, row, "|");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_stays_in_the_window_at_any_size() {
        let mut drawn = std::collections::HashSet::new();
        for detail in [Detail::Standard, Detail::High] {
            for width in (1..260).step_by(3) {
                for height in 1..100 {
                    let area = Rect::new(0, 0, width, height);
                    let stage = Stage::new(area, detail, false, false);
                    for part in [stage.screen, stage.room, stage.footer] {
                        assert_eq!(part, part.intersection(area));
                    }
                    assert_eq!(stage.footer.height, 1);
                    assert!(stage.screen.bottom() <= stage.footer.top());
                    let Some(device) = stage.device else {
                        continue;
                    };
                    let shell = device.shell;
                    assert_eq!(shell, shell.intersection(area));
                    assert!(shell.bottom() < stage.footer.top());
                    // Drawing depends on the sizes alone: once for each.
                    if drawn.insert((shell.as_size(), device.screen.as_size())) {
                        let mut buf = Buffer::empty(shell);
                        device.paint(&mut buf, |_| true, &Theme::default_dark());
                    }
                }
            }
        }
    }

    #[test]
    fn a_window_too_small_for_the_console_shows_the_screen_alone() {
        let stage =
            |w, h, full, sharp| Stage::new(Rect::new(0, 0, w, h), Detail::High, full, sharp);
        assert!(stage(80, 24, false, false).device.is_none());
        assert!(stage(88, 32, false, false).device.is_some());
        // Full screen leaves a row for the hints, and sharp keeps the picture
        // at exactly 160 × 144 until twice that fits.
        let full = stage(120, 50, true, false);
        assert!(full.device.is_none());
        assert_eq!((full.screen.height, full.footer.y), (49, 49));
        let sharp = stage(120, 50, true, true).screen;
        assert_eq!((sharp.width, sharp.height), (80, 36));
    }
}
