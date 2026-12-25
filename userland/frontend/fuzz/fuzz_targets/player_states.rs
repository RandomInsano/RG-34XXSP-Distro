//! Feeds arbitrary files to the reader of save states: it never gives another size than the file says.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rg_front::player::states::parse_state;

fuzz_target!(|file: &[u8]| {
    if let Some(state) = parse_state(file) {
        let size = file.first_chunk().map(|size| u32::from_le_bytes(*size));
        assert_eq!(u32::try_from(state.len()).ok(), size);
    }
});
