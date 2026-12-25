//! Feeds arbitrary answers to the reader of picture names: no name it gives leads out of its folder.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rg_front::covers::names::{escaped, other_name, parse_names};
use rg_front::library::build::build;

fuzz_target!(|answer: &str| {
    let names = parse_names(answer);
    for game in build(Vec::new()).games() {
        assert!(names.best(game, "USA").is_some());
    }
    if let Some(name) = other_name(answer.as_bytes()) {
        assert!(!escaped(name).contains(['/', '&', '?', '#', ' ']));
    }
});
