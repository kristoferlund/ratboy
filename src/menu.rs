//! What the console shows before a game is in: the logo falling into place,
//! then the games to choose from, drawn pixel by pixel the way an old game
//! would have.
//!
//! In octants a cell holds 2 × 4 pixels but only two colors, so rows, bars,
//! and the scene sit on multiples of four and text is one color on another.

use std::time::Duration;

use ratatui::style::Color;
use ratcn::Pixels;

use crate::{
    emu::Button,
    lcd::{self, ADVANCE, GLYPH_HEIGHT, Lcd},
    library::Game,
    widgets::{GLYPHS, LOGO_WIDTH, ago, lerp},
};

const FALL: Duration = Duration::from_millis(1000);
const BOOT: Duration = Duration::from_millis(2100);
/// Tiles sweeping the logo away and the games in.
const WIPE: Duration = Duration::from_millis(400);
/// How long a pressed button stays lit on the console.
const PRESS: Duration = Duration::from_millis(160);

const TITLE_HEIGHT: i32 = 12;
const ROW_HEIGHT: i32 = 12;
const INFO_HEIGHT: i32 = 12;
const SCENE_HEIGHT: i32 = 24;

const PAPER: Color = Color::Rgb(0xf8, 0xf8, 0xf0);
const INK: Color = Color::Rgb(0x18, 0x10, 0x38);
const NIGHT: Color = Color::Rgb(0x20, 0x18, 0x50);
const TITLE: Color = Color::Rgb(0x70, 0x40, 0xe0);
const TITLE_EDGE: Color = Color::Rgb(0xb8, 0x98, 0xf8);
const TEXT: Color = Color::Rgb(0xe8, 0xe0, 0xf8);
const FAINT: Color = Color::Rgb(0xa0, 0x90, 0xd0);
const GOLD: Color = Color::Rgb(0xf8, 0xd0, 0x30);
const CITY: Color = Color::Rgb(0x38, 0x28, 0x78);
const WINDOW: Color = Color::Rgb(0x90, 0x70, 0x60);
const GRASS: Color = Color::Rgb(0x38, 0xb0, 0x68);
const SOIL: Color = Color::Rgb(0x18, 0x68, 0x58);
const FUR: Color = Color::Rgb(0xc8, 0xc0, 0xd8);
const PINK: Color = Color::Rgb(0xf8, 0x90, 0xa8);
const CART: Color = Color::Rgb(0x98, 0x98, 0xa8);

/// The home screen's clock, and what was last done on it.
#[derive(Debug, Default)]
pub struct Menu {
    /// Time spent on the home screen since the console came on.
    pub clock: Duration,
    /// When the cursor last moved, so a long title starts from its start.
    moved: Duration,
    pressed: Option<(Button, Duration)>,
}

impl Menu {
    pub fn booting(&self) -> bool {
        self.clock < BOOT
    }

    /// Straight to the games.
    pub fn skip_boot(&mut self) {
        self.clock = self.clock.max(BOOT + WIPE);
    }

    /// Until the picture next changes: quick while things sweep by, slower
    /// once only the scene moves.
    pub fn frame(&self) -> Duration {
        Duration::from_millis(if self.clock < BOOT + WIPE { 16 } else { 50 })
    }

    pub fn press(&mut self, button: Button) {
        self.pressed = Some((button, self.clock));
    }

    pub fn moved(&mut self) {
        self.moved = self.clock;
    }

    /// Whether `button` was pressed a moment ago.
    pub fn lit(&self, button: Button) -> bool {
        self.pressed
            .is_some_and(|(pressed, at)| pressed == button && self.clock < at + PRESS)
    }
}

/// Where the rows go on a screen this big, and which games they show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    scale: i32,
    pub rows: usize,
    pub first: usize,
    count: usize,
    info: bool,
    scene: bool,
}

