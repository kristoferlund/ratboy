<h1 align="center">Ratboy</h1>

<p align="center">
  <strong>A Game Boy in your terminal, drawn in ASCII and played in pixels.</strong>
</p>

<p align="center">
  <a href="https://github.com/kristoferlund/ratboy/releases"><img src="https://img.shields.io/github/v/release/kristoferlund/ratboy?style=flat" alt="Latest release"></a>
  <a href="https://crates.io/crates/ratcn"><img src="https://img.shields.io/badge/built%20with-ratcn-7040e0?style=flat" alt="Built with ratcn"></a>
  <a href="https://ratatui.rs"><img src="https://img.shields.io/badge/powered%20by-Ratatui-0f172a?style=flat" alt="Powered by Ratatui"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/kristoferlund/ratboy?style=flat" alt="MIT license"></a>
</p>

<p align="center">
  <img src="docs/demo.gif" width="560" alt="Ratboy starting up: its logo drops in, the ratcn logo is drawn stroke by stroke, and Ratatui’s rat dashes across to reveal a list of games. A city builder starts, and the console’s buttons light up as the player moves around the city.">
</p>

Ratboy plays Game Boy and Game Boy Color games in the terminal, with sound,
battery saves and save states. The console is ASCII. Everything on its screen,
from the intro to the game itself, is drawn pixel by pixel.

It is also a demo of what a terminal app can be, built with two Rust libraries:

- **[ratcn](https://github.com/kristoferlund/ratcn)** is a library of
  beautifully designed terminal UI components: buttons, dialogs, lists, menus,
  a pixel canvas and more. Use them as they are, or copy them into your project
  and make them your own. See them live, with nothing to install:
  `ssh ratcn.com`
- **[Ratatui](https://github.com/ratatui/ratatui)** is the Rust library for
  terminal user interfaces that ratcn builds on. It takes care of layout, text,
  styling and drawing to the terminal.

## Install

You need [Rust](https://rustup.rs) 1.88 or later, on Linux or macOS.

```sh
cargo install --locked --git https://github.com/kristoferlund/ratboy
```

On Linux, sound also needs the ALSA development files: `libasound2-dev` on
Debian and Ubuntu, `alsa-lib-devel` on Fedora, `alsa-lib` on Arch.

## Play

```sh
ratboy path/to/game.gb     # play one game
ratboy path/to/roms        # choose from a folder of games
ratboy                     # choose from ~/.local/share/ratboy/roms
```

Ratboy comes without games. These are free, and made by people who still write
for the Game Boy:

- [µCity](https://github.com/AntonioND/ucity/releases), a city builder
- [Libbet and the Magic Floor](https://github.com/pinobatch/libbet/releases), a puzzle game
- [Tobu Tobu Girl Deluxe](https://tangramgames.itch.io/tobu-tobu-girl-deluxe), an arcade platformer

<p align="center">
  <img src="docs/playing.png" width="560" alt="A coastal city in µCity, on the screen of a Game Boy drawn in ASCII with its right button lit">
</p>

### Keys

| Key | Does |
|---|---|
| Arrows or WASD | D-pad |
| X or K | A |
| Z or J | B |
| Enter | Start |
| Backspace | Select |
| Tab | Turbo on or off |
| F | Full screen: the picture without the console |
| F5 / F9 | Save state / Load state |
| F2 | Settings |
| Esc | Menu |
| Ctrl+C | Quit |

In the list of games, up and down choose a game, left and right skip five, and
Enter, A or a click plays it. Any key skips the intro.

### Saves

Games that save to their cartridge keep doing so. Ratboy writes those saves
every few seconds, and again when you leave a game or quit, even if you close
the terminal window. Each game also has three slots for save states.

<p align="center">
  <img src="docs/save-states.png" width="560" alt="The Load state dialog, with previews of two saves and one empty slot">
</p>

Saves are kept in `~/.local/share/ratboy`, and settings in
`~/.config/ratboy/settings.toml`.

## Which terminal?

Any terminal with true color will do. Two things make it better:

- **Octants** are Unicode 16 characters that fit 2 × 4 pixels in a cell, four
  times as many as half blocks. Ratboy uses them in Ghostty. If your terminal
  can draw them too, turn them on under **Settings (F2) → Detail → High**.
- **The [kitty keyboard protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/)**
  tells Ratboy when a key is let go, so holding a button works as it should.
  kitty, Ghostty, foot and Alacritty support it, and so does WezTerm with
  `enable_kitty_keyboard`. Elsewhere, Ratboy goes by key repeat.

The Game Boy’s full 160 × 144 pixels take 80 × 37 cells in full screen with
octants, and 160 × 73 with half blocks. The picture shrinks to fit a smaller
window, and where there is no room for the console, the screen fills the window.

## How it is made

If you want to build something like this, the source is a good place to look
around:

- [`src/ui.rs`](src/ui.rs) describes the whole interface from the app’s state:
  the menu, settings and save slots are ratcn’s `Dialog`, `List`, `Cycle`,
  `Checkbox` and `Button`.
- The console’s screen is a ratcn
  [`Canvas`](https://ratcn.com/docs/components/canvas). [`src/lcd.rs`](src/lcd.rs)
  adds a pixel font and shapes, and [`src/intro.rs`](src/intro.rs) and
  [`src/menu.rs`](src/menu.rs) draw with them.
- [`src/widgets.rs`](src/widgets.rs) has a custom component, the save slot
  picker.
- [`src/sfx.rs`](src/sfx.rs) makes the intro’s booms and swooshes from sines,
  squares and noise. There are no recordings.

[Boytacean](https://github.com/joamag/boytacean) emulates the Game Boy itself.

To start an app of your own with ratcn and Ratatui:

```sh
cargo install cargo-ratcn
cargo new my-app
cd my-app
cargo ratcn init
```

The [Getting started guide](https://ratcn.com/docs/getting-started) takes it
from there.

## License

Ratboy is [MIT licensed](LICENSE). The Ratatui logo is from the
[Ratatui](https://github.com/ratatui/ratatui) project, under the
[same license](assets/ratatui-logo.LICENSE). Boytacean is Apache-2.0.

The game in the pictures is [µCity](https://github.com/AntonioND/ucity) by
Antonio Niño Díaz. Ratboy is not affiliated with Nintendo. Game Boy is a
trademark of Nintendo.
