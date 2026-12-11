//! What the screen shows, declared from state each frame.

use std::marker::PhantomData;

use ratatui::{
    layout::{Alignment, Constraint, Layout, Margin, Rect},
    style::{Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, BorderType, Borders, Paragraph, Wrap},
};
use ratcn::{
    Button, Canvas, Checkbox, Cycle, Dialog, Input, List, ListItem, Pixels, Theme,
    runtime::{DeclareCtx, MouseButton, MouseKind},
};

use crate::{
    app::{MenuItem, Msg, SlotMode, State, TURBO_SPEEDS, ids},
    palette::PALETTES,
    store::{SLOTS, Scaling},
    widgets::{
        self, SlotPicker, badge, blit, draw_console, draw_logo, fit_screen, hints, paint_screen,
        rgb,
    },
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
    if state.play.is_some() {
        play_screen(ctx, state, area, &theme);
    } else {
        library_screen(ctx, state, area, &theme);
    }
}

// ─── Library ────────────────────────────────────────────────────────────────

fn library_screen(ctx: &mut Ctx<'_, '_>, state: &State, area: Rect, theme: &Theme) {
    let page = area.inner(Margin::new(3, 1));
    let page = Rect {
        width: page.width.min(112),
        x: area.x + (area.width.saturating_sub(page.width.min(112))) / 2,
        ..page
    };
    let [header, _, body, _, footer] = Layout::vertical([
        Constraint::Length(6),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(page);

    header_bar(ctx, state, header, theme);

    let footer_hints = hints(
        &[
            ("↑↓", "Browse"),
            ("Enter", "Play"),
            ("/", "Search"),
            ("Ctrl+C", "Quit"),
        ],
        theme,
    );
    ctx.paint_widget(Paragraph::new(footer_hints), footer);

    if state.games.is_empty() {
        empty_library(ctx, state, body, theme);
        return;
    }

    let [list_column, _, preview_column] = Layout::horizontal([
        Constraint::Percentage(45),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(body);
    game_list(ctx, state, list_column, theme);
    preview(ctx, state, preview_column, theme);
}

fn header_bar(ctx: &mut Ctx<'_, '_>, state: &State, area: Rect, theme: &Theme) {
    let [logo_area, _, text_area] = Layout::horizontal([
        Constraint::Length(widgets::LOGO_WIDTH * 2),
        Constraint::Length(3),
        Constraint::Fill(1),
    ])
    .areas(area);
    let (from, to) = (rgb(theme.primary), rgb(theme.accent));
    ctx.component(
        "logo",
        Canvas::new(move |_: &State, pixels: &mut Pixels| draw_logo(pixels, from, to)),
        Rect {
            height: 6,
            ..logo_area
        },
    );
    let count = state.games.len();
    let lines = Text::from(vec![
        Line::from(""),
        Line::from(""),
        Line::styled(
            "Game Boy, in your terminal",
            Style::default()
                .fg(theme.foreground)
                .add_modifier(Modifier::BOLD),
        ),
        Line::styled(
            format!(
                "{} game{} in {}",
                count,
                if count == 1 { "" } else { "s" },
                tilde(&state.roms_dir.display().to_string())
            ),
            Style::default().fg(theme.muted_foreground),
        ),
    ]);
    ctx.paint_widget(Paragraph::new(lines), text_area);
}

fn tilde(path: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() && path.starts_with(&home) => {
            format!("~{}", &path[home.len()..])
        }
        _ => path.to_owned(),
    }
}

fn game_list(ctx: &mut Ctx<'_, '_>, state: &State, area: Rect, theme: &Theme) {
    // The search's top border lines up with the preview card's.
    let [search_area, _, list_area] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(area);

    // The same card as the preview beside it: a rounded border on the
    // surface, lit while the search has focus.
    let searching = state
        .focus
        .path()
        .first()
        .is_some_and(|id| id.as_str() == ids::SEARCH);
    let card = card(theme, if searching { theme.ring } else { theme.border });
    let field = card.inner(search_area);
    ctx.paint_widget(card, search_area);
    // Declared before the list, so Tab goes from the search into the list.
    // The library still opens with the list focused: see `State::new`.
    ctx.component(
        ids::SEARCH,
        Input::new()
            .value(|s: &State| &s.search, Msg::Search)
            .placeholder("Search games…")
            .style(|theme: &Theme| {
                let base = ratcn::InputStyle::from_theme(theme);
                ratcn::InputStyle {
                    background: theme.surface,
                    focused_background: theme.surface,
                    hovered_background: theme.surface,
                    ..base
                }
            })
            .on_submit(|| Msg::SearchDone),
        field,
    );
    // A column of margin either side, so titles line up with the search text.
    let list_area = list_area.inner(Margin::new(1, 0));

    let games = state.visible_games();
    if games.is_empty() {
        ctx.paint_widget(
            Paragraph::new(Line::styled(
                "No games match.",
                Style::default().fg(theme.muted_foreground),
            )),
            Rect {
                height: 1,
                ..list_area
            },
        );
    } else {
        games_list(ctx, &games, list_area, theme);
    }
}

/// The games, two lines each: the title, then kind, size, and when last
/// played.
fn games_list(
    ctx: &mut Ctx<'_, '_>,
    games: &[&crate::library::Game],
    list_area: Rect,
    theme: &Theme,
) {
    let muted = theme.muted_foreground;
    let foreground = theme.foreground;
    let details: Vec<(String, String, bool)> = games
        .iter()
        .map(|game| {
            let played = game.last_played.map_or_else(
                || "Never played".to_owned(),
                |t| format!("Played {}", widgets::ago(t)),
            );
            (
                game.key(),
                format!(
                    "{} · {} KB · {played}",
                    if game.color { "GBC" } else { "GB" },
                    game.size / 1024
                ),
                game.color,
            )
        })
        .collect();
    let list = List::new(
        games
            .iter()
            .map(|game| ListItem::new(game.key(), game.title.clone())),
    )
    .item_focus(
        |s: &State| s.focused_game().map(|g| g.key()),
        Msg::GameFocused,
    )
    .scroll(|s: &State| s.games_scroll, Msg::GamesScrolled)
    .selection(|_: &State| None, Msg::Launch)
    .row_height(2)
    // Rows on the page itself, like a web list, rather than in a well.
    .style(|theme: &Theme| {
        let base = ratcn::ListStyle::from_theme(theme);
        ratcn::ListStyle {
            background: theme.background,
            focused_background: theme.background,
            hovered_background: theme.surface,
            ..base
        }
    })
    .paint_item(move |_: &State, row| {
        let (_, detail, _) = details
            .iter()
            .find(|(key, ..)| key == row.value)
            .cloned()
            .unwrap_or_default();
        // The title always in the foreground, the details always muted, so
        // the two lines read apart whether or not the row is focused.
        let title_style = if row.focused {
            Style::default().fg(foreground).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(foreground)
        };
        Text::from(vec![
            Line::from(Span::styled(row.label.to_owned(), title_style)),
            Line::from(Span::styled(detail, Style::default().fg(muted))),
        ])
    });
    ctx.component(ids::GAMES, list, list_area);
}

/// A rounded card on the surface: the library's panels share it.
fn card(theme: &Theme, border: ratatui::style::Color) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border))
        .style(Style::default().bg(theme.surface))
}

