# ratboy

ratboy is a Game Boy and Game Boy Color emulator for the terminal, built with
[ratcn](https://ratcn.com) and [Ratatui](https://ratatui.rs).
[Boytacean](https://github.com/joamag/boytacean) emulates the Game Boy hardware,
from the CPU to the graphics and sound.

![A Game Boy drawn in ASCII, with a list of games on its screen and a rat chasing cheese through a city below them](docs/library.png)

The console around the screen is ASCII; everything on the screen is drawn
pixel by pixel on ratcn’s [Canvas](https://ratcn.com/docs/components/canvas):
the intro, the list of games, and then the game itself, along with the
previews in each save slot. In high
detail mode, octants fit a 2 × 4 grid of pixels into each terminal cell,
four times as many as half blocks.

![A coastal city in µCity rendered at the Game Boy’s native 160 × 144 resolution using octants](docs/playing.png)

## Run it

```sh
cargo run --release -- path/to/game.gb     # play one game
cargo run --release -- path/to/roms        # browse a folder of games
cargo run --release                        # browse ~/.local/share/ratboy/roms
```

Detail is automatic: Ghostty gets **High (octants)**, which fits the full 160 × 144 Game Boy
screen in an 80 × 37 terminal. Other terminals, and Herdr, get **Standard** (half
blocks), which needs 160 × 73 cells for full size. In smaller windows, ratboy
scales the picture down to fit. Those are full-screen sizes (F); with the
console around it the picture is smaller, and where the console does not fit,
ratboy shows the screen alone. If your terminal supports Unicode 16 octants,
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
| Esc | Menu |
| F | Full screen: the picture without the console |
| F5 / F9 | Save state / Load state |
| F2 | Settings |
| Ctrl+C | Quit |

In the list of games, up and down choose a game, left and right skip five, and
Enter, A, or a click plays it. A game goes by its file’s name, without tags such
as `(USA)`, or by the title in the ROM if the file’s name is just a code. The buttons on the console light up as you
press them. In Settings, up and down move between the settings, and left and
right change them.

## Sound

Game audio plays through your default output device, and is muted while the
game is paused or in turbo. Turn it off in Settings (F2).

The intro’s booms and swooshes are not recordings: Ratboy works them out from
sines, squares, and noise as it starts. Any key skips the intro.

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
