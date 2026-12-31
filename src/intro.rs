//! The three screens before the games, as an old cartridge opens on the names
//! of those who made it: Ratboy, then ratcn, then Ratatui, whose rat runs off
//! with the last one and leaves the games behind it.

use std::time::Duration;

use ratatui::style::Color;
use ratcn::Pixels;

use crate::{
    lcd::{self, GLYPH_HEIGHT, Lcd},
    sfx::Sound,
    widgets::{GLYPHS, LOGO_WIDTH, lerp},
};

// When things happen, in milliseconds since the console came on.
const FALL: f32 = 800.0;
const SHINE_AT: f32 = 850.0;
const SHINE: f32 = 420.0;
const RATCN_AT: f32 = 1_800.0;
const SLASH: f32 = 260.0;
const STROKES_AT: f32 = 2_080.0;
const STROKE_GAP: f32 = 95.0;
const STROKE: f32 = 160.0;
const RATCN_DONE: f32 = STROKES_AT + 6.0 * STROKE_GAP + 40.0;
const RATATUI_AT: f32 = 3_600.0;
const DASH_IN: f32 = 420.0;
const SQUEAK_AT: f32 = 4_120.0;
const DASH_AT: f32 = 5_150.0;
/// The rat leans back before it goes.
const LEAN: f32 = 130.0;
const DASH_OUT: f32 = 420.0;
const END: f32 = DASH_AT + LEAN + DASH_OUT;

/// How long it all takes.
pub const LENGTH: Duration = Duration::from_millis(END as u64);

const PAPER: Color = Color::Rgb(0xf8, 0xf8, 0xf0);
const INK: Color = Color::Rgb(0x18, 0x10, 0x38);
const GOLD: Color = Color::Rgb(0xf8, 0xd0, 0x30);
const BLACK: Color = Color::Rgb(0, 0, 0);
const WHITE: Color = Color::Rgb(0xff, 0xff, 0xff);
const GREY: Color = Color::Rgb(0x90, 0x90, 0x98);
/// The page behind the rat on ratatui.rs.
const NAVY: Color = Color::Rgb(0x0f, 0x17, 0x2a);
const STEEL: Color = Color::Rgb(0x90, 0xa8, 0xc8);
const STREAK: Color = Color::Rgb(0x50, 0x68, 0x90);

/// The sounds, and when each starts.
fn cues() -> impl Iterator<Item = (f32, Sound)> {
    // The logo lands where its bounces touch the floor: see `bounce`.
    let landings = [
        (FALL / 2.75, Sound::Boom),
        (FALL * 2.0 / 2.75, Sound::Thud(0)),
        (FALL * 2.5 / 2.75, Sound::Thud(1)),
    ];
    let strokes = (0..6).map(|step: u8| {
        let at = STROKES_AT + f32::from(step) * STROKE_GAP;
        (at, Sound::Stroke(step))
    });
    landings.into_iter().chain(strokes).chain([
        (SHINE_AT, Sound::Shine),
        (RATCN_AT, Sound::Slash),
        (RATCN_DONE, Sound::Done),
        (RATATUI_AT, Sound::DashIn),
        (SQUEAK_AT, Sound::Squeak),
        (DASH_AT + LEAN, Sound::DashOut),
        (END - 30.0, Sound::Ready),
    ])
}

/// The sounds that start after `from`, up to and including `to`.
pub fn sounds(from: Duration, to: Duration) -> impl Iterator<Item = Sound> {
    let span = millis(from)..millis(to);
    cues()
        .filter(move |(at, _)| span.start < *at && *at <= span.end)
        .map(|(_, sound)| sound)
}

fn millis(time: Duration) -> f32 {
    time.as_secs_f32() * 1000.0
}

/// How far from 0 to 1 `now` is through the `length` that starts at `start`.
fn progress(now: f32, start: f32, length: f32) -> f32 {
    ((now - start) / length).clamp(0.0, 1.0)
}

