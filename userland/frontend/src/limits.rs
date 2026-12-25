//! Every limit on what the menus accept, in one place.

use std::time::Duration;

/// The longest time a test script may wait or hold a button in one command.
pub const SCRIPT_MAX_DURATION: Duration = Duration::from_secs(60);

/// The longest name of a screenshot, in bytes.
pub const SCREENSHOT_NAME_MAX_LENGTH: usize = 64;

/// The most pixels an emulator's picture may have. The largest any of ours makes is far below this.
pub const EMULATOR_PICTURE_MAX_PIXELS: usize = 1024 * 1024;

/// The most sound kept from one step of an emulator, in samples per side: about a second.
pub const EMULATOR_SOUND_MAX_SAMPLES: usize = 48_000;
