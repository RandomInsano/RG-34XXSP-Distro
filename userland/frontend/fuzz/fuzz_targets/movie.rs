//! Feeds arbitrary bytes to the reader of speedruns.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rg_front::movie::parse;

fuzz_target!(|file: &[u8]| {
    if let Some(movie) = parse(file) {
        let mut held = Vec::new();
        movie.hold(0, &mut held);
        movie.hold(file.len(), &mut held);
        assert!(held.is_empty());
    }
});
