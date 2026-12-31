//! What the screen shows, declared from state each frame.

use std::marker::PhantomData;

use ratatui::{
    layout::{Alignment, Constraint, Layout, Margin, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
};
use ratcn::{
    Button, Canvas, Checkbox, Cycle, Dialog, List, ListItem, Pixels, Theme,
    runtime::{DeclareCtx, MouseButton, MouseKind, ScrollDirection},
};

use crate::{
    app::{MenuItem, Msg, SlotMode, State, TURBO_SPEEDS, ids},
    menu,
    palette::PALETTES,
    store::{Detail, SLOTS, Scaling},
    widgets::{self, SlotPicker, badge, blit, hints},
};

type Ctx<'a, 'b> = DeclareCtx<'a, State, Msg>;

pub fn view(ctx: &mut Ctx<'_, '_>, state: &State, area: Rect) {
    let theme = *ctx.theme;
    ctx.paint(move |ctx| {
        let background = ctx.theme.background;
        ctx.with_buffer(area, |area, buf| {
            buf.set_style(area, Style::default().bg(background))
        });
    });
    let stage = state.stage();
    if let Some(device) = stage.device {
        ctx.paint(move |ctx| {
            let (theme, state) = (*ctx.theme, ctx.state());
            ctx.with_buffer(area, |_, buf| {
                device.paint(buf, |button| state.lit(button), &theme);
            });
        });
    }
    footer(ctx, state, stage.footer, &theme);
    let playing = state.play.is_some();
    let mut canvas = stage.screen;
    if !playing && stage.device.is_none() && canvas.width * state.settings.detail().cell().0 < 96 {
        // The titles need the width more than the menu needs its shape.
        canvas = stage.room;
    }
    screen(ctx, state, canvas);
    let status = Line::from(status(state, &theme)).alignment(Alignment::Right);
    ctx.paint_widget(Paragraph::new(status), Rect { height: 1, ..area });

    if !playing && state.games.is_empty() && !state.menu.booting() {
        empty_library(ctx, state, area, &theme);
    }
    if state.modals.is_open(ids::MENU) {
        ctx.modal(ids::MENU, menu_dialog(state), area);
    } else if state.modals.is_open(ids::SLOTS) {
        ctx.modal(ids::SLOTS, slots_dialog(state, area), area);
    } else if state.modals.is_open(ids::SETTINGS) {
        ctx.modal(ids::SETTINGS, settings_dialog(state), area);
    }
}

/// The console's screen: the games to choose from, then the one chosen, on
/// the same canvas. It holds focus, so every key goes to the console unless
/// a dialog is open.
fn screen(ctx: &mut Ctx<'_, '_>, state: &State, area: Rect) {
    let marker = state.settings.detail().marker();
    let Some((width, height)) = marker.pixel_size(area) else {
        return;
    };
    let playing = state.play.is_some();
    let layout = menu::Layout::new(width, height, state.selected(), state.games.len());
    let canvas = Canvas::new(|s: &State, pixels: &mut Pixels| {
        let Some(play) = &s.play else {
            menu::draw(pixels, &s.menu, &s.games, s.selected());
            return;
        };
        let (width, height) = (pixels.width(), pixels.height());
        let sharp = s.settings.scaling == Scaling::Sharp;
        let (w, h) = widgets::fit_pixels(width, height, sharp);
        pixels.fill(Color::Rgb(0, 0, 0));
        let (x, y) = (i32::from(width - w) / 2, i32::from(height - h) / 2);
        blit(pixels, &play.frame, x, y, w, h);
    })
    .marker(marker)
    .on_key(|key| Some(Msg::Key(key)))
    .on_key_release(|key| Some(Msg::KeyReleased(key)))
    .on_mouse(move |mouse| match mouse.kind {
        MouseKind::Click(MouseButton::Right) => Some(Msg::OpenMenu),
        _ if playing => None,
        MouseKind::Click(MouseButton::Left) => layout.game_at(mouse.y).map(Msg::MenuPicked),
        MouseKind::Scroll(ScrollDirection::Up) => Some(Msg::MenuScrolled(-1)),
        MouseKind::Scroll(ScrollDirection::Down) => Some(Msg::MenuScrolled(1)),
        _ => None,
    });
    ctx.component(ids::SCREEN, canvas, area);
}

// ─── Around the console ─────────────────────────────────────────────────────

/// What the keys do, centered: the app's own, and in a game the console's.
/// The most needed come first, and the last give way in a narrow window.
fn footer(ctx: &mut Ctx<'_, '_>, state: &State, area: Rect, theme: &Theme) {
    let full_screen = state.console_fits().then_some((
        "F",
        if state.full_screen {
            "Exit full screen"
        } else {
            "Full screen"
        },
    ));
    let mut keys = Vec::new();
    if state.play.is_some() {
        keys.push(("Esc", "Menu"));
        keys.extend(full_screen);
        keys.extend([
            ("F5", "Save"),
            ("F9", "Load"),
            ("Tab", "Turbo"),
            ("X", "A"),
            ("Z", "B"),
            ("Enter", "Start"),
            ("⌫", "Select"),
        ]);
    } else {
        keys.push(("Enter", "Play"));
        keys.push(("Esc", "Menu"));
        keys.extend(full_screen);
        keys.extend([("↑↓", "Browse"), ("Ctrl+C", "Quit")]);
    }
    while keys.len() > 1 && hints(&keys, theme).width() > usize::from(area.width) {
        keys.pop();
    }
    ctx.paint_widget(
        Paragraph::new(hints(&keys, theme)).alignment(Alignment::Center),
        area,
    );
}

/// Turbo and the frame rate, while there is something to say.
fn status(state: &State, theme: &Theme) -> Vec<Span<'static>> {
    let mut status = Vec::new();
    let Some(play) = &state.play else {
        return status;
    };
    if play.turbo {
        status.push(badge(
            &format!("▸▸ {}×", state.settings.turbo),
            theme.background,
            theme.warning,
        ));
        status.push(Span::raw(" "));
    }
    if state.settings.show_fps {
        status.push(Span::styled(
            format!(" {} fps ", play.fps),
            Style::default()
                .fg(theme.muted_foreground)
                .bg(theme.background),
        ));
    }
    status
}

