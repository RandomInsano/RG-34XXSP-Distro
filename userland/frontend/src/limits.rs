//! Every limit on what the menus accept, in one place.

use std::time::Duration;

/// The longest time a test script may wait or hold a button in one command.
pub const SCRIPT_MAX_DURATION: Duration = Duration::from_secs(60);

/// The longest line of a test script, in bytes.
pub const SCRIPT_LINE_MAX_LENGTH: usize = 200;

/// The longest name of a screenshot, in bytes.
pub const SCREENSHOT_NAME_MAX_LENGTH: usize = 64;

/// The most pixels an emulator's picture may have. The largest any of ours makes is far below this.
pub const EMULATOR_PICTURE_MAX_PIXELS: usize = 1024 * 1024;

/// The most sound kept from one step of an emulator, in samples per side: about a second.
pub const EMULATOR_SOUND_MAX_SAMPLES: usize = 48_000;

/// The largest save state of an emulator, in bytes. The largest any of ours makes is far below this.
pub const EMULATOR_STATE_MAX_SIZE: usize = 64 * 1024 * 1024;

/// The largest game that is looked up in the lists of known copies, in bytes: twice the largest cartridge.
pub const COPY_MAX_SIZE: u64 = 128 * 1024 * 1024;

/// The most memory of a cartridge or memory card that is kept, in bytes.
pub const EMULATOR_MEMORY_MAX_SIZE: usize = 16 * 1024 * 1024;

/// The longest tag in a game's name that is still read as one, in bytes with its brackets.
pub const NAME_TAG_MAX_LENGTH: usize = 47;

/// The longest name of a Wi-Fi network, in bytes: the most there can be.
pub const NETWORK_NAME_MAX_LENGTH: usize = 32;

/// The most Wi-Fi networks that are listed.
pub const NETWORKS_MAX: usize = 64;

/// The longest name of a Bluetooth device that is kept, in bytes: the most there can be.
pub const DEVICE_NAME_MAX_LENGTH: usize = 248;

/// The most Bluetooth devices that are listed, and the most controllers whose players are remembered.
pub const DEVICES_MAX: usize = 64;

/// The longest text about the handheld, in letters.
pub const FACT_MAX_LENGTH: usize = 64;

/// The largest speedrun file, in bytes. An hour of one player takes half a megabyte.
pub const MOVIE_MAX_SIZE: u64 = 16 * 1024 * 1024;

/// The highest number a disc can have.
pub const DISC_MAX_NUMBER: u8 = 30;

/// The most files an archive may have.
pub const ARCHIVE_MAX_FILES: usize = 100_000;

/// The most memory unpacking may take, in bytes. The handhelds have 1 GB or more.
pub const ARCHIVE_MAX_MEMORY: usize = 512 * 1024 * 1024;

/// How many folders deep below a console's folder games are looked for.
pub const GAME_FOLDER_MAX_DEPTH: usize = 3;

/// The largest picture that is downloaded, in bytes.
pub const COVER_FILE_MAX_SIZE: u64 = 8 * 1024 * 1024;

/// The largest list of pictures that is downloaded, in bytes.
pub const COVER_LIST_MAX_SIZE: u64 = 16 * 1024 * 1024;

/// The longest name of a picture to download, in bytes.
pub const COVER_NAME_MAX_LENGTH: usize = 250;

/// The most memory for the program that decodes a downloaded picture, in bytes.
pub const COVER_MAX_MEMORY: u64 = 512 * 1024 * 1024;

/// The largest film that is played at the start, in bytes.
pub const SPLASH_MAX_SIZE: u64 = 4 * 1024 * 1024;

/// The widest or highest picture that is read from a file, in pixels.
pub const PICTURE_MAX_SIDE: u32 = 4096;

/// The most memory reading a picture may take, in bytes.
pub const PICTURE_MAX_MEMORY: u64 = 128 * 1024 * 1024;