fn preview(ctx: &mut Ctx<'_, '_>, state: &State, area: Rect, theme: &Theme) {
    let Some(game) = state.focused_game() else {
        return;
    };
    let card = card(theme, theme.border);
    let inner = card.inner(area).inner(Margin::new(2, 1));
    ctx.paint_widget(card, area);

    let [screen_area, _, info_area] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(6),
    ])
    .areas(inner);

    // The last screen the game showed, or a little console until its title
    // screen is ready.
    let screen = fit_screen(screen_area, state.settings.detail(), false);
    match state.previews.get(&game.key()).cloned().flatten() {
        Some(frame) => ctx.paint(move |ctx| {
            ctx.with_buffer(screen.area, |_, buf| paint_screen(buf, &screen, &frame));
        }),
        None => {
            let palette = state.palette();
            let console_theme = *theme;
            ctx.component(
                "preview",
                Canvas::new(move |_: &State, pixels: &mut Pixels| {
                    draw_console(pixels, &console_theme, palette);
                }),
                screen.area,
            );
        }
    }

    let kind = if game.color {
        "Game Boy Color"
    } else {
        "Game Boy"
    };
    let played = game.last_played.map_or_else(
        || "Never played".to_owned(),
        |t| format!("Played {}", widgets::ago(t)),
    );
    let text = Text::from(vec![
        Line::styled(
            game.title.clone(),
            Style::default()
                .fg(theme.foreground)
                .add_modifier(Modifier::BOLD),
        ),
        Line::styled(
            format!("{kind} · {} KB", game.size / 1024),
            Style::default().fg(theme.muted_foreground),
        ),
        Line::styled(played, Style::default().fg(theme.muted_foreground)),
    ]);
    ctx.paint_widget(
        Paragraph::new(text),
        Rect {
            height: 3,
            ..info_area
        },
    );
    let play = Button::new("Play").on_press(|| Msg::LaunchFocused);
    let play_area = Rect {
        y: info_area.y + 4,
        width: play.width(),
        height: 1,
        ..info_area
    };
    ctx.component("play", play, play_area);
}

