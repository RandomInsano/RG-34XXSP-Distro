//! The consoles and handhelds whose games can be played, and with what.

/// A program that plays the games of a console.
#[derive(Debug, PartialEq, Eq)]
pub struct Emulator {
    /// Its name, to show.
    pub name: &'static str,
    /// How settings and save states name it. Never change it. FAT32 has to take it as part of a file's name.
    pub id: &'static str,
    /// How it is started.
    pub program: Program,
}

/// How an emulator is started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    /// By this program, from the shared library in `cores/` with the emulator's id as its name.
    Libretro,
    /// By this program too, with our build of Mupen64Plus in `/opt/n64`.
    Nintendo64,
}

/// Whether a game is one file or may be several discs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    /// One file is one game.
    Cartridges,
    /// A disc is several files with almost the same name, and a game can have several discs.
    Discs,
}

/// A console or handheld.
#[derive(Debug)]
pub struct Console {
    /// Its folder for unpacked games and saves. Never change it.
    pub id: &'static str,
    /// The folders in `roms/` that hold its games. The first is made for the user.
    pub folders: &'static [&'static str],
    /// Its name, to show.
    pub name: &'static str,
    /// Endings of its games' files.
    pub endings: &'static [&'static str],
    /// Cartridges or discs.
    pub media: Media,
    /// Width of its picture divided by the height, for emulators that do not say.
    pub shape: f32,
    /// Where its box art is, on github.com/libretro-thumbnails.
    pub covers: &'static str,
    /// What plays its games. The first is the one to recommend.
    pub emulators: &'static [Emulator],
    /// The file from the console itself that some games need, in `bios/`.
    pub bios: Option<&'static str>,
}

impl PartialEq for Console {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Console {}

impl Console {
    /// Its place in [`CONSOLES`].
    #[must_use]
    pub fn place(&self) -> usize {
        let place = CONSOLES.iter().position(|console| console.id == self.id);
        place.unwrap_or(CONSOLES.len())
    }

    /// Its [`Self::shape`] as a whole number, which can be compared.
    #[must_use]
    pub fn shape_in_thousandths(&self) -> u32 {
        // Whole pixels of a picture 1000 high.
        (0..5000)
            .find(|width| f64::from(*width) >= f64::from(self.shape) * 1000.0)
            .unwrap_or(1333)
    }

    /// Whether a file with this name is one of its games.
    #[must_use]
    pub fn has_game_ending(&self, file_name: &str) -> bool {
        has_ending(file_name, self.endings)
    }
}

/// Whether a file's name has one of these endings, in capitals or not.
#[must_use]
pub fn has_ending(file_name: &str, endings: &[&str]) -> bool {
    file_name.rsplit_once('.').is_some_and(|(_, found)| {
        let mut endings = endings.iter();
        endings.any(|ending| ending.eq_ignore_ascii_case(found))
    })
}

/// The console with this id.
#[must_use]
pub fn console(id: &str) -> Option<&'static Console> {
    CONSOLES.iter().find(|console| console.id == id)
}

const fn libretro(name: &'static str, id: &'static str) -> Emulator {
    Emulator {
        name,
        id,
        program: Program::Libretro,
    }
}

const TELEVISION: f32 = 4.0 / 3.0;
const GAME_BOY: f32 = 10.0 / 9.0;
const GENESIS_PLUS_GX: Emulator = libretro("Genesis Plus GX", "genesis_plus_gx");
const PICODRIVE: Emulator = libretro("PicoDrive", "picodrive");
const GAMBATTE: Emulator = libretro("Gambatte", "gambatte");
const MGBA: Emulator = libretro("mGBA", "mgba");

