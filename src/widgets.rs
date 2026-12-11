//! Drawing helpers and the one custom component: the save-slot picker.

use ratatui::{
    buffer::Buffer,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Widget},
};
use ratcn::{
    CanvasWidget, Pixels, Theme,
    runtime::{
        Component, DeclareCtx, Event, EventCtx, EventResult, KeyCode, MouseButton, MouseKind,
        PaintCtx, PointerShape, ScopeOptions,
    },
};

use crate::{
    emu::{HEIGHT, WIDTH},
    store::{Detail, SLOTS, SlotInfo, now},
};

/// Where a game picture goes and how big it is: its cells, its size in
/// pixels, and how finely it is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Screen {
    pub area: Rect,
    pub width: u16,
    pub height: u16,
    pub detail: Detail,
}

/// The largest game picture that fits `room`, centered in it. Fit keeps the
/// aspect at any size; sharp keeps whole multiples when the room allows even
/// one.
pub fn fit_screen(room: Rect, detail: Detail, sharp: bool) -> Screen {
    let (cw, ch) = detail.cell();
    let (max_w, max_h) = (u32::from(room.width * cw), u32::from(room.height * ch));
    let mut scale = (max_w * 1000 / WIDTH as u32).min(max_h * 1000 / HEIGHT as u32);
    if sharp && scale >= 1000 {
        scale = scale / 1000 * 1000;
    }
    let width = ((WIDTH as u32 * scale / 1000) as u16).max(1);
    let height = ((HEIGHT as u32 * scale / 1000) as u16).max(1);
    let cells = (
        width.div_ceil(cw).min(room.width),
        height.div_ceil(ch).min(room.height),
    );
    Screen {
        area: Rect::new(
            room.x + (room.width - cells.0) / 2,
            room.y + (room.height - cells.1) / 2,
            cells.0,
            cells.1,
        ),
        width,
        height,
        detail,
    }
}

/// Paint `frame` onto `screen`.
pub fn paint_screen(buf: &mut Buffer, screen: &Screen, frame: &[u8]) {
    match screen.detail {
        Detail::Standard => {
            let mut pixels = Pixels::for_area(screen.area);
            blit(&mut pixels, frame, 0, 0, screen.width, screen.height);
            CanvasWidget::new(&pixels).render(screen.area, buf);
        }
        Detail::High => paint_octants(buf, screen.area, frame, screen.width, screen.height),
    }
}

/// Paint `frame` (packed RGB, 160 × 144) over `pixels` starting at `(x, y)`,
/// `w` × `h` pixels big. Shrinking averages each source block, so text and
/// thin lines fade rather than vanish; growing repeats pixels.
pub fn blit(pixels: &mut Pixels, frame: &[u8], x: i32, y: i32, w: u16, h: u16) {
    if frame.len() < WIDTH * HEIGHT * 3 || w == 0 || h == 0 {
        return;
    }
    let (w, h) = (usize::from(w), usize::from(h));
    for dy in 0..h {
        let (sy0, sy1) = span(dy, h, HEIGHT);
        for dx in 0..w {
            let (sx0, sx1) = span(dx, w, WIDTH);
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for sy in sy0..sy1 {
                let row = sy * WIDTH;
                for sx in sx0..sx1 {
                    let i = (row + sx) * 3;
                    r += u32::from(frame[i]);
                    g += u32::from(frame[i + 1]);
                    b += u32::from(frame[i + 2]);
                    n += 1;
                }
            }
            let color = Color::Rgb((r / n) as u8, (g / n) as u8, (b / n) as u8);
            pixels.set(x + dx as i32, y + dy as i32, color);
        }
    }
}

/// The source rows (or columns) that destination `d` of `dst` covers.
fn span(d: usize, dst: usize, src: usize) -> (usize, usize) {
    let start = d * src / dst;
    let end = ((d + 1) * src / dst).max(start + 1).min(src);
    (start, end)
}