fn tilde(path: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() && path.starts_with(&home) => {
            format!("~{}", &path[home.len()..])
        }
        _ => path.to_owned(),
    }
}

fn empty_library(ctx: &mut Ctx<'_, '_>, state: &State, area: Rect, theme: &Theme) {
    let card = area.centered(Constraint::Length(60), Constraint::Length(9));
    ctx.paint_widget(Clear, card);
    ctx.paint_widget(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(theme.border))
            .style(Style::default().bg(theme.surface)),
        card,
    );
    let text = Text::from(vec![
        Line::styled(
            "No games yet",
            Style::default()
                .fg(theme.foreground)
                .add_modifier(Modifier::BOLD),
        ),
        Line::from(""),
        Line::styled(
            format!(
                "Put .gb or .gbc files in {}, or start ratboy with a ROM or a folder:",
                tilde(&state.roms_dir.display().to_string())
            ),
            Style::default().fg(theme.muted_foreground),
        ),
        Line::from(""),
        Line::styled(
            "ratboy ~/roms/game.gb",
            Style::default().fg(theme.foreground).bg(theme.field),
        ),
    ]);
    ctx.paint_widget(
        Paragraph::new(text)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        card.inner(Margin::new(3, 1)),
    );
}

// ─── Dialogs ────────────────────────────────────────────────────────────────

const MENU_WIDTH: u16 = 44;

