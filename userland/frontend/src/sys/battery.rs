//! The battery's level, and whether the handheld needs it.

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

/// Whether the handheld gets its power through a cable.
#[must_use]
pub fn is_on_cable() -> bool {
    let supplies = fs::read_dir("/sys/class/power_supply");
    let mut folders = supplies.into_iter().flatten().flatten();
    folders.any(|supply| {
        let read = |name| fs::read_to_string(supply.path().join(name)).unwrap_or_default();
        read("type").trim() != "Battery" && read("online").trim() == "1"
    })
}
