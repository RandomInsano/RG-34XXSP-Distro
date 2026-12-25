//! Feeds arbitrary text to the test script parser and checks what it promises for each line it accepts.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rg_front::limits::{SCREENSHOT_NAME_MAX_LENGTH, SCRIPT_MAX_DURATION};
use rg_front::script::Command;

fuzz_target!(|line: &str| {
    match line.parse() {
        Ok(Command::Hold(_, duration) | Command::Wait(duration)) => {
            assert!(duration <= SCRIPT_MAX_DURATION);
        }
        Ok(Command::TakeScreenshot(name)) => {
            assert!(!name.as_str().is_empty());
            assert!(name.as_str().len() <= SCREENSHOT_NAME_MAX_LENGTH);
            assert!(!name.as_str().contains(['/', '\\', '.']));
        }
        Ok(Command::Press(_) | Command::Settle) | Err(_) => {}
    }
});
