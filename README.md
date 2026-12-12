# ratboy

ratboy is a Game Boy and Game Boy Color emulator for the terminal, built with
[ratcn](https://ratcn.com) and [Ratatui](https://ratatui.rs).
[Boytacean](https://github.com/joamag/boytacean) emulates the Game Boy hardware,
from the CPU to the graphics and sound.

![The ratboy library with µCity selected and its title screen on the right](docs/library.png)

ratcn’s [Canvas](https://ratcn.com/docs/components/canvas) draws the game,
the title screens in the library, and the previews in each save slot. In high
detail mode, octants fit a 2 × 4 grid of pixels into each terminal cell,
four times as many as half blocks.

![A coastal city in µCity rendered at the Game Boy’s native 160 × 144 resolution using octants](docs/playing.png)

## Run it

```sh
cargo run --release -- path/to/game.gb     # play one game
cargo run --release -- path/to/roms        # browse a folder of games
cargo run --release                        # browse ~/.local/share/ratboy/roms
```

Ghostty defaults to **High (octants)**, which fits the full 160 × 144 Game Boy
screen in an 88 × 40 terminal. Other terminals default to **Standard** (half
blocks), which needs 168 × 76 cells for full size. In smaller windows, ratboy
scales the picture down to fit. If your terminal supports Unicode 16 octants,
you can switch to High under **Settings (F2) → Detail**.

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

![The Load state dialog with previews of two saved cities and one empty slot](docs/save-states.png)

Everything lives under `~/.local/share/ratboy`, and settings in
`~/.config/ratboy/settings.toml`.

## Free games to try

- [µCity](https://github.com/AntonioND/ucity/releases), a city builder
- [Libbet and the Magic Floor](https://github.com/pinobatch/libbet/releases), a puzzle game
- [Tobu Tobu Girl Deluxe](https://tangramgames.itch.io/tobu-tobu-girl-deluxe), an arcade platformer

## License

MIT. Boytacean is Apache-2.0.
