//! The ROMs in a directory, with what their headers and the store say about
//! them.

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{emu, store::GameStore};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub path: PathBuf,
    /// The header title, or the file name when the header has none.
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
        let file_title = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned());
        let header = emu::header_title(&rom);
        let title = if header.is_empty() {
            file_title.unwrap_or_default()
        } else {
            pretty_title(&header)
        };
        let store = GameStore::for_rom(path, &rom);
        Some(Self {
            last_played: store.meta().last_played,
            store,
            path: path.to_path_buf(),
            title,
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
    games.sort_by(|a, b| {
        b.last_played
            .cmp(&a.last_played)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    games
}