/// Draw the intro as it is at `clock`, with `home` what comes after it.
pub fn draw(pixels: &mut Pixels, clock: Duration, home: impl Fn(&mut Pixels)) {
    let now = millis(clock);
    if now < RATCN_AT {
        draw_ratboy(&mut Lcd::new(pixels), now);
    } else if now < RATATUI_AT {
        draw_ratcn(&mut Lcd::new(pixels), now);
        // Cut away along the slant of ratcn's own slashes.
        let (w, h) = (f32::from(pixels.width()), f32::from(pixels.height()));
        let edge = (w + h) * (1.0 - progress(now, RATCN_AT, SLASH));
        if edge > 0.0 {
            over(
                pixels,
                |x, y| ((x + y) as f32) < edge,
                |old| {
                    draw_ratboy(&mut Lcd::new(old), now);
                },
            );
        }
    } else if now < DASH_AT + LEAN {
        draw_ratatui(&mut Lcd::new(pixels), now);
        // The rat's screen comes in just ahead of it.
        let nose = {
            let lcd = Lcd::new(pixels);
            (rat_x(&lcd, now) + Billing::new(&lcd).side + 2) * lcd.scale()
        };
        let edge = f32::from(pixels.width()) * progress(now, RATATUI_AT, DASH_IN * 0.6);
        let edge = edge.max(nose as f32);
        if edge < f32::from(pixels.width()) {
            over(
                pixels,
                |x, _| x as f32 >= edge,
                |old| {
                    draw_ratcn(&mut Lcd::new(old), now);
                },
            );
        }
        draw_rat(&mut Lcd::new(pixels), now);
    } else {
        // And it takes the screen with it when it goes.
        home(pixels);
        let edge = {
            let lcd = Lcd::new(pixels);
            rat_x(&lcd, now) * lcd.scale()
        };
        over(
            pixels,
            |x, _| x >= edge,
            |old| draw_ratatui(&mut Lcd::new(old), now),
        );
        draw_rat(&mut Lcd::new(pixels), now);
    }
}

/// Put `old` over what is drawn, where `keep` says so.
fn over(pixels: &mut Pixels, keep: impl Fn(i32, i32) -> bool, old: impl Fn(&mut Pixels)) {
    let mut above = Pixels::new(pixels.width(), pixels.height());
    old(&mut above);
    for y in 0..i32::from(pixels.height()) {
        for x in 0..i32::from(pixels.width()) {
            if keep(x, y)
                && let Some(color) = above.get(x, y)
            {
                pixels.set(x, y, color);
            }
        }
    }
}

// ─── Ratboy ─────────────────────────────────────────────────────────────────

/// The Ratboy screen once everything on it has settled.
pub fn draw_title(pixels: &mut Pixels) {
    draw_ratboy(&mut Lcd::new(pixels), RATCN_AT);
}

/// The logo drops in from above, bounces, and a shine runs across it.
fn draw_ratboy(lcd: &mut Lcd, now: f32) {
    lcd.fill(PAPER);
    let (w, h) = (lcd.width(), lcd.height());
    let unit = ((w - 8) / i32::from(LOGO_WIDTH)).clamp(1, 6);
    let (logo_w, logo_h) = (i32::from(LOGO_WIDTH) * unit, 5 * unit);
    let left = (w - logo_w) / 2;
    let rest = (h - logo_h) / 2;
    let fallen = bounce(progress(now, 0.0, FALL));
    let top = -logo_h + ((rest + logo_h) as f32 * fallen) as i32;

    // Unlit until the shine has passed, then in the logo's own colors.
    let shine = (now - SHINE_AT) / SHINE * (logo_w + 24) as f32 - 12.0;
    for (index, (_, rows)) in (0..).zip(&GLYPHS) {
        for (gy, row) in (0..).zip(rows) {
            for (gx, lit) in (0..).zip(row.chars()) {
                if lit != '#' {
                    continue;
                }
                for sub in 0..unit {
                    let x = (index * 4 + gx) * unit + sub;
                    let past = shine - (x + gy * unit) as f32;
                    let color = if past.abs() < 6.0 {
                        GOLD
                    } else if past > 0.0 {
                        lerp(
                            [0xe0, 0x38, 0x80],
                            [0x50, 0x30, 0xe0],
                            x as f32 / logo_w as f32,
                        )
                    } else {
                        INK
                    };
                    lcd.rect(left + x, top + gy * unit, 1, unit, color);
                }
            }
        }
    }
}

/// 0 to 1 and there with three small bounces, touching down at 1, 2, and 2.5
/// parts of 2.75.
fn bounce(t: f32) -> f32 {
    let hop = |t: f32, floor: f32| 7.5625 * t * t + floor;
    if t < 1.0 / 2.75 {
        hop(t, 0.0)
    } else if t < 2.0 / 2.75 {
        hop(t - 1.5 / 2.75, 0.75)
    } else if t < 2.5 / 2.75 {
        hop(t - 2.25 / 2.75, 0.9375)
    } else {
        hop(t - 2.625 / 2.75, 0.984_375)
    }
}

/// A line of text across the middle, if it fits.
fn centered(lcd: &mut Lcd, y: i32, text: &str, color: Color) {
    let left = (lcd.width() - lcd::text_width(text)) / 2;
    if left >= 0 {
        lcd.text(left, y, text, color);
    }
}

// ─── ratcn ──────────────────────────────────────────────────────────────────

