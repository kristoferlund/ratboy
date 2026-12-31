//! Where things live on disk: settings, battery saves, save states, and the
//! screenshots the library and the slots show.
//!
//! Everything is best-effort. A file that cannot be read is treated as absent
//! and a write that fails is reported once by the caller, never fatally:
//! losing a screenshot must not stop a game.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::emu::{HEIGHT, WIDTH};

/// Save-state slots per game.
pub const SLOTS: usize = 3;

fn base(variable: &str, fallback: &str) -> PathBuf {
    env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(fallback)))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ratboy")
}

pub fn data_dir() -> PathBuf {
    base("XDG_DATA_HOME", ".local/share")
}

fn config_dir() -> PathBuf {
    base("XDG_CONFIG_HOME", ".config")
}

/// Where ROMs are looked for when no path is given.
pub fn default_roms_dir() -> PathBuf {
    data_dir().join("roms")
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Scaling {
    /// As large as fits, keeping the aspect.
    #[default]
    Fit,
    /// Whole multiples only, so every pixel is the same size.
    Sharp,
}

/// How finely the game picture is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Detail {
    /// Half blocks: 1 × 2 pixels a cell, each pixel its own color. Works in
    /// any true-color terminal.
    Standard,
    /// Octants: 2 × 4 pixels a cell, two colors a cell. Four times the
    /// pixels, so far sharper in a normal-sized window, but the glyphs are
    /// new (Unicode 16) and only some terminals draw them.
    High,
}

impl Detail {
    /// High where the terminal is known to draw octants itself.
    fn for_terminal() -> Self {
        // Herdr says it is Ghostty, but what shows its terminals need not be,
        // and may have no glyphs for octants.
        if env::var_os("HC_TERMINAL_ID").is_some() || env::var_os("HERDR_ENV").is_some() {
            return Self::Standard;
        }
        let program = env::var("TERM_PROGRAM").unwrap_or_default().to_lowercase();
        if program == "ghostty" {
            Self::High
        } else {
            Self::Standard
        }
    }

    /// The canvas marker that draws this detail.
    pub const fn marker(self) -> ratcn::CanvasMarker {
        match self {
            Self::Standard => ratcn::CanvasMarker::HalfBlock,
            Self::High => ratcn::CanvasMarker::Octant,
        }
    }

    /// Pixels in one cell, across and down.
    pub const fn cell(self) -> (u16, u16) {
        self.marker().cell_size()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Unset until chosen, so the default can follow the terminal.
    pub detail: Option<Detail>,
    pub palette: usize,
    pub scaling: Scaling,
    pub show_fps: bool,
    /// Speed while fast-forward is held.
    pub turbo: u8,
    pub sound: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            detail: None,
            palette: 0,
            scaling: Scaling::Fit,
            show_fps: false,
            turbo: 3,
            sound: true,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let mut settings: Self = fs::read_to_string(config_dir().join("settings.toml"))
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default();
        // A hand-edited file must not freeze the game at speed 0.
        settings.turbo = settings.turbo.clamp(2, 8);
        settings
    }

    pub fn detail(&self) -> Detail {
        self.detail.unwrap_or_else(Detail::for_terminal)
    }

    pub fn save(&self) -> io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(io::Error::other)?;
        write(&config_dir().join("settings.toml"), text.as_bytes())
    }
}

/// One game's corner of the data directory, keyed by its file name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameStore {
    dir: PathBuf,
}

/// What the library remembers about a game.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Meta {
    pub last_played: Option<u64>,
}

/// A save state's slot as the slot picker shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotInfo {
    pub saved_at: u64,
    pub thumbnail: Option<Vec<u8>>,
}

impl GameStore {
    /// The store for the game in `rom`, whose contents are `data`. Keyed by
    /// a fingerprint of the contents, with the file name in front for people
    /// browsing the folder: two different games with one file name never
    /// share saves, and a renamed file keeps its own.
    pub fn for_rom(rom: &Path, data: &[u8]) -> Self {
        let name = rom
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "unknown".into());
        let safe: String = name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || "-_.".contains(c) {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        Self {
            dir: data_dir()
                .join("games")
                .join(format!("{safe}-{:016x}", crate::emu::fingerprint(data))),
        }
    }

    pub fn battery(&self) -> Option<Vec<u8>> {
        fs::read(self.dir.join("battery.sav")).ok()
    }

    pub fn save_battery(&self, ram: &[u8]) -> io::Result<()> {
        write(&self.dir.join("battery.sav"), ram)
    }

    pub fn meta(&self) -> Meta {
        fs::read_to_string(self.dir.join("meta.toml"))
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save_meta(&self, meta: &Meta) -> io::Result<()> {
        let text = toml::to_string_pretty(meta).map_err(io::Error::other)?;
        write(&self.dir.join("meta.toml"), text.as_bytes())
    }

    /// The last frame shown before the game was left, for the library.
    pub fn screenshot(&self) -> Option<Vec<u8>> {
        read_frame(&self.dir.join("screen.rgb"))
    }

    pub fn save_screenshot(&self, frame: &[u8]) -> io::Result<()> {
        write(&self.dir.join("screen.rgb"), frame)
    }

    pub fn slot(&self, slot: usize) -> Option<SlotInfo> {
        let state = self.dir.join(format!("slot{slot}.state"));
        let saved_at = fs::metadata(&state)
            .and_then(|meta| meta.modified())
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_secs();
        Some(SlotInfo {
            saved_at,
            thumbnail: read_frame(&self.dir.join(format!("slot{slot}.rgb"))),
        })
    }

    pub fn slot_state(&self, slot: usize) -> Option<Vec<u8>> {
        fs::read(self.dir.join(format!("slot{slot}.state"))).ok()
    }

    pub fn save_slot(&self, slot: usize, state: &[u8], frame: &[u8]) -> io::Result<()> {
        write(&self.dir.join(format!("slot{slot}.state")), state)?;
        write(&self.dir.join(format!("slot{slot}.rgb")), frame)
    }
}

fn read_frame(path: &Path) -> Option<Vec<u8>> {
    fs::read(path)
        .ok()
        .filter(|frame| frame.len() == WIDTH * HEIGHT * 3)
}

/// Write through a temporary file, so a crash mid-write never leaves half a
/// save behind.
fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = path.with_extension("partial");
    let mut file = fs::File::create(&partial)?;
    io::Write::write_all(&mut file, data)?;
    file.sync_all()?;
    fs::rename(partial, path)
}