impl Layout {
    /// For a canvas of `width` × `height` pixels with `selected` of `count`
    /// games under the cursor, kept to the middle where the list allows.
    pub fn new(width: u16, height: u16, selected: usize, count: usize) -> Self {
        let scale = lcd::scale(width, height);
        let mut room = i32::from(height) / scale - TITLE_HEIGHT;
        // The extras only once there are rows enough to browse.
        let scene = room >= SCENE_HEIGHT + 4 * ROW_HEIGHT;
        if scene {
            room -= SCENE_HEIGHT;
        }
        let info = room >= INFO_HEIGHT + 5 * ROW_HEIGHT;
        if info {
            room -= INFO_HEIGHT;
        }
        let rows = (room / ROW_HEIGHT).max(1) as usize;
        Self {
            scale,
            rows,
            first: selected
                .saturating_sub(rows / 2)
                .min(count.saturating_sub(rows)),
            count,
            info,
            scene,
        }
    }

    /// The game on the row at canvas pixel `y`.
    pub fn game_at(&self, y: i32) -> Option<usize> {
        let y = y / self.scale - TITLE_HEIGHT;
        let row = usize::try_from(y).ok()? / ROW_HEIGHT as usize;
        (row < self.rows && self.first + row < self.count).then_some(self.first + row)
    }
}

/// Draw the home screen as it is at `menu.clock`.
pub fn draw(pixels: &mut Pixels, menu: &Menu, games: &[Game], selected: usize) {
    let layout = Layout::new(pixels.width(), pixels.height(), selected, games.len());
    let mut lcd = Lcd::new(pixels);
    // With nothing to choose from, the logo stays up, as it does on a console
    // with no cartridge in.
    if menu.booting() || games.is_empty() {
        draw_boot(&mut lcd, menu.clock);
        return;
    }
    draw_games(&mut lcd, &layout, menu, games, selected);
    let wiped = menu.clock - BOOT;
    if wiped < WIPE {
        draw_wipe(&mut lcd, wiped.as_secs_f32() / WIPE.as_secs_f32());
    }
}

