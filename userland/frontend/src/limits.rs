//! Every limit on what the menus accept, in one place.

use std::time::Duration;

/// The longest time a test script may wait or hold a button in one command.
pub const SCRIPT_MAX_DURATION: Duration = Duration::from_secs(60);

/// The longest name of a screenshot, in bytes.
pub const SCREENSHOT_NAME_MAX_LENGTH: usize = 64;