fn menu_dialog(state: &State) -> Dialog<State, Msg> {
    let title = state
        .play
        .as_ref()
        .map_or_else(|| "Ratboy".to_owned(), |play| play.game.title.clone());
    let playing = state.play.is_some();
    let full_screen = state.full_screen;
    let choices = MenuItem::all(playing);
    let rows = choices.len() as u16;
    Dialog::new()
        .title(title)
        .outer_width(MENU_WIDTH)
        .on_dismiss(|| Msg::CloseDialog)
        .content(rows + 2, move |ctx| {
            let theme = *ctx.theme;
            let [note, _, items] = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Fill(1),
            ])
            .areas(ctx.area());
            ctx.paint_widget(
                Paragraph::new(Line::styled(
                    if playing {
                        "Paused. The game waits for you."
                    } else {
                        "The games wait for you."
                    },
                    Style::default().fg(theme.muted_foreground),
                )),
                note,
            );
            let width = usize::from(items.width);
            let list = List::new(choices.iter().map(|&item| {
                let label = match item {
                    MenuItem::FullScreen if full_screen => "Exit full screen",
                    MenuItem::Resume if !playing => "Back to the games",
                    _ => item.label(),
                };
                ListItem::new(item, label)
            }))
            .item_focus(|s: &State| s.menu_focus, Msg::MenuFocused)
            .selection(|_: &State| None, Msg::Menu)
            .paint_item(move |_: &State, row| {
                // Flush to both edges: the label at the left, its key
                // at the right, no padding either side.
                let shortcut = row.value.shortcut();
                let gap =
                    width.saturating_sub(row.label.chars().count() + shortcut.chars().count());
                Text::from(Line::from(vec![
                    Span::raw(row.label.to_owned()),
                    Span::raw(" ".repeat(gap)),
                    Span::styled(
                        shortcut.to_owned(),
                        Style::default().fg(theme.muted_foreground),
                    ),
                ]))
            });
            ctx.component("items", list, items);
        })
}

fn slots_dialog(state: &State, screen: Rect) -> Dialog<State, Msg> {
    let width = screen.width.saturating_sub(8).min(110);
    let card_width = (width.saturating_sub(4 + 2 * 2)) / SLOTS as u16;
    let card_height = SlotPicker::<State, Msg>::card_height(card_width, state.settings.detail())
        .min(screen.height.saturating_sub(12).max(8));
    let (title, description, verb) = match state.slot_mode {
        SlotMode::Save => (
            "Save state",
            "Choose a slot to save into. Saving over a slot replaces it.",
            "Save",
        ),
        SlotMode::Load => ("Load state", "Pick up where a save left off.", "Load"),
    };
    let picker = SlotPicker {
        slots: state.slots.clone(),
        cursor: state.slot_cursor,
        on_move: Msg::SlotCursor,
        on_choose: Msg::SlotChosen,
        detail: state.settings.detail(),
        marker: PhantomData,
    };
    let cursor = state.slot_cursor;
    Dialog::new()
        .title(title)
        .outer_width(width)
        .on_dismiss(|| Msg::CloseDialog)
        .content(card_height + 2, move |ctx| {
            let muted = ctx.theme.muted_foreground;
            let [note, _, cards] = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Fill(1),
            ])
            .areas(ctx.area());
            ctx.paint_widget(
                Paragraph::new(Line::styled(description, Style::default().fg(muted))),
                note,
            );
            ctx.component("picker", picker, cards);
        })
        .action(
            "choose",
            Button::new(format!("{verb} slot {}", cursor + 1))
                .on_press(move || Msg::SlotChosen(cursor)),
        )
        .action(
            "cancel",
            Button::new("Cancel")
                .secondary()
                .on_press(|| Msg::CloseDialog),
        )
}

