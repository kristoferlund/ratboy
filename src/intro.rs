//! The three screens before the games, as an old cartridge opens on the names
//! of those who made it: Ratboy, then ratcn, then Ratatui, whose rat runs off
//! with the last one and leaves the games behind it.

use std::{sync::OnceLock, time::Duration};

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::Color,
    widgets::{RatatuiMascot, Widget},
};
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
const VIOLET: Color = Color::Rgb(0x70, 0x40, 0xe0);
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
        let edge = f32::from(pixels.width()) * progress(now, RATATUI_AT, DASH_IN * 0.6);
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
            (rat_x(&lcd, now) + Billing::new(&lcd).size * 12) * lcd.scale()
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
    let rest = (h - logo_h) / 2 - 4;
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

    let below = rest + logo_h + 8;
    if now > SHINE_AT + SHINE && below + GLYPH_HEIGHT <= h {
        centered(lcd, below, "IN YOUR TERMINAL", VIOLET);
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
    if left >= 1 {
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

const RAT_WIDTH: u16 = 34;
const RAT_HEIGHT: u16 = 32;

/// Ratatui's own mascot, from its widget, as pixels: `None` where the
/// background shows.
fn mascot() -> &'static [Option<Color>] {
    static MASCOT: OnceLock<Vec<Option<Color>>> = OnceLock::new();
    MASCOT.get_or_init(|| {
        let area = Rect::new(0, 0, RAT_WIDTH, RAT_HEIGHT / 2);
        let mut buf = Buffer::empty(area);
        RatatuiMascot::new().render(area, &mut buf);
        (0..RAT_HEIGHT)
            .flat_map(|y| (0..RAT_WIDTH).map(move |x| (x, y)))
            .map(|(x, y)| {
                let cell = &buf[(x, y / 2)];
                let upper = y % 2 == 0;
                let filled = match cell.symbol() {
                    "█" => true,
                    "▀" => upper,
                    "▄" => !upper,
                    _ => false,
                };
                rat_color(if filled { cell.fg } else { cell.bg })
            })
            .collect()
    })
}

/// The mascot's colors are indexed ones; these are they. Its terminal's frame
/// is lighter here, as on ratatui.rs, to show against the navy.
const fn rat_color(color: Color) -> Option<Color> {
    Some(match color {
        Color::Indexed(231) => WHITE,
        Color::Indexed(252) => Color::Rgb(0xd0, 0xd0, 0xd0),
        Color::Indexed(236) => Color::Rgb(0x30, 0x30, 0x30),
        Color::Indexed(232) => Color::Rgb(0x18, 0x18, 0x18),
        Color::Indexed(237) => Color::Rgb(0xa0, 0xa8, 0xb8),
        Color::Indexed(248) => CURSOR,
        _ => return None,
    })
}

const CURSOR: Color = Color::Rgb(0xa8, 0xa8, 0xa8);

/// Where things are on the Ratatui screen.
struct Billing {
    /// The tops of its line of text, the rat, and the name.
    text: i32,
    rat: i32,
    name: i32,
    /// Screen pixels to each of the rat's.
    size: i32,
    /// And to each of the name's.
    letters: i32,
}

impl Billing {
    fn new(lcd: &Lcd) -> Self {
        let (w, h) = (lcd.width(), lcd.height());
        let content = |(size, letters): (i32, i32)| {
            GLYPH_HEIGHT + i32::from(RAT_HEIGHT) * size + GLYPH_HEIGHT * letters
        };
        // The rat first: doubled, each of its pixels fills half an octant
        // cell, and every one of its colors shows true.
        let (size, letters) = [(2, 2), (2, 1), (1, 2)]
            .into_iter()
            .find(|&(size, letters)| {
                content((size, letters)) + 8 <= h
                    && i32::from(RAT_WIDTH) * size + 8 <= w
                    && lcd::text_width("RATATUI") * letters + 4 <= w
            })
            .unwrap_or((1, 1));
        let spare = h - content((size, letters));
        let gap = (spare / 4).clamp(2, 8);
        // On a cell's edge, for the same reason.
        let rat = (spare / 2 + GLYPH_HEIGHT + 3) / 4 * 4;
        Self {
            text: rat - gap - GLYPH_HEIGHT,
            rat,
            name: rat + i32::from(RAT_HEIGHT) * size + gap,
            size,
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
    let size = Billing::new(lcd).size;
    let wide = i32::from(RAT_WIDTH) * size;
    let middle = ((lcd.width() - wide) / 2) as f32;
    let start = -(wide as f32);
    let x = if now < DASH_AT {
        // Past the middle a little, and back.
        let t = progress(now, RATATUI_AT, DASH_IN) - 1.0;
        let eased = 1.0 + 2.2 * t * t * t + 1.2 * t * t;
        start + (middle - start) * eased
    } else {
        let lean = (4 * size) as f32;
        let back = lean * progress(now, DASH_AT, LEAN);
        let gone = progress(now, DASH_AT + LEAN, DASH_OUT).powi(2);
        // Far enough that the edge of the screen it drags is out too.
        middle - back + (lcd.width() as f32 - middle + lean) * gone
    };
    // On a cell's edge: see `Billing::new`.
    (x / 2.0).floor() as i32 * 2
}

fn draw_rat(lcd: &mut Lcd, now: f32) {
    let Billing { rat: top, size, .. } = Billing::new(lcd);
    let x = rat_x(lcd, now);

    // Streaks behind it, longer the faster it goes.
    let speed = x - rat_x(lcd, now - 16.0);
    if speed > 0 {
        for (row, length) in [(5, 3), (11, 5), (17, 4), (24, 6), (29, 3)] {
            let long = speed * length / 2;
            lcd.rect(x - long, top + row * size, long, size, STREAK);
        }
    }

    let blink = now as i32 / 250 % 2 == 0;
    let wide = i32::from(RAT_WIDTH);
    for (index, color) in (0..).zip(mascot()) {
        let color = match *color {
            Some(CURSOR) if blink => rat_color(Color::Indexed(232)),
            color => color,
        };
        if let Some(color) = color {
            let (px, py) = (index % wide, index / wide);
            lcd.rect(x + px * size, top + py * size, size, size, color);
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
            assert!((0..i32::from(w)).all(|x| pixels.get(x, 0) == Some(GOLD)));
        }
    }

    #[test]
    fn the_whole_ratatui_screen_fits() {
        for w in (50..180).step_by(10) {
            for h in 54..180 {
                let mut pixels = Pixels::new(w, h);
                let lcd = Lcd::new(&mut pixels);
                let at = Billing::new(&lcd);
                let end = at.name + GLYPH_HEIGHT * at.letters;
                assert!(at.text >= 0 && end <= lcd.height(), "{w} × {h}");
            }
        }
    }

    #[test]
    fn the_mascot_is_ratatuis_own() {
        // Hat, fur, eye, and terminal all made it through from the widget.
        for index in [231, 252, 236, 232, 237, 248] {
            assert!(mascot().contains(&rat_color(Color::Indexed(index))));
        }
    }
}
