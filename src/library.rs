//! The ROMs in a directory, with what their headers and the store say about
//! them.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use crate::{emu, store::GameStore};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub path: PathBuf,
    /// What to call it: see [`title`].
    pub title: String,
    pub color: bool,
    pub size: usize,
    pub last_played: Option<u64>,
    store: GameStore,
}

impl Game {
    pub fn read(path: &Path) -> Option<Self> {
        let rom = fs::read(path).ok()?;
        // Smaller than a header can't be a game.
        if rom.len() < 0x150 {
            return None;
        }
        let store = GameStore::for_rom(path, &rom);
        Some(Self {
            last_played: store.meta().last_played,
            store,
            path: path.to_path_buf(),
            title: title(&stem(path), &emu::header_title(&rom)),
            color: emu::is_color(&rom),
            size: rom.len(),
        })
    }

    pub fn store(&self) -> GameStore {
        self.store.clone()
    }

    /// The path as a list key: unique, and stable across rescans.
    pub fn key(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A game's name, from its file's name and its header.
///
/// The header has room for 11 to 16 capitals, so what it holds is often cut
/// short or a working title: `ZELDA NAYRU` is Oracle of Ages. A file named in
/// words knows better. One named in a hurry, like `tobudx`, does not.
fn title(stem: &str, header: &str) -> String {
    let name = file_title(stem);
    let in_words = name.contains(' ')
        || name.len() < stem.trim().len()
        || (name.contains(char::is_uppercase) && name.contains(char::is_lowercase));
    if !name.is_empty() && (in_words || header.is_empty()) {
        name
    } else if header.is_empty() {
        stem.to_owned()
    } else {
        pretty_title(header)
    }
}

/// A file name without its tags, and with its article back in front:
/// `Legend of Zelda, The - Oracle of Ages (USA)` is
/// `The Legend of Zelda - Oracle of Ages`.
fn file_title(stem: &str) -> String {
    let name = stem.replace('_', " ");
    let name = name.split(['(', '[']).next().unwrap_or_default();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let (main, rest) = name.split_once(" - ").unwrap_or((&name, ""));
    let main = ["The", "A", "An"]
        .iter()
        .find_map(|article| {
            let main = main.strip_suffix(article)?.strip_suffix(", ")?;
            Some(format!("{article} {main}"))
        })
        .unwrap_or_else(|| main.to_owned());
    if rest.is_empty() {
        main
    } else {
        format!("{main} - {rest}")
    }
}

/// Header titles are shouted in capitals; show them in title case.
fn pretty_title(header: &str) -> String {
    header
        .split([' ', '_'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |first| {
                first
                    .to_uppercase()
                    .chain(chars.flat_map(char::to_lowercase))
                    .collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Every `.gb` and `.gbc` file directly inside `dir`, most recently played
/// first, then by title.
pub fn scan(dir: &Path) -> Vec<Game> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut games: Vec<Game> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("gb") || ext.eq_ignore_ascii_case("gbc")
                })
        })
        .filter_map(|path| Game::read(&path))
        .collect();
    // Versions of one game would look the same without their tags.
    let mut seen = HashMap::new();
    for game in &games {
        *seen.entry(game.title.clone()).or_insert(0) += 1;
    }
    for game in &mut games {
        if seen[&game.title] > 1 {
            game.title = stem(&game.path).replace('_', " ");
        }
    }
    games.sort_by(|a, b| {
        b.last_played
            .cmp(&a.last_played)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    games
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_named_in_words_names_the_game() {
        for (stem, header, expected) in [
            (
                "Legend of Zelda, The - Oracle of Ages (USA, Australia)",
                "ZELDA NAYRU",
                "The Legend of Zelda - Oracle of Ages",
            ),
            ("Tetris (JUE) (V1.1) [!]", "TETRIS", "Tetris"),
            (
                "Super_Mario_Land_(World)",
                "SUPER MARIOLAND",
                "Super Mario Land",
            ),
            ("Dr. Mario (World)", "DR.MARIO", "Dr. Mario"),
            ("Shantae", "", "Shantae"),
        ] {
            assert_eq!(title(stem, header), expected);
        }
    }

    #[test]
    fn a_terse_file_name_leaves_it_to_the_header() {
        assert_eq!(title("ucity", "MICROCITY"), "Microcity");
        assert_eq!(title("PKMNGOLD", "POKEMON_GLD"), "Pokemon Gld");
        assert_eq!(title("tobudx", ""), "tobudx");
        assert_eq!(title("(untitled)", ""), "(untitled)");
    }

    #[test]
    fn a_header_title_leaves_out_the_product_code() {
        let mut rom = vec![0; 0x150];
        rom[0x134..0x143].copy_from_slice(b"POKEMON_GLDAAUE");
        rom[0x143] = 0x80;
        rom[0x14b] = 0x33;
        assert_eq!(emu::header_title(&rom), "POKEMON_GLD");
        // Without the color flag the letters are all title.
        rom[0x143] = 0;
        assert_eq!(emu::header_title(&rom), "POKEMON_GLDAAUE");
    }
}
