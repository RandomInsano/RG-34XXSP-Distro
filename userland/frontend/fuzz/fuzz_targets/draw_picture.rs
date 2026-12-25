//! Feeds damaged pictures to the decoder, and fits the ones it accepts to a tile.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rg_front::draw::picture::Picture;

fuzz_target!(|file: &[u8]| {
    let Ok(picture) = Picture::decode(file) else {
        return;
    };
    assert_eq!(picture.pixels().len(), picture.width() * picture.height());
    if picture.pixels().len() < 1 << 16 {
        let fitted = picture.fitted(128, 128);
        assert!(fitted.width() <= 128 && fitted.height() <= 128);
    }
});
