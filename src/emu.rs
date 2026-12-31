//! The emulator core, behind the handful of calls the app makes of it.

use boytacean::{
    gb::{GameBoy, GameBoyMode},
    pad::PadKey,
    state::{SaveStateFormat, StateManager},
};

/// Game Boy screen width in pixels.
pub const WIDTH: usize = 160;
/// Game Boy screen height in pixels.
pub const HEIGHT: usize = 144;

/// Clock cycles in one frame at normal speed: 154 lines of 456.
const CYCLES_PER_FRAME: usize = 70_224;

/// The buttons on the console.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    Start,
    Select,
}

impl Button {
    const fn pad(self) -> PadKey {
        match self {
            Self::Up => PadKey::Up,
            Self::Down => PadKey::Down,
            Self::Left => PadKey::Left,
            Self::Right => PadKey::Right,
            Self::A => PadKey::A,
            Self::B => PadKey::B,
            Self::Start => PadKey::Start,
            Self::Select => PadKey::Select,
        }
    }
}

/// A running cartridge.
pub struct Emulator {
    gb: GameBoy,
    color: bool,
    battery: bool,
}

impl Emulator {
    /// Boot `rom`, restoring battery-backed RAM from `ram` when there is some.
    pub fn new(rom: &[u8], ram: Option<&[u8]>) -> Result<Self, String> {
        let color = is_color(rom);
        let mode = if color {
            GameBoyMode::Cgb
        } else {
            GameBoyMode::Dmg
        };
        let mut gb = GameBoy::new(Some(mode));
        // Boot through the core's own open-source boot ROMs: Color games rely
        // on the state the boot leaves behind and show nothing without it.
        gb.load(true).map_err(|error| error.to_string())?;
        let cartridge = gb.load_rom(rom, ram).map_err(|error| error.to_string())?;
        let battery = cartridge.has_battery();
        Ok(Self { gb, color, battery })
    }

    /// Whether this is a Game Boy Color game.
    pub const fn is_color(&self) -> bool {
        self.color
    }

    /// Run until the screen finishes a frame, or a frame's worth of cycles
    /// (plus a line of slack) pass, whichever is first.
    ///
    /// Stopping at the frame boundary keeps the picture whole: the core
    /// draws straight into the buffer `frame` reads. The cap is for a game
    /// with the screen switched off, which never finishes a frame; waiting
    /// for one would stall the app, or hang it if the game waits on a button.
    pub fn run_frame(&mut self) {
        // A frame and one line: always enough to reach the boundary while the
        // screen is on, and real time while it is off.
        let limit = (CYCLES_PER_FRAME + 456) * usize::from(self.gb.multiplier());
        let start = self.gb.ppu_frame();
        let mut cycles = 0;
        while self.gb.ppu_frame() == start && cycles < limit {
            cycles += usize::from(self.gb.clock());
        }
    }

    /// The last complete frame, as packed RGB.
    pub fn frame(&mut self) -> &[u8] {
        self.gb.frame_buffer().as_slice()
    }

    /// The samples made since the last call: 44.1 kHz, stereo, interleaved.
    pub fn take_audio(&mut self) -> Vec<i16> {
        self.gb.audio_buffer_eager(true)
    }

    pub fn set_button(&mut self, button: Button, pressed: bool) {
        if pressed {
            self.gb.key_press(button.pad());
        } else {
            self.gb.key_lift(button.pad());
        }
    }

    /// Colors for the four shades of an original Game Boy game. Color games
    /// bring their own palettes and ignore this.
    pub fn set_palette(&mut self, shades: [[u8; 3]; 4]) {
        if !self.color {
            self.gb.ppu().set_palette_colors(&shades);
        }
    }

    pub fn reset(&mut self) {
        let rom = self.gb.rom_i().rom_data().clone();
        let ram = self.battery_ram();
        if let Ok(fresh) = Self::new(&rom, ram.as_deref()) {
            *self = fresh;
        }
    }

    /// Battery-backed cartridge RAM, if the cartridge keeps any.
    pub fn battery_ram(&mut self) -> Option<Vec<u8>> {
        self.battery.then(|| self.gb.ram_data_eager())
    }

    pub fn save_state(&mut self) -> Result<Vec<u8>, String> {
        StateManager::save(&mut self.gb, Some(SaveStateFormat::Bess), None)
            .map_err(|e| e.to_string())
    }

    /// Restore a save state. A state that fails to load can leave the core
    /// half reset, so the game is put back exactly as it was before the
    /// attempt.
    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        let before = self.save_state()?;
        StateManager::load(data, &mut self.gb, None, None).map_err(|error| {
            let _ = StateManager::load(&before, &mut self.gb, None, None);
            error.to_string()
        })
    }
}

/// The cartridge header's color flag: 0x80 plays on both, 0xC0 needs color.
pub fn is_color(rom: &[u8]) -> bool {
    rom.get(0x143).is_some_and(|flag| flag & 0x80 != 0)
}

/// Whether the last four letters of a color game's title are Nintendo's code
/// for it, as `AAUE` in `POKEMON_GLDAAUE`: a kind, two letters for the game,
/// and a region.
fn is_product_code(code: &[u8]) -> bool {
    let [kind, a, b, region] = code else {
        return false;
    };
    b"ABHKV".contains(kind)
        && [a, b]
            .iter()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        && b"DEFIJKPSUXY".contains(region)
}

/// A stable fingerprint of a ROM's contents (64-bit FNV-1a), so saves follow
/// the game rather than its file name.
pub fn fingerprint(rom: &[u8]) -> u64 {
    rom.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The title in the cartridge header, trimmed of padding.
pub fn header_title(rom: &[u8]) -> String {
    let end = match rom.get(0x13f..0x143) {
        _ if !is_color(rom) => 0x144,
        Some(code) if is_product_code(code) && rom.get(0x14b) == Some(&0x33) => 0x13f,
        _ => 0x143,
    };
    rom.get(0x134..end)
        .unwrap_or_default()
        .iter()
        .take_while(|&&byte| byte != 0)
        .filter(|byte| byte.is_ascii_graphic() || **byte == b' ')
        .map(|&byte| char::from(byte))
        .collect::<String>()
        .trim()
        .to_owned()
}