fn settings_dialog(state: &State) -> Dialog<State, Msg> {
    let color = state.play.as_ref().is_some_and(|play| play.emu.is_color());
    Dialog::new()
        .title("Settings")
        .outer_width(58)
        .on_dismiss(|| Msg::CloseDialog)
        .content(13, move |ctx| {
            let theme = *ctx.theme;
            let [note, _, area] = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Fill(1),
            ])
            .areas(ctx.area());
            ctx.paint_widget(
                Paragraph::new(Line::styled(
                    "Changes apply right away.",
                    Style::default().fg(theme.muted_foreground),
                )),
                note,
            );
            let rows: [Rect; 6] = Layout::vertical([Constraint::Length(1); 6])
                .spacing(1)
                .areas(area);
            let label =
                |text: &'static str| Span::styled(text, Style::default().fg(theme.foreground));
            let control_x = area.x + 18;
            for (row, text) in rows.iter().zip([
                "Palette",
                "Detail",
                "Scaling",
                "Turbo speed",
                "Frame rate",
                "Sound",
            ]) {
                ctx.paint_widget(Paragraph::new(Line::from(label(text))), *row);
            }

            let palette = Cycle::new(PALETTES.iter().map(|p| p.name))
                .selection(
                    |s: &State| s.settings.palette % PALETTES.len(),
                    Msg::Palette,
                )
                .disabled(color);
            let palette_area = Rect {
                x: control_x,
                width: palette.width(),
                ..rows[0]
            };
            ctx.component("palette", palette, palette_area);
            // The four shades, or why there are none.
            let swatch_area = Rect {
                x: palette_area.right() + 2,
                width: area.right().saturating_sub(palette_area.right() + 2),
                ..rows[0]
            };
            if color {
                ctx.paint_widget(
                    Paragraph::new(Span::styled(
                        "set by the game",
                        Style::default().fg(theme.muted_foreground),
                    )),
                    swatch_area,
                );
            } else {
                ctx.component(
                    "swatch",
                    Canvas::new(|s: &State, pixels: &mut Pixels| {
                        for (i, [r, g, b]) in s.palette().into_iter().enumerate() {
                            pixels.fill_rect(
                                i as i32 * 3,
                                0,
                                3,
                                2,
                                ratatui::style::Color::Rgb(r, g, b),
                            );
                        }
                    }),
                    Rect {
                        width: 12,
                        ..swatch_area
                    },
                );
            }

            let detail = Cycle::new(["Automatic", "Standard", "High (octants)"]).selection(
                |s: &State| match s.settings.detail {
                    None => 0,
                    Some(Detail::Standard) => 1,
                    Some(Detail::High) => 2,
                },
                Msg::Detail,
            );
            ctx.component(
                "detail",
                detail.align(Alignment::Left),
                Rect {
                    x: control_x,
                    width: 18,
                    ..rows[1]
                },
            );

            let scaling = Cycle::new(["Fit window", "Sharp pixels"]).selection(
                |s: &State| usize::from(s.settings.scaling == Scaling::Sharp),
                Msg::Scaling,
            );
            ctx.component(
                "scaling",
                scaling.align(Alignment::Left),
                Rect {
                    x: control_x,
                    width: 16,
                    ..rows[2]
                },
            );

            let turbo = Cycle::new(TURBO_SPEEDS.map(|speed| format!("{speed}×"))).selection(
                |s: &State| {
                    TURBO_SPEEDS
                        .iter()
                        .position(|&speed| speed == s.settings.turbo)
                        .unwrap_or(1)
                },
                Msg::Turbo,
            );
            ctx.component(
                "turbo",
                turbo,
                Rect {
                    x: control_x,
                    width: 6,
                    ..rows[3]
                },
            );

            let fps = Checkbox::new("Show while playing")
                .checked(|s: &State| s.settings.show_fps, Msg::ShowFps);
            ctx.component(
                "fps",
                fps,
                Rect {
                    x: control_x,
                    width: 22,
                    ..rows[4]
                },
            );

            let sound =
                Checkbox::new("Play game audio").checked(|s: &State| s.settings.sound, Msg::Sound);
            ctx.component(
                "sound",
                sound,
                Rect {
                    x: control_x,
                    width: 20,
                    ..rows[5]
                },
            );
        })
        .action("done", Button::new("Done").on_press(|| Msg::CloseDialog))
}