/// 3 × 5 pixel glyphs for the wordmark, row by row, `#` lit.
const GLYPHS: [(char, [&str; 5]); 6] = [
    ('R', ["##.", "#.#", "##.", "#.#", "#.#"]),
    ('A', [".#.", "#.#", "###", "#.#", "#.#"]),
    ('T', ["###", ".#.", ".#.", ".#.", ".#."]),
    ('B', ["##.", "#.#", "##.", "#.#", "##."]),
    ('O', [".#.", "#.#", "#.#", "#.#", ".#."]),
    ('Y', ["#.#", "#.#", ".#.", ".#.", ".#."]),
];

/// Width in pixels (= cells) of the wordmark.
pub const LOGO_WIDTH: u16 = 6 * 4 - 1;

/// "ratboy" in a pixel font at twice its size, shaded from `from` to `to`
/// left to right. Fits 46 × 12 pixels: 46 cells by 6 rows.
pub fn draw_logo(pixels: &mut Pixels, from: [u8; 3], to: [u8; 3]) {
    let span = f32::from(LOGO_WIDTH * 2 - 1);
    for (index, (_, rows)) in GLYPHS.iter().enumerate() {
        let left = index as i32 * 8;
        for (y, row) in rows.iter().enumerate() {
            for (x, lit) in row.chars().enumerate() {
                if lit == '#' {
                    let px = left + x as i32 * 2;
                    let color = lerp(from, to, px as f32 / span);
                    pixels.fill_rect(px, y as i32 * 2 + 1, 2, 2, color);
                }
            }
        }
    }
}

pub fn lerp(from: [u8; 3], to: [u8; 3], t: f32) -> Color {
    let channel = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    Color::Rgb(
        channel(from[0], to[0]),
        channel(from[1], to[1]),
        channel(from[2], to[2]),
    )
}

pub fn rgb(color: Color) -> [u8; 3] {
    match color {
        Color::Rgb(r, g, b) => [r, g, b],
        _ => [128, 128, 128],
    }
}

/// A little console, for games that have never been played and so have no
/// screenshot: body, screen, d-pad, buttons.
pub fn draw_console(pixels: &mut Pixels, theme: &Theme, palette: [[u8; 3]; 4]) {
    let (w, h) = (i32::from(pixels.width()), i32::from(pixels.height()));
    let body_h = (h - 2).min(w * 3 / 2);
    let body_w = body_h * 2 / 3;
    let (x, y) = ((w - body_w) / 2, (h - body_h) / 2);
    let body = theme.field;
    let edge = theme.border;
    pixels.fill_rect(x, y, body_w, body_h, body);
    pixels.rect(x, y, body_w, body_h, edge);
    // Screen bezel and screen.
    let (sx, sy, sw) = (x + body_w / 8, y + body_h / 10, body_w - body_w / 4);
    let sh = sw * 9 / 10;
    pixels.fill_rect(sx, sy, sw, sh, theme.background);
    let [light, ..] = palette;
    let inset = (sw / 10).max(1);
    let screen = Color::Rgb(light[0], light[1], light[2]);
    pixels.fill_rect(
        sx + inset,
        sy + inset,
        sw - 2 * inset,
        sh - 2 * inset,
        screen,
    );
    // D-pad.
    let pad_y = sy + sh + body_h / 8;
    let arm = (body_w / 14).max(1);
    let (cx, cy) = (x + body_w / 4, pad_y + arm * 2);
    pixels.fill_rect(cx - arm * 3 / 2, cy - arm / 2, arm * 3, arm.max(1), edge);
    pixels.fill_rect(cx - arm / 2, cy - arm * 3 / 2, arm.max(1), arm * 3, edge);
    // A and B.
    let radius = (arm * 2 / 3).max(1);
    pixels.fill_circle(x + body_w * 3 / 4 + arm, cy - arm, radius, theme.primary);
    pixels.fill_circle(x + body_w * 3 / 4 - arm, cy + arm / 2, radius, theme.accent);
}

