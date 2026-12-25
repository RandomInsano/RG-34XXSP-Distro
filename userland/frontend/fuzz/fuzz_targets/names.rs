//! Feeds arbitrary names to the reader of game names. Whatever a file is called, it gets a title and a label.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rg_front::limits::DISC_MAX_NUMBER;
use rg_front::names::{read, read_notes};

fuzz_target!(|name: &str| {
    let found = read(name);
    assert!(!found.traits.label.is_empty());
    assert!(found.title.shown.len() <= name.len().saturating_add(1));
    assert!(
        found
            .disc
            .is_none_or(|disc| (1..=DISC_MAX_NUMBER).contains(&disc))
    );
    for note in read_notes(name) {
        assert!(name.contains(&note.tag) && !note.text.is_empty());
    }
});
