//! Feeds arbitrary text to the reader of `frontend.txt`: what it writes, it reads back the same.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rg_front::settings::Settings;
use rg_front::settings::preferences::Preferences;

fuzz_target!(|text: &str| {
    let settings = Settings::parse(text);
    let written = settings.to_text();
    assert_eq!(Settings::parse(&written), settings);
    let preferences = Preferences::from_settings(&settings);
    let mut stored = settings;
    preferences.store(&mut stored);
    assert_eq!(Preferences::from_settings(&stored), preferences);
});
