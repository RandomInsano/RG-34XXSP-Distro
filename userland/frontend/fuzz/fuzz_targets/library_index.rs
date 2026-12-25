//! Feeds arbitrary text to the reader of `.library`, and builds a library from what it accepts.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rg_front::library::build::build;
use rg_front::library::index::{parse, to_text};

fuzz_target!(|text: &str| {
    let found = parse(text);
    assert_eq!(parse(&to_text(&found)), found);
    let library = build(found);
    for game in library.games() {
        assert!(library.game(&game.id).is_some());
        assert!(!game.versions.is_empty());
        let (_, folder) = game.id.as_str().split_once('/').expect("an id has a slash");
        assert!(!folder.is_empty() && !folder.starts_with('.') && !folder.contains(['/', '\\']));
        for version in &game.versions {
            assert!(!version.discs.is_empty());
            assert!(!version.name.starts_with('.') && !version.name.contains(['/', '\\']));
        }
    }
});