/// ratcn's mark, in the order it is drawn: each stroke from one end to the
/// other and how thick it is, in 252nds of the mark's height. A dot is a
/// stroke that goes nowhere.
const MARK: [([f32; 2], [f32; 2], f32); 6] = [
    ([10.0, 238.0], [230.0, 18.0], 10.0),
    ([76.0, 74.0], [144.0, 5.0], 6.0),
    ([117.0, 203.0], [197.0, 123.0], 7.0),
    ([87.0, 244.0], [220.0, 244.0], 7.0),
    ([36.0, 52.0], [36.0, 52.0], 13.0),
    ([192.0, 196.0], [192.0, 196.0], 13.0),
];
const MARK_SIZE: [f32; 2] = [240.0, 252.0];

/// "ratcn", in the small letters it goes by.
const RATCN: [&str; 7] = [
    "............#...........",
    "............#...........",
    "#.##..###..####..###..#.##.",
    "##..#....#..#...#...#.##..#",
    "#......####.#...#.....#...#",
    "#.....#...#.#..##...#.#...#",
    "#......####..##..###..#...#",
];

fn draw_ratcn(lcd: &mut Lcd, now: f32) {
    lcd.fill(BLACK);
    let (w, h) = (lcd.width(), lcd.height());
    let letters = if w >= 64 { 2 } else { 1 };
    // From the top: a line of text, the mark, the name.
    let gap = (h / 16).clamp(2, 10);
    let mark = (h - GLYPH_HEIGHT - 7 * letters - 5 * gap).clamp(8, 72);
    let top = (h - GLYPH_HEIGHT - mark - 7 * letters - 3 * gap) / 2;
    centered(lcd, top, "BUILT WITH", GREY);

    let size = mark as f32 / MARK_SIZE[1];
    let left = (w as f32 - MARK_SIZE[0] * size) / 2.0;
    let mark_top = (top + GLYPH_HEIGHT + gap) as f32;
    let place = |[x, y]: [f32; 2]| [left + x * size, mark_top + y * size];
    for (step, (from, to, thick)) in (0_u8..).zip(MARK) {
        let drawn = progress(now, STROKES_AT + f32::from(step) * STROKE_GAP, STROKE);
        if drawn > 0.0 {
            let reach = |axis: usize| from[axis] + (to[axis] - from[axis]) * drawn;
            let radius = (thick * size).max(0.7);
            lcd.stroke(place(from), place([reach(0), reach(1)]), radius, WHITE);
        }
    }

    if now >= RATCN_DONE {
        let name_x = (w - 27 * letters) / 2;
        let name_y = top + GLYPH_HEIGHT + mark + 2 * gap;
        for (y, row) in (0..).zip(RATCN) {
            for (x, c) in (0..).zip(row.chars()) {
                if c == '#' {
                    lcd.rect(
                        name_x + x * letters,
                        name_y + y * letters,
                        letters,
                        letters,
                        WHITE,
                    );
                }
            }
        }
    }
}

// ─── Ratatui ────────────────────────────────────────────────────────────────

/// Ratatui's own logo, pixel for pixel: a rat in a chef's hat, holding a
/// terminal.
const LOGO: &str = include_str!("../assets/ratatui-logo.txt");
/// Its width, and its height.
const LOGO_SIDE: i32 = 50;

/// Whether the logo, drawn `side` pixels wide and high, is lit at a pixel.
fn logo_lit(x: i32, y: i32, side: i32) -> bool {
    // The part of the logo that lands on the pixel: one of its own pixels, or
    // a few of them when it is drawn smaller than it is.
    let part = |at: i32| {
        let start = at * LOGO_SIDE / side;
        start..((at + 1) * LOGO_SIDE / side).max(start + 1)
    };
    let (mut lit, mut all) = (0, 0);
    for y in part(y) {
        for x in part(x) {
            // Every line ends in a newline.
            let index = y * (LOGO_SIDE + 1) + x;
            lit += i32::from(LOGO.as_bytes()[index as usize] == b'#');
            all += 1;
        }
    }
    lit * 2 >= all
}

/// Where things are on the Ratatui screen.
struct Billing {
    /// The tops of its line of text, the rat, and the name.
    text: i32,
    rat: i32,
    name: i32,
    /// How wide and high the rat is.
    side: i32,
    /// Screen pixels to each of the name's.
    letters: i32,
}

impl Billing {
    fn new(lcd: &Lcd) -> Self {
        let (w, h) = (lcd.width(), lcd.height());
        let content = |side: i32, letters: i32| GLYPH_HEIGHT * (1 + letters) + side;
        let (side, letters) = [(LOGO_SIDE * 2, 2), (LOGO_SIDE, 2), (LOGO_SIDE, 1)]
            .into_iter()
            .find(|&(side, letters)| {
                content(side, letters) + 8 <= h
                    && side + 8 <= w
                    && lcd::text_width("RATATUI") * letters + 4 <= w
            })
            .unwrap_or((LOGO_SIDE / 2, 1));
        let spare = h - content(side, letters);
        let gap = (spare / 4).clamp(2, 8);
        // On a cell's edge, so the line above never shares a cell with it: an
        // octant cell has only two colors.
        let rat = (spare / 2 + GLYPH_HEIGHT + 3) / 4 * 4;
        Self {
            text: rat - gap - GLYPH_HEIGHT,
            rat,
            name: rat + side + gap,
            side,
            letters,
        }
    }
}