fn empty_library(ctx: &mut Ctx<'_, '_>, state: &State, area: Rect, theme: &Theme) {
    let card = area.centered(Constraint::Length(60), Constraint::Length(9));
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

// ─── Playing ────────────────────────────────────────────────────────────────

fn play_screen(ctx: &mut Ctx<'_, '_>, state: &State, area: Rect, theme: &Theme) {
    let Some(play) = &state.play else {
        return;
    };
    let [top, stage, bottom] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(area.inner(Margin::new(2, 0)));
    let top = Rect { y: top.y, ..top };

    // The game, framed, as large as the stage allows. Declared first so it
    // holds focus: every key goes to the console unless a dialog is open.
    let room = stage.inner(Margin::new(2, 1));
    let screen = fit_screen(
        room,
        state.settings.detail(),
        state.settings.scaling == Scaling::Sharp,
    );
    let bezel = screen.area.outer(Margin::new(2, 1)).intersection(area);
    ctx.paint_widget(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(theme.border))
            .style(Style::default().bg(theme.surface)),
        bezel,
    );
    // The game is a canvas: it draws the frame, in half blocks or octants,
    // and hears the keys and the pointer.
    let screen_canvas = Canvas::new(move |s: &State, pixels: &mut Pixels| {
        if let Some(play) = &s.play {
            blit(pixels, &play.frame, 0, 0, screen.width, screen.height);
        }
    })
    .marker(screen.detail.marker())
    .on_key(|key| Some(Msg::GameKey(key)))
    .on_key_release(|key| Some(Msg::GameKeyReleased(key)))
    .on_mouse(|mouse| {
        (mouse.kind == MouseKind::Click(MouseButton::Right)).then_some(Msg::OpenMenu)
    });
    ctx.component(ids::SCREEN, screen_canvas, screen.area);

    // Top bar: what's playing on the left, status and the menu on the right.
    let mut left = vec![
        Span::styled(
            "ratboy",
            Style::default()
                .fg(theme.primary)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  /  ", Style::default().fg(theme.border)),
        Span::styled(
            play.game.title.clone(),
            Style::default()
                .fg(theme.foreground)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
    ];
    left.push(if play.emu.is_color() {
        badge("GBC", theme.primary_foreground, theme.accent)
    } else {
        badge("GB", theme.foreground, theme.field)
    });
    ctx.paint_widget(Paragraph::new(Line::from(left)), top);

    let menu = Button::new("Menu").ghost().on_press(|| Msg::OpenMenu);
    let menu_area = Rect {
        x: top.right().saturating_sub(menu.width()),
        width: menu.width(),
        ..top
    };
    let mut status = Vec::new();
    if play.turbo {
        status.push(badge(
            &format!("▸▸ {}×", state.settings.turbo),
            theme.background,
            theme.warning,
        ));
        status.push(Span::raw("  "));
    }
    if state.settings.show_fps {
        status.push(Span::styled(
            format!("{} fps", play.fps),
            Style::default().fg(theme.muted_foreground),
        ));
        status.push(Span::raw("  "));
    }
    let status = Line::from(status).alignment(Alignment::Right);
    ctx.paint_widget(
        Paragraph::new(status),
        Rect {
            width: menu_area.x.saturating_sub(top.x + 1),
            ..top
        },
    );
    ctx.component("menu-button", menu, menu_area);

    let controls = hints(
        &[
            ("Esc", "Menu"),
            ("F5", "Save"),
            ("F9", "Load"),
            ("Tab", "Turbo"),
        ],
        theme,
    );
    let controls_width = controls.width();
    ctx.paint_widget(Paragraph::new(controls), bottom);
    let pad = hints(
        &[
            ("←↑↓→", "D-pad"),
            ("X", "A"),
            ("Z", "B"),
            ("Enter", "Start"),
            ("⌫", "Select"),
        ],
        theme,
    )
    .alignment(Alignment::Right);
    // The console's keys only where they fit beside the app's own, rather
    // than running into them in a narrow window.
    if controls_width + pad.width() + 3 <= usize::from(bottom.width) {
        ctx.paint_widget(Paragraph::new(pad), bottom);
    }

    if state.modals.is_open(ids::MENU) {
        ctx.modal(ids::MENU, menu_dialog(state), area);
    } else if state.modals.is_open(ids::SLOTS) {
        ctx.modal(ids::SLOTS, slots_dialog(state, area), area);
    } else if state.modals.is_open(ids::SETTINGS) {
        ctx.modal(ids::SETTINGS, settings_dialog(state), area);
    }
}

const MENU_WIDTH: u16 = 44;

fn menu_dialog(state: &State) -> Dialog<State, Msg> {
    let title = state
        .play
        .as_ref()
        .map_or_else(String::new, |play| play.game.title.clone());
    let rows = MenuItem::ALL.len() as u16;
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
                    "Paused. The game waits for you.",
                    Style::default().fg(theme.muted_foreground),
                )),
                note,
            );
            let width = usize::from(items.width);
            let list = List::new(MenuItem::ALL.map(|item| ListItem::new(item, item.label())))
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

            let detail = Cycle::new(["Standard", "High (octants)"]).selection(
                |s: &State| usize::from(s.settings.detail() == crate::store::Detail::High),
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

            let fps = Checkbox::new("Show in the top bar")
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