/// One key hint: the key in a raised chip, then what it does, muted.
pub fn hint<'a>(key: &'a str, label: &'a str, theme: &Theme) -> Vec<Span<'a>> {
    vec![
        Span::styled(
            format!(" {key} "),
            Style::default().fg(theme.foreground).bg(theme.field),
        ),
        Span::styled(
            format!(" {label}"),
            Style::default().fg(theme.muted_foreground),
        ),
    ]
}

/// Hints in a row, spaced apart.
pub fn hints<'a>(items: &[(&'a str, &'a str)], theme: &Theme) -> Line<'a> {
    let mut spans = Vec::new();
    for (index, (key, label)) in items.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("   "));
        }
        spans.extend(hint(key, label, theme));
    }
    Line::from(spans)
}

/// A small colored label, like a badge on a web page.
pub fn badge(text: &str, fg: Color, bg: Color) -> Span<'static> {
    Span::styled(
        format!(" {text} "),
        Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
    )
}

/// "3 min ago", "yesterday", "12 Mar"-style ages, kept coarse.
pub fn ago(then: u64) -> String {
    let seconds = now().saturating_sub(then);
    match seconds {
        0..60 => "just now".into(),
        60..3_600 => format!("{} min ago", seconds / 60),
        3_600..86_400 => format!("{} h ago", seconds / 3_600),
        86_400..172_800 => "yesterday".into(),
        _ => format!("{} days ago", seconds / 86_400),
    }
}

/// Three save slots side by side, each a card with the screen it saved.
///
/// The cursor lives in app state; Left and Right move it, Enter or a click
/// chooses. One focusable component rather than three, so the arrow keys
/// move between cards the way they would in a native picker.
pub struct SlotPicker<S, M> {
    pub slots: [Option<SlotInfo>; SLOTS],
    pub cursor: usize,
    pub on_move: fn(usize) -> M,
    pub on_choose: fn(usize) -> M,
    pub detail: Detail,
    pub marker: std::marker::PhantomData<S>,
}

impl<S, M> SlotPicker<S, M> {
    /// The cards' areas inside `area`, left to right.
    fn cards(area: Rect) -> [Rect; SLOTS] {
        let gap = 2;
        let width = (area.width.saturating_sub(gap * (SLOTS as u16 - 1))) / SLOTS as u16;
        std::array::from_fn(|i| {
            Rect::new(
                area.x + i as u16 * (width + gap),
                area.y,
                width,
                area.height,
            )
        })
    }

    /// Card height for cards of `width` cells: border, a gap, the thumbnail,
    /// a gap, two lines of text, border.
    pub fn card_height(width: u16, detail: Detail) -> u16 {
        let (cw, ch) = detail.cell();
        let pixels_wide = u32::from(width.saturating_sub(4) * cw);
        let rows = (pixels_wide * HEIGHT as u32 / WIDTH as u32).div_ceil(u32::from(ch)) as u16;
        rows + 6
    }
}

