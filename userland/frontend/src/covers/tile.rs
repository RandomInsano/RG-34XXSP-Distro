//! Turns a picture from the internet into a tile, in a program of its own that may do nothing else: should the
//! picture get the better of the decoder, there is nothing to gain.

use std::io::{self, Read, Write, stdin, stdout};

use crate::draw::picture::{COVER, Picture};
use crate::limits::COVER_FILE_MAX_SIZE;

/// Bytes of a tile's pixels.
pub const TILE_SIZE: usize = COVER * COVER * 4;

/// The program: a picture on standard input, the pixels of a tile on standard output.
///
/// # Errors
///
/// When it is not a picture, or too large.
pub fn fit() -> io::Result<()> {
    #[cfg(target_os = "linux")]
    crate::sys::background::limit_memory();
    let mut file = Vec::new();
    let limit = COVER_FILE_MAX_SIZE.saturating_add(1);
    stdin().lock().take(limit).read_to_end(&mut file)?;
    let picture = Picture::decode(&file).map_err(io::Error::other)?;
    stdout().write_all(picture.as_cover().pixels().as_flattened())
}