/// The logo drops in from above, bounces, and a glint runs across it.
fn draw_boot(lcd: &mut Lcd, clock: Duration) {
    lcd.fill(PAPER);
    let (w, h) = (lcd.width(), lcd.height());
    let unit = ((w - 8) / i32::from(LOGO_WIDTH)).clamp(1, 6);
    let (logo_w, logo_h) = (i32::from(LOGO_WIDTH) * unit, 5 * unit);
    let left = (w - logo_w) / 2;
    let rest = (h - logo_h) / 2 - 4;
    let t = (clock.as_secs_f32() / FALL.as_secs_f32()).min(1.0);
    let top = -logo_h + ((rest + logo_h) as f32 * bounce(t)) as i32;

    // Unlit until the glint has passed, then in the logo's own colors.
    let since = clock.saturating_sub(FALL).as_secs_f32();
    let glint = since / 0.45 * (logo_w + 24) as f32 - 12.0;
    for (index, (_, rows)) in (0..).zip(&GLYPHS) {
        for (gy, row) in (0..).zip(rows) {
            for (gx, lit) in (0..).zip(row.chars()) {
                if lit != '#' {
                    continue;
                }
                for sub in 0..unit {
                    let x = (index * 4 + gx) * unit + sub;
                    let from_glint = glint - (x + gy * unit) as f32;
                    let color = if from_glint.abs() < 6.0 {
                        GOLD
                    } else if from_glint > 0.0 {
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

    let line = "IN YOUR TERMINAL";
    let width = lcd::text_width(line);
    if since > 0.5 && width + 8 <= w && rest + logo_h + 8 + GLYPH_HEIGHT <= h {
        lcd.text((w - width) / 2, rest + logo_h + 8, line, TITLE);
    }
}

/// 0 to 1 and there with two small bounces.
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

/// What is left of the logo's screen: its tiles go corner to corner.
fn draw_wipe(lcd: &mut Lcd, progress: f32) {
    let (across, down) = (lcd.width() / 8 + 1, lcd.height() / 8 + 1);
    let gone = (progress * (across + down) as f32) as i32;
    for ty in 0..down {
        for tx in 0..across {
            if tx + ty >= gone {
                lcd.rect(tx * 8, ty * 8, 8, 8, PAPER);
            }
        }
    }
}

const ARROW: [&str; 7] = ["#...", "##..", "###.", "####", "###.", "##..", "#..."];

const CARTRIDGE: [&str; 8] = [
    "#######.", "########", "#......#", "#......#", "#......#", "########", "########", "########",
];

fn draw_games(lcd: &mut Lcd, layout: &Layout, menu: &Menu, games: &[Game], selected: usize) {
    lcd.fill(NIGHT);
    let (w, h) = (lcd.width(), lcd.height());
    let ms = menu.clock.as_millis() as i64;

    // Title bar: what to do, and how far down the list this is.
    lcd.rect(0, 0, w, TITLE_HEIGHT - 2, TITLE);
    lcd.rect(0, TITLE_HEIGHT - 2, w, 2, TITLE_EDGE);
    let place = format!("{}/{}", selected + 1, games.len());
    let place_x = w - lcd::text_width(&place) - 4;
    let title = ["SELECT A GAME", "SELECT", ""]
        .into_iter()
        .find(|title| 4 + lcd::text_width(title) + ADVANCE < place_x)
        .unwrap_or_default();
    lcd.text(4, 1, title, PAPER);
    lcd.text(place_x, 1, &place, GOLD);

    let scrolls = games.len() > layout.rows;
    let icons = w >= 96;
    let text_x = if icons { 22 } else { 10 };
    let right = if scrolls { w - 6 } else { w - 2 };
    for (row, (index, game)) in (0..).zip(
        games
            .iter()
            .enumerate()
            .skip(layout.first)
            .take(layout.rows),
    ) {
        let y = TITLE_HEIGHT + row * ROW_HEIGHT;
        let current = index == selected;
        let ink = if current { INK } else { TEXT };
        if current {
            lcd.rect(0, y, right + 2, ROW_HEIGHT, GOLD);
            let nudge = i32::from(ms / 300 % 2 == 0);
            lcd.sprite(2 + nudge, y + 2, &ARROW, |c| (c == '#').then_some(INK));
        }
        if icons {
            let shell = match (current, game.color) {
                (true, _) => INK,
                (false, true) => TITLE_EDGE,
                (false, false) => CART,
            };
            lcd.sprite(10, y + 2, &CARTRIDGE, |c| (c == '#').then_some(shell));
        }
        // A title too long for its row slides along under the cursor.
        let over = text_x + lcd::text_width(&game.title) - right;
        let slide = if current && over > 0 {
            marquee(
                menu.clock
                    .saturating_sub(menu.moved.max(BOOT + WIPE))
                    .as_millis() as i64,
                over,
            )
        } else {
            0
        };
        // Elsewhere it ends on a whole letter.
        let right = if current {
            right
        } else {
            text_x + (right - text_x + 1) / ADVANCE * ADVANCE
        };
        lcd.text_within(text_x - slide, y + 2, &game.title, ink, text_x..right);
    }

    if scrolls {
        let track = layout.rows as i32 * ROW_HEIGHT;
        let thumb = (track * layout.rows as i32 / games.len() as i32).max(8);
        let span = (games.len() - layout.rows) as i32;
        let y = TITLE_HEIGHT + (track - thumb) * layout.first as i32 / span;
        lcd.rect(w - 4, TITLE_HEIGHT, 4, track, CITY);
        lcd.rect(w - 4, y, 4, thumb, TITLE_EDGE);
    }

    let mut bottom = h;
    if layout.scene {
        bottom -= SCENE_HEIGHT;
        draw_scene(lcd, bottom, ms);
    }
    if layout.info
        && let Some(game) = games.get(selected)
    {
        let y = bottom - INFO_HEIGHT;
        let kind = if game.color { "GBC" } else { "GB" };
        let about = format!("{kind} {}KB", game.size / 1024);
        let played = game.last_played.map_or_else(|| "NEW!".to_owned(), ago);
        lcd.text(4, y + 2, &about, FAINT);
        let x = w - lcd::text_width(&played) - 4;
        if x > 4 + lcd::text_width(&about) + ADVANCE {
            let color = if game.last_played.is_some() {
                FAINT
            } else {
                GOLD
            };
            lcd.text(x, y + 2, &played, color);
        }
    }
}

/// How far a title `over` pixels too long has slid: a wait, along, a wait,
/// and back to the start.
fn marquee(ms: i64, over: i32) -> i32 {
    const WAIT: i64 = 900;
    const PER_PIXEL: i64 = 40;
    let slide = i64::from(over) * PER_PIXEL;
    let at = ms % (slide + 2 * WAIT);
    ((at - WAIT).clamp(0, slide) / PER_PIXEL) as i32
}

const RAT: [[&str; 10]; 2] = [
    [
        "..................##.........",
        ".................#pp#........",
        "...........#####.#pp##.......",
        ".........##############e#....",
        "........###################..",
        "pp......####################p",
        "..ppp...##################...",
        ".....pppp################....",
        "..........##.......##........",
        ".........##.......##.........",
    ],
    [
        "..................##.........",
        ".................#pp#........",
        "...........#####.#pp##.......",
        ".........##############e#....",
        "pp......###################..",
        "..pp....####################p",
        "....pp..##################...",
        "......ppp################....",
        "...........##.....##.........",
        "............##...##..........",
    ],
];

const CHEESE: [&str; 7] = [
    "........##",
    ".....#####",
    "..########",
    "##########",
    "#oo####o##",
    "#oo##o####",
    "##########",
];

/// A rat after its cheese, past a city that never sleeps.
fn draw_scene(lcd: &mut Lcd, top: i32, ms: i64) {
    let w = lcd.width();
    let ground = top + SCENE_HEIGHT - 4;

    // Skyline: slow, each building's height and windows from its number.
    let far = (ms / 200) as i32;
    for block in far / 12..=(far + w) / 12 {
        let x = block * 12 - far;
        let seed = (block.wrapping_mul(37) ^ (block >> 2)).rem_euclid(97);
        let height = 6 + seed % 4 * 3;
        lcd.rect(x, ground - height, 10 + seed % 3, height, CITY);
        for (wx, wy) in [(2, 3), (6, 3), (2, 7), (6, 7), (2, 11), (6, 11)] {
            if wy + 2 < height && (seed + wx * 3 + wy) % 3 == 0 {
                lcd.rect(x + wx, ground - height + wy, 2, 1, WINDOW);
            }
        }
    }

    // Ground: quick, so the rat seems to run.
    let near = (ms / 25) as i32;
    lcd.rect(0, ground, w, 2, GRASS);
    lcd.rect(0, ground + 2, w, 2, SOIL);
    for x in 0..w {
        if (x + near).rem_euclid(16) < 4 {
            lcd.set(x, ground + 2, GRASS);
        }
    }

    let rat_x = w * 2 / 5 - 14;
    let step = (ms / 110 % 2) as usize;
    lcd.sprite(rat_x, ground - 10, &RAT[step], |c| match c {
        '#' => Some(FUR),
        'p' => Some(PINK),
        'e' => Some(INK),
        _ => None,
    });
    let hop = [0, 1, 2, 1][(ms / 150 % 4) as usize];
    lcd.sprite(rat_x + 38, ground - 8 - hop, &CHEESE, |c| match c {
        '#' => Some(GOLD),
        'o' => Some(Color::Rgb(0xc8, 0x88, 0x10)),
        _ => None,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_size_screen_fits_eight_games_with_the_scene_and_details() {
        let layout = Layout::new(160, 144, 0, 20);
        assert_eq!((layout.rows, layout.first), (8, 0));
        assert!(layout.info && layout.scene);
    }

    #[test]
    fn the_cursor_is_always_on_a_visible_row() {
        for height in [20, 36, 72, 100, 144, 300] {
            for count in [1, 3, 8, 50] {
                for selected in 0..count {
                    let layout = Layout::new(160, height, selected, count);
                    assert!((layout.first..layout.first + layout.rows).contains(&selected));
                }
            }
        }
    }

    #[test]
    fn a_click_finds_the_game_drawn_there() {
        let layout = Layout::new(160, 144, 19, 20);
        assert_eq!(layout.game_at(0), None);
        assert_eq!(layout.game_at(TITLE_HEIGHT), Some(12));
        assert_eq!(layout.game_at(TITLE_HEIGHT + 8 * ROW_HEIGHT), None);
        let short = Layout::new(160, 144, 0, 1);
        assert_eq!(short.game_at(TITLE_HEIGHT + ROW_HEIGHT), None);
        // Twice the size, the same rows.
        let big = Layout::new(320, 288, 0, 20);
        assert_eq!(big.game_at(2 * (TITLE_HEIGHT + ROW_HEIGHT)), Some(1));
    }
}
