//! A NES cartridge made here, so that the trial needs nobody's game: a red screen and a steady tone.
#![expect(
    clippy::arithmetic_side_effects,
    reason = "fixed sizes, in a tool for developers"
)]

const PROGRAM_SIZE: usize = 16 * 1024;
const PICTURES_SIZE: usize = 8 * 1024;

/// The 6502 program, which starts at address C000.
#[rustfmt::skip]
const PROGRAM: [u8; 66] = [
    0x78, 0xd8,                   // no interrupts, no decimal mode
    0xa2, 0xff, 0x9a,             // the stack
    0x2c, 0x02, 0x20, 0x10, 0xfb, // wait for the picture chip, twice
    0x2c, 0x02, 0x20, 0x10, 0xfb,
    0xa9, 0x3f, 0x8d, 0x06, 0x20, // the background colour is at 3F00
    0xa9, 0x00, 0x8d, 0x06, 0x20,
    0xa9, 0x16, 0x8d, 0x07, 0x20, // red
    0xa9, 0x00, 0x8d, 0x06, 0x20, // point elsewhere, so that it shows
    0x8d, 0x06, 0x20,
    0xa9, 0x01, 0x8d, 0x15, 0x40, // the first sound channel on
    0xa9, 0xb4, 0x8d, 0x00, 0x40, // a square wave, quiet, without end
    0xa9, 0x08, 0x8d, 0x01, 0x40, // no sliding
    0xa9, 0xfd, 0x8d, 0x02, 0x40, // 440 waves a second
    0xa9, 0x00, 0x8d, 0x03, 0x40,
    0x4c, 0x3f, 0xc0,             // stay here
];

/// The cartridge as a file.
pub(crate) fn cartridge() -> Vec<u8> {
    let mut file = b"NES\x1a\x01\x01\0\0\0\0\0\0\0\0\0\0".to_vec();
    let start = file.len();
    file.extend(PROGRAM);
    file.resize(start + PROGRAM_SIZE - 6, 0);
    file.extend([0x00, 0xc0, 0x00, 0xc0, 0x00, 0xc0]); // everything starts at C000
    file.resize(file.len() + PICTURES_SIZE, 0);
    file
}
