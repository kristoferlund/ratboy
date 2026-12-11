# ratboy

A Game Boy and Game Boy Color emulator for the terminal.

![The library](docs/library.png)

The game is drawn with half-block pixels, two to a character cell, each in its
own color. Everything around it is a real UI drawn on top of the game: a game
library, a pause menu, save-state slots with screenshots, settings, and toasts.
ratboy is a showcase for [ratcn](https://github.com/kristoferlund/ratcn) and its
`Canvas` component, which puts pixels and ordinary components on one screen.

Emulation is [Boytacean](https://github.com/joamag/boytacean)'s.

![Playing](docs/playing.png)

## Run it

```sh
cargo run --release -- path/to/game.gb     # play one game
cargo run --release -- path/to/roms        # browse a folder of games
cargo run --release                        # browse ~/.local/share/ratboy/roms
```

In Ghostty the picture is drawn with octants, 2 × 4 pixels to a character
cell, so the full 160 × 144 screen fits in about 84 × 40 cells. Elsewhere it
uses half blocks, 1 × 2 pixels to a cell, which need about 168 × 76 cells for
full size; in a smaller window the picture is scaled down to fit. Switch
between them under Detail in Settings (F2): octants are far sharper, but only
newer terminals draw the glyphs.

Use a terminal with true color. Holding buttons works best in one that supports
the [kitty keyboard protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/),
such as kitty, Ghostty, foot, or Alacritty (WezTerm with `enable_kitty_keyboard`): it reports when a key is let
go. Elsewhere, ratboy guesses how long a key is held from key repeat.

## Keys

| Key | Does |
|---|---|
| Arrows or WASD | D-pad |
| X or K | A |
| Z or J | B |
| Enter | Start |
| Backspace | Select |
| Tab | Turbo on or off (muted while on) |
| Esc | Pause menu |
| F5 / F9 | Save state / Load state |
| F2 | Settings |
| Ctrl+C | Quit |

In the library, arrows choose a game and Enter or a click plays it. Up from
the first game, or `/`, goes to the search; Down, Enter, or Tab goes back to
the results, and Esc clears the search.

## Sound

Game audio plays through your default output device, and is muted while the
game is paused or in turbo. Turn it off in Settings (F2).

## Saves

Battery saves are written every few seconds while they change, and again when
you leave a game or quit, even if the terminal window is closed. Each game has
three save-state slots, shown with the screen they saved.

![Save states](docs/save-states.png)

Everything lives under `~/.local/share/ratboy`, and settings in
`~/.config/ratboy/settings.toml`.

## Free games to try

- [µCity](https://github.com/AntonioND/ucity/releases), a city builder
- [Libbet and the Magic Floor](https://github.com/pinobatch/libbet/releases), a puzzle game
- [Tobu Tobu Girl Deluxe](https://tangramgames.itch.io/tobu-tobu-girl-deluxe), an arcade platformer

## License

MIT. Boytacean is Apache-2.0.
