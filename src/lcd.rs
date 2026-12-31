//! A little console screen to draw on: whole-pixel sprites, and text in a
//! pixel font, over a canvas's pixels.

use ratatui::style::Color;
use ratcn::Pixels;

/// Pixels from one character to the next.
pub const ADVANCE: i32 = 6;
/// Pixels a character is tall.
pub const GLYPH_HEIGHT: i32 = 7;

/// A canvas seen as a console's screen: the same picture at any size, each of
/// its pixels `scale` × `scale` of the canvas's.
pub struct Lcd<'a> {
    pixels: &'a mut Pixels,
    scale: i32,
}

impl<'a> Lcd<'a> {
    pub fn new(pixels: &'a mut Pixels) -> Self {
        let scale = scale(pixels.width(), pixels.height());
        Self { pixels, scale }
    }

    /// Canvas pixels to each of the screen's.
    pub const fn scale(&self) -> i32 {
        self.scale
    }

    pub fn width(&self) -> i32 {
        i32::from(self.pixels.width()) / self.scale
    }

    pub fn height(&self) -> i32 {
        i32::from(self.pixels.height()) / self.scale
    }

    /// Color everything, down to the strip a whole scale leaves over.
    pub fn fill(&mut self, color: Color) {
        self.pixels.fill(color);
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Color) {
        let s = self.scale;
        self.pixels.fill_rect(x * s, y * s, w * s, h * s, color);
    }

    pub fn set(&mut self, x: i32, y: i32, color: Color) {
        self.rect(x, y, 1, 1, color);
    }

    /// Draw `rows`, one character a pixel: `color` picks each character's
    /// color, `None` leaving what is there.
    pub fn sprite(&mut self, x: i32, y: i32, rows: &[&str], color: impl Fn(char) -> Option<Color>) {
        for (dy, row) in (0..).zip(rows) {
            for (dx, c) in (0..).zip(row.chars()) {
                if let Some(color) = color(c) {
                    self.set(x + dx, y + dy, color);
                }
            }
        }
    }

    /// `text` with its top left at `(x, y)`.
    pub fn text(&mut self, x: i32, y: i32, text: &str, color: Color) {
        self.text_within(x, y, text, color, i32::MIN..i32::MAX);
    }

    /// `text` with each of its pixels `size` × `size` big.
    pub fn text_scaled(&mut self, x: i32, y: i32, text: &str, color: Color, size: i32) {
        for (index, c) in (0..).zip(text.chars()) {
            for (dy, row) in (0..).zip(glyph(c)) {
                for dx in (0..5).filter(|dx| row & (0b10000 >> dx) != 0) {
                    let x = x + (index * ADVANCE + dx) * size;
                    self.rect(x, y + dy * size, size, size, color);
                }
            }
        }
    }

    /// A line with round ends, `radius` to either side.
    pub fn stroke(&mut self, from: [f32; 2], to: [f32; 2], radius: f32, color: Color) {
        let along = [to[0] - from[0], to[1] - from[1]];
        let length = along[0] * along[0] + along[1] * along[1];
        let span = |axis: usize| {
            let (low, high) = (from[axis].min(to[axis]), from[axis].max(to[axis]));
            (low - radius) as i32..=(high + radius) as i32
        };
        for y in span(1) {
            for x in span(0) {
                // From the pixel's middle to the nearest point on the line.
                let at = [x as f32 + 0.5 - from[0], y as f32 + 0.5 - from[1]];
                let t = if length > 0.0 {
                    ((at[0] * along[0] + at[1] * along[1]) / length).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (dx, dy) = (at[0] - along[0] * t, at[1] - along[1] * t);
                if dx * dx + dy * dy <= radius * radius {
                    self.set(x, y, color);
                }
            }
        }
    }

    /// `text`, showing only the pixel columns inside `clip`.
    pub fn text_within(
        &mut self,
        x: i32,
        y: i32,
        text: &str,
        color: Color,
        clip: std::ops::Range<i32>,
    ) {
        for (index, c) in (0..).zip(text.chars()) {
            for (dy, row) in (0..).zip(glyph(c)) {
                for dx in 0..5 {
                    let px = x + index * ADVANCE + dx;
                    if row & (0b10000 >> dx) != 0 && clip.contains(&px) {
                        self.set(px, y + dy, color);
                    }
                }
            }
        }
    }
}

/// How many canvas pixels make one of the screen's: whichever whole number
/// brings it nearest a Game Boy's 160 × 144.
pub fn scale(width: u16, height: u16) -> i32 {
    i32::from(((width + 80) / 160).min((height + 72) / 144).max(1))
}

/// Pixels `text` takes across.
pub fn text_width(text: &str) -> i32 {
    text.chars().count() as i32 * ADVANCE - 1
}

/// Five pixels a row, the leftmost in the highest bit. Capitals only, as the
/// old games had it; common accents fall back to their plain letter.
const fn glyph(c: char) -> [u8; 7] {
    match c {
        ' ' => [0; 7],
        'A' | 'a' | 'À'..='Å' | 'à'..='å' => [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'B' | 'b' => [0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e],
        'C' | 'c' | 'Ç' | 'ç' => [0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e],
        'D' | 'd' => [0x1e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1e],
        'E' | 'e' | 'È'..='Ë' | 'è'..='ë' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f],
        'F' | 'f' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10],
        'G' | 'g' => [0x0e, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0f],
        'H' | 'h' => [0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'I' | 'i' | 'Ì'..='Ï' | 'ì'..='ï' => [0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e],
        'J' | 'j' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0c],
        'K' | 'k' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' | 'l' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f],
        'M' | 'm' => [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' | 'n' | 'Ñ' | 'ñ' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' | 'o' | 'Ò'..='Ö' | 'ò'..='ö' => [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'P' | 'p' => [0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10],
        'Q' | 'q' => [0x0e, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0d],
        'R' | 'r' => [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11],
        'S' | 's' => [0x0f, 0x10, 0x10, 0x0e, 0x01, 0x01, 0x1e],
        'T' | 't' => [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' | 'u' | 'Ù'..='Ü' | 'ù'..='ü' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'V' | 'v' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0a, 0x04],
        'W' | 'w' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0a],
        'X' | 'x' => [0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11],
        'Y' | 'y' => [0x11, 0x11, 0x11, 0x0a, 0x04, 0x04, 0x04],
        'Z' | 'z' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1f],
        '0' => [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e],
        '1' => [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e],
        '2' => [0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f],
        '3' => [0x1f, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0e],
        '4' => [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02],
        '5' => [0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e],
        '6' => [0x06, 0x08, 0x10, 0x1e, 0x11, 0x11, 0x0e],
        '7' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e],
        '9' => [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x02, 0x0c],
        '.' => [0, 0, 0, 0, 0, 0x0c, 0x0c],
        ',' => [0, 0, 0, 0, 0x0c, 0x04, 0x08],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0, 0x04],
        '\'' | '’' => [0x0c, 0x04, 0x08, 0, 0, 0, 0],
        '-' | '–' | '—' => [0, 0, 0, 0x1f, 0, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 0x1f],
        ':' => [0, 0x0c, 0x0c, 0, 0x0c, 0x0c, 0],
        '/' => [0, 0x01, 0x02, 0x04, 0x08, 0x10, 0],
        '&' => [0x0c, 0x12, 0x14, 0x08, 0x15, 0x12, 0x0d],
        '(' | '[' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' | ']' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '+' => [0, 0x04, 0x04, 0x1f, 0x04, 0x04, 0],
        _ => [0x0e, 0x11, 0x01, 0x02, 0x04, 0, 0x04],
    }
}