impl<S: 'static, M: 'static> Component<S, M> for SlotPicker<S, M> {
    fn declare(&mut self, _ctx: &mut DeclareCtx<'_, S, M>) {}

    fn scope_options(&self, _state: &S) -> ScopeOptions {
        ScopeOptions::default().focusable(true)
    }

    fn paint(&mut self, ctx: &mut PaintCtx<'_, S>) {
        let theme = *ctx.theme;
        let focused = ctx.focused();
        let hover = ctx.hover_position();
        let cards = Self::cards(ctx.area());
        let detail = self.detail;
        let slots = self.slots.clone();
        let cursor = self.cursor;
        ctx.with_buffer(ctx.area(), |_, buf| {
            for (index, card) in cards.into_iter().enumerate() {
                let current = index == cursor;
                let hovered = hover.is_some_and(|p| card.contains(p));
                paint_card(
                    buf,
                    card,
                    index,
                    slots[index].as_ref(),
                    current,
                    focused,
                    hovered,
                    detail,
                    &theme,
                );
            }
        });
        ctx.set_pointer_shape(PointerShape::Pointer);
    }

    fn handle_event(
        &mut self,
        event: &Event,
        _state: &S,
        ctx: &mut EventCtx<'_>,
    ) -> EventResult<M> {
        match event {
            Event::Mouse(mouse) => {
                let at = ratatui::layout::Position::new(mouse.column, mouse.row);
                let Some(index) = Self::cards(ctx.area())
                    .iter()
                    .position(|card| card.contains(at))
                else {
                    return EventResult::Ignored;
                };
                match mouse.kind {
                    MouseKind::Click(MouseButton::Left) => {
                        EventResult::Emit((self.on_choose)(index))
                    }
                    MouseKind::Moved if index != self.cursor => {
                        EventResult::Emit((self.on_move)(index))
                    }
                    _ => EventResult::Ignored,
                }
            }
            Event::Key(key) if !key.modifiers.any() => match key.code {
                KeyCode::Left if self.cursor > 0 => {
                    EventResult::Emit((self.on_move)(self.cursor - 1))
                }
                KeyCode::Right if self.cursor + 1 < SLOTS => {
                    EventResult::Emit((self.on_move)(self.cursor + 1))
                }
                KeyCode::Char(c @ '1'..='3') => {
                    EventResult::Emit((self.on_choose)(c as usize - '1' as usize))
                }
                KeyCode::Enter | KeyCode::Char(' ') => {
                    EventResult::Emit((self.on_choose)(self.cursor))
                }
                _ => EventResult::Ignored,
            },
            _ => EventResult::Ignored,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_card(
    buf: &mut Buffer,
    card: Rect,
    index: usize,
    slot: Option<&SlotInfo>,
    current: bool,
    focused: bool,
    hovered: bool,
    detail: Detail,
    theme: &Theme,
) {
    let border = if current && focused {
        theme.ring
    } else if current || hovered {
        theme.muted_foreground
    } else {
        theme.border
    };
    let fill = theme.surface;
    Clear.render(card, buf);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border))
        .style(Style::default().bg(fill));
    let inner = block.inner(card);
    block.render(card, buf);
    if inner.width < 4 || inner.height < 4 {
        return;
    }
    let room = Rect::new(
        inner.x + 1,
        inner.y + 1,
        inner.width.saturating_sub(2),
        inner.height.saturating_sub(4),
    );
    let screen = fit_screen(room, detail, false);
    let thumb_cells = screen.area;
    match slot.and_then(|slot| slot.thumbnail.as_ref()) {
        Some(frame) => paint_screen(buf, &screen, frame),
        None => {
            buf.set_style(thumb_cells, Style::default().bg(theme.background));
            let middle = Rect::new(
                thumb_cells.x,
                thumb_cells.y + thumb_cells.height / 2,
                thumb_cells.width,
                1,
            );
            Paragraph::new("Empty")
                .alignment(Alignment::Center)
                .style(
                    Style::default()
                        .fg(theme.muted_foreground)
                        .bg(theme.background),
                )
                .render(middle, buf);
        }
    }
    let text_y = thumb_cells.bottom() + 1;
    let title = Line::from(vec![Span::styled(
        format!("Slot {}", index + 1),
        Style::default()
            .fg(theme.foreground)
            .add_modifier(Modifier::BOLD),
    )])
    .alignment(Alignment::Center);
    let when = slot.map_or_else(|| "Never saved".to_owned(), |slot| ago(slot.saved_at));
    let detail = Line::styled(when, Style::default().fg(theme.muted_foreground))
        .alignment(Alignment::Center);
    if text_y < inner.bottom() {
        title.render(Rect::new(inner.x, text_y, inner.width, 1), buf);
    }
    if text_y + 1 < inner.bottom() {
        detail.render(Rect::new(inner.x, text_y + 1, inner.width, 1), buf);
    }
}

/// Paint `frame` (packed RGB, 160 × 144) into `area` with octant glyphs: each
/// cell is 2 × 4 pixels, four times as many as half-blocks, at the cost of
/// two colors per cell instead of two per pixel pair.
///
/// Each cell's eight pixels are split into two groups by color (a two-means
/// split seeded with the pair that differ most), each group painted in its
/// average. Game Boy art has four shades, so most cells hold one or two and
/// lose nothing.
pub fn paint_octants(buf: &mut Buffer, area: Rect, frame: &[u8], w: u16, h: u16) {
    use ratatui::symbols::pixel::OCTANTS;
    if frame.len() < WIDTH * HEIGHT * 3 || w == 0 || h == 0 {
        return;
    }
    let mut pixels = vec![[0u8; 3]; usize::from(w) * usize::from(h)];
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let (dx, dy) = (i % usize::from(w), i / usize::from(w));
        let (sx0, sx1) = span(dx, usize::from(w), WIDTH);
        let (sy0, sy1) = span(dy, usize::from(h), HEIGHT);
        let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
        for sy in sy0..sy1 {
            for sx in sx0..sx1 {
                let j = (sy * WIDTH + sx) * 3;
                r += u32::from(frame[j]);
                g += u32::from(frame[j + 1]);
                b += u32::from(frame[j + 2]);
                n += 1;
            }
        }
        *pixel = [(r / n) as u8, (g / n) as u8, (b / n) as u8];
    }
    let dist = |a: [u8; 3], b: [u8; 3]| {
        a.iter()
            .zip(b)
            .map(|(&x, y)| (i32::from(x) - i32::from(y)).pow(2))
            .sum::<i32>()
    };
    let cells_w = area.width.min(w.div_ceil(2));
    let cells_h = area.height.min(h.div_ceil(4));
    for cy in 0..cells_h {
        for cx in 0..cells_w {
            let mut cell = [[0u8; 3]; 8];
            for (k, slot) in cell.iter_mut().enumerate() {
                let (px, py) = (usize::from(cx) * 2 + k % 2, usize::from(cy) * 4 + k / 2);
                let (px, py) = (px.min(usize::from(w) - 1), py.min(usize::from(h) - 1));
                *slot = pixels[py * usize::from(w) + px];
            }
            // Seed with the most different pair, then settle once.
            let (mut a, mut b) = (cell[0], cell[0]);
            let mut best = -1;
            for i in 0..8 {
                for j in i + 1..8 {
                    let d = dist(cell[i], cell[j]);
                    if d > best {
                        best = d;
                        (a, b) = (cell[i], cell[j]);
                    }
                }
            }
            let mut pattern = 0usize;
            for _ in 0..2 {
                pattern = 0;
                let (mut sa, mut sb) = ([0u32; 3], [0u32; 3]);
                let (mut na, mut nb) = (0u32, 0u32);
                for (k, &c) in cell.iter().enumerate() {
                    if dist(c, a) <= dist(c, b) {
                        pattern |= 1 << k;
                        for i in 0..3 {
                            sa[i] += u32::from(c[i]);
                        }
                        na += 1;
                    } else {
                        for i in 0..3 {
                            sb[i] += u32::from(c[i]);
                        }
                        nb += 1;
                    }
                }
                if na > 0 {
                    a = sa.map(|v| (v / na) as u8);
                }
                if nb > 0 {
                    b = sb.map(|v| (v / nb) as u8);
                }
            }
            let (fg, bg) = (Color::Rgb(a[0], a[1], a[2]), Color::Rgb(b[0], b[1], b[2]));
            if let Some(cell) = buf.cell_mut((area.x + cx, area.y + cy)) {
                if pattern == 0xff {
                    cell.set_symbol(" ").set_bg(fg);
                } else {
                    let mut symbol = [0u8; 4];
                    cell.set_symbol(OCTANTS[pattern].encode_utf8(&mut symbol))
                        .set_fg(fg)
                        .set_bg(bg);
                }
                cell.modifier = Modifier::empty();
            }
        }
    }
}