fn draw_ratatui(lcd: &mut Lcd, now: f32) {
    lcd.fill(NAVY);
    let Billing {
        text,
        name: name_y,
        letters,
        ..
    } = Billing::new(lcd);
    centered(lcd, text, "POWERED BY", STEEL);
    if now >= RATATUI_AT + DASH_IN * 0.8 {
        let name = "RATATUI";
        let left = (lcd.width() - lcd::text_width(name) * letters) / 2;
        lcd.text_scaled(left, name_y, name, WHITE, letters);
    }
}

/// The rat's left edge: skids in to the middle, waits, leans back, and is
/// gone.
fn rat_x(lcd: &Lcd, now: f32) -> i32 {
    let side = Billing::new(lcd).side;
    let middle = ((lcd.width() - side) / 2) as f32;
    let start = -side as f32;
    let x = if now < DASH_AT {
        // Past the middle a little, and back.
        let t = progress(now, RATATUI_AT, DASH_IN) - 1.0;
        let eased = 1.0 + 2.2 * t * t * t + 1.2 * t * t;
        start + (middle - start) * eased
    } else {
        let lean = (side / 8) as f32;
        let back = lean * progress(now, DASH_AT, LEAN);
        let gone = progress(now, DASH_AT + LEAN, DASH_OUT).powi(2);
        // Far enough that the edge of the screen it drags is out too.
        middle - back + ((lcd.width() + 2) as f32 - middle + lean) * gone
    };
    x as i32
}

fn draw_rat(lcd: &mut Lcd, now: f32) {
    let Billing { rat: top, side, .. } = Billing::new(lcd);
    let x = rat_x(lcd, now);

    // Streaks behind it, longer the faster it goes.
    let speed = x - rat_x(lcd, now - 16.0);
    if speed > 0 {
        for (part, length) in [(5, 3), (11, 5), (17, 4), (24, 6), (29, 3)] {
            let long = speed * length / 2;
            let thick = (side / LOGO_SIDE).max(1);
            lcd.rect(x - long, top + side * part / 32, long, thick, STREAK);
        }
    }

    for dy in 0..side {
        for dx in 0..side {
            if logo_lit(dx, dy, side) {
                lcd.set(x + dx, top + dy, WHITE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_plays_once_however_the_frames_fall() {
        for step in [7, 16, 100] {
            let mut played = 0;
            let mut clock = Duration::ZERO;
            while clock < LENGTH {
                let next = clock + Duration::from_millis(step);
                played += sounds(clock, next).count();
                clock = next;
            }
            assert_eq!(played, cues().count());
        }
    }

    #[test]
    fn it_draws_at_any_size_and_ends_on_the_games() {
        let home = |pixels: &mut Pixels| pixels.fill(GOLD);
        for (w, h) in [(1, 1), (20, 12), (67, 60), (102, 92), (320, 288)] {
            for ms in (0..LENGTH.as_millis() as u64).step_by(90) {
                draw(&mut Pixels::new(w, h), Duration::from_millis(ms), home);
            }
            // By the last frame the rat has taken its screen off with it.
            let mut pixels = Pixels::new(w, h);
            draw(&mut pixels, LENGTH, home);
            // Only its speed may still show.
            for y in 0..i32::from(h) {
                for x in 0..i32::from(w) {
                    let left = pixels.get(x, y);
                    assert!(left == Some(GOLD) || left == Some(STREAK), "{w} × {h}");
                }
            }
        }
    }

    #[test]
    fn the_whole_ratatui_screen_fits() {
        for w in (50..180).step_by(10) {
            for h in 46..180 {
                let mut pixels = Pixels::new(w, h);
                let lcd = Lcd::new(&mut pixels);
                let at = Billing::new(&lcd);
                let end = at.name + GLYPH_HEIGHT * at.letters;
                assert!(at.text >= 0 && end <= lcd.height(), "{w} × {h}");
            }
        }
    }
    #[test]
    fn the_rat_is_drawn_from_the_logo_at_every_size() {
        assert_eq!(LOGO.lines().count(), 50);
        assert!(LOGO.lines().all(|line| line.len() == 50));
        for side in [25, 50, 100] {
            let lit = |x: i32, y: i32| logo_lit(x * side / 50, y * side / 50, side);
            // Hat and head, but not the eye or the inside of the terminal.
            assert!(lit(22, 8) && lit(40, 18));
            assert!(!lit(34, 18) && !lit(20, 46));
        }
    }
}
