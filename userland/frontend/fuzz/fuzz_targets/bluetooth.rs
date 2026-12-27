//! What `rg-bt` says about the Bluetooth devices nearby, whose names anyone can choose.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rg_front::bluetooth::{Address, read_status};
use rg_front::levels::HIGHEST;
use rg_front::limits::{DEVICE_NAME_MAX_LENGTH, DEVICES_MAX};

fuzz_target!(|text: &str| {
    let status = read_status(text);
    assert!(status.devices.len() <= DEVICES_MAX);
    assert!(status.volume.is_none_or(|volume| volume <= HIGHEST));
    for device in &status.devices {
        let address = device.address.to_string();
        assert_eq!(Address::parse(&address), Some(device.address));
        assert!(!device.name.is_empty() && !device.name.contains(char::is_control));
        assert!(device.name.chars().count() <= DEVICE_NAME_MAX_LENGTH);
        assert!(device.battery.is_none_or(|level| level <= 100));
    }
    assert_eq!(status.lost_in(&status), None);
});