/// Every console, in the order the home screen shows them.
pub const CONSOLES: [Console; 18] = [
    Console {
        id: "nes",
        folders: &["nes", "fc", "famicom"],
        name: "NES",
        endings: &["nes", "unf", "unif", "fds"],
        media: Media::Cartridges,
        shape: TELEVISION,
        covers: "Nintendo_-_Nintendo_Entertainment_System",
        emulators: &[libretro("FCEUmm", "fceumm")],
        bios: None,
    },
    Console {
        id: "snes",
        folders: &["snes", "sfc"],
        name: "Super Nintendo",
        endings: &["sfc", "smc", "fig", "swc"],
        media: Media::Cartridges,
        shape: TELEVISION,
        covers: "Nintendo_-_Super_Nintendo_Entertainment_System",
        emulators: &[
            libretro("Snes9x 2010", "snes9x2010"),
            libretro("Snes9x", "snes9x"),
        ],
        bios: None,
    },
    Console {
        id: "gen",
        folders: &["gen", "genesis", "megadrive", "md"],
        name: "Sega Genesis",
        endings: &["md", "gen", "smd", "bin", "68k"],
        media: Media::Cartridges,
        shape: TELEVISION,
        covers: "Sega_-_Mega_Drive_-_Genesis",
        emulators: &[GENESIS_PLUS_GX, PICODRIVE],
        bios: None,
    },
    Console {
        id: "gb",
        folders: &["gb"],
        name: "Game Boy",
        endings: &["gb"],
        media: Media::Cartridges,
        shape: GAME_BOY,
        covers: "Nintendo_-_Game_Boy",
        emulators: &[GAMBATTE, MGBA],
        bios: None,
    },
    Console {
        id: "gba",
        folders: &["gba"],
        name: "Game Boy Advance",
        endings: &["gba", "agb"],
        media: Media::Cartridges,
        shape: 3.0 / 2.0,
        covers: "Nintendo_-_Game_Boy_Advance",
        emulators: &[libretro("gpSP", "gpsp"), MGBA],
        bios: None,
    },
    Console {
        id: "n64",
        folders: &["n64"],
        name: "Nintendo 64",
        endings: &["z64", "n64", "v64"],
        media: Media::Cartridges,
        shape: TELEVISION,
        covers: "Nintendo_-_Nintendo_64",
        emulators: &[
            Emulator {
                name: "Mupen64Plus GLideN64",
                id: "n64_gliden64",
                program: Program::Nintendo64,
            },
            Emulator {
                name: "Mupen64Plus Rice",
                id: "n64_rice",
                program: Program::Nintendo64,
            },
        ],
        bios: None,
    },
    Console {
        id: "gg",
        folders: &["gg", "gamegear"],
        name: "Game Gear",
        endings: &["gg"],
        media: Media::Cartridges,
        shape: GAME_BOY,
        covers: "Sega_-_Game_Gear",
        emulators: &[GENESIS_PLUS_GX],
        bios: None,
    },
    Console {
        id: "psx",
        folders: &["psx", "ps1", "playstation"],
        name: "PlayStation",
        endings: &["cue", "chd", "pbp", "ccd", "iso"],
        media: Media::Discs,
        shape: TELEVISION,
        covers: "Sony_-_PlayStation",
        emulators: &[libretro("PCSX ReARMed", "pcsx_rearmed")],
        bios: Some("scph5501.bin"),
    },
    Console {
        id: "gbc",
        folders: &["gbc"],
        name: "Game Boy Color",
        endings: &["gbc", "gb"],
        media: Media::Cartridges,
        shape: GAME_BOY,
        covers: "Nintendo_-_Game_Boy_Color",
        emulators: &[GAMBATTE, MGBA],
        bios: None,
    },
    Console {
        id: "sms",
        folders: &["sms", "mastersystem"],
        name: "Master System",
        endings: &["sms"],
        media: Media::Cartridges,
        shape: TELEVISION,
        covers: "Sega_-_Master_System_-_Mark_III",
        emulators: &[GENESIS_PLUS_GX, PICODRIVE],
        bios: None,
    },
    Console {
        id: "scd",
        folders: &["scd", "segacd", "megacd"],
        name: "Sega CD",
        endings: &["cue", "chd", "iso"],
        media: Media::Discs,
        shape: TELEVISION,
        covers: "Sega_-_Mega-CD_-_Sega_CD",
        emulators: &[GENESIS_PLUS_GX, PICODRIVE],
        bios: Some("bios_CD_U.bin"),
    },
    Console {
        id: "32x",
        folders: &["32x", "sega32x"],
        name: "Sega 32X",
        endings: &["32x", "bin"],
        media: Media::Cartridges,
        shape: TELEVISION,
        covers: "Sega_-_32X",
        emulators: &[PICODRIVE],
        bios: None,
    },
    Console {
        id: "tg16",
        folders: &["tg16", "pce", "pcengine"],
        name: "TurboGrafx-16",
        endings: &["pce", "sgx"],
        media: Media::Cartridges,
        shape: TELEVISION,
        covers: "NEC_-_PC_Engine_-_TurboGrafx_16",
        emulators: &[libretro("Beetle PCE Fast", "mednafen_pce_fast")],
        bios: None,
    },
    Console {
        id: "a26",
        folders: &["a26", "atari2600"],
        name: "Atari 2600",
        endings: &["a26", "bin"],
        media: Media::Cartridges,
        shape: TELEVISION,
        covers: "Atari_-_2600",
        emulators: &[libretro("Stella 2014", "stella2014")],
        bios: None,
    },
    Console {
        id: "lynx",
        folders: &["lynx"],
        name: "Atari Lynx",
        endings: &["lnx", "lyx", "o"],
        media: Media::Cartridges,
        shape: 1.57,
        covers: "Atari_-_Lynx",
        emulators: &[libretro("Handy", "handy")],
        bios: Some("lynxboot.img"),
    },
    Console {
        id: "ngpc",
        folders: &["ngpc", "ngp"],
        name: "Neo Geo Pocket Color",
        endings: &["ngc", "ngp"],
        media: Media::Cartridges,
        shape: 1.05,
        covers: "SNK_-_Neo_Geo_Pocket_Color",
        emulators: &[libretro("Beetle NeoPop", "mednafen_ngp")],
        bios: None,
    },
    Console {
        id: "ws",
        folders: &["ws", "wonderswan"],
        name: "WonderSwan",
        endings: &["ws", "wsc"],
        media: Media::Cartridges,
        shape: 1.56,
        covers: "Bandai_-_WonderSwan",
        emulators: &[libretro("Beetle Cygne", "mednafen_wswan")],
        bios: None,
    },
    Console {
        id: "vb",
        folders: &["vb", "virtualboy"],
        name: "Virtual Boy",
        endings: &["vb", "vboy"],
        media: Media::Cartridges,
        shape: 1.71,
        covers: "Nintendo_-_Virtual_Boy",
        emulators: &[libretro("Beetle VB", "mednafen_vb")],
        bios: None,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_folders_belong_to_one_console() {
        let folders: Vec<_> = CONSOLES
            .iter()
            .flat_map(|console| console.folders)
            .collect();
        for folder in &folders {
            assert_eq!(folders.iter().filter(|other| other == &folder).count(), 1);
        }
        for console in &CONSOLES {
            assert_eq!(super::console(console.id), Some(console));
        }
    }

    #[test]
    fn ids_of_emulators_can_be_part_of_a_file_name_on_fat32() {
        for emulator in CONSOLES.iter().flat_map(|console| console.emulators) {
            let is_plain = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
            assert!(emulator.id.chars().all(is_plain), "{}", emulator.id);
        }
    }

    #[test]
    fn endings_may_be_in_capitals() {
        let console = console("psx").unwrap();
        assert!(console.has_game_ending("Game (USA).CUE"));
        assert!(!console.has_game_ending("Game (USA).bin"));
        assert!(!console.has_game_ending("cue"));
    }
}
