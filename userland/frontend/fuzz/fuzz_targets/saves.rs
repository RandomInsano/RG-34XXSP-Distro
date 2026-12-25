//! Feeds arbitrary names to the reader of save states: what it writes, it reads back the same.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rg_front::saves::read_name;

fuzz_target!(|name: &str| {
    if let Some(save) = read_name(name) {
        assert_eq!(read_name(&save.file_name()), Some(save.clone()));
        assert!(!save.when(1_798_122_600).is_empty());
    }
});
