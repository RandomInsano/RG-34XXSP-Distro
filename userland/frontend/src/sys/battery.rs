//! The battery's level.

use std::fs;

/// The battery's level in percent, if there is one.
#[must_use]
pub fn level() -> Option<u8> {
    let supplies = fs::read_dir("/sys/class/power_supply").ok()?.flatten();
    let mut folders = supplies.map(|supply| supply.path());
    let battery = folders.find(|folder| {
        let kind = fs::read_to_string(folder.join("type"));
        kind.is_ok_and(|kind| kind.trim() == "Battery")
    })?;
    let level = fs::read_to_string(battery.join("capacity")).ok()?;
    level.trim().parse().ok()
}
