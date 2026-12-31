//! Plays a film without sound: VP8 in an IVF file, the size of the screen.

use std::fmt;

use vp8_decoder::ivf::IvfReader;
use vp8_decoder::{Decoder, Picture};

use super::pixel::Pixel;
use super::{SCREEN_HEIGHT, SCREEN_WIDTH};

/// A film, and how far it was played.
pub struct Film<'a> {
    pictures: IvfReader<'a>,
    decoder: Decoder,
}

/// The bytes are not a film, or not one we can show.
#[derive(Debug)]
pub struct NotAFilm(String);

impl fmt::Display for NotAFilm {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "the film cannot be shown: {}", self.0)
    }
}

impl std::error::Error for NotAFilm {}

impl fmt::Debug for Film<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Film").finish_non_exhaustive()
    }
}

impl<'a> Film<'a> {
    /// Opens a film at its start.
    ///
    /// # Errors
    ///
    /// When it is something else.
    pub fn new(file: &'a [u8]) -> Result<Self, NotAFilm> {
        let mut decoder = Decoder::new();
        decoder.set_max_pixels((SCREEN_WIDTH * SCREEN_HEIGHT) as u64);
        Ok(Self {
            pictures: IvfReader::new(file).map_err(because)?,
            decoder,
        })
    }

    /// Puts the next picture on the whole screen. Says whether there was one: not at the end.
    ///
    /// # Errors
    ///
    /// When it is damaged or has another size.
    pub fn draw_next(&mut self, screen: &mut [Pixel]) -> Result<bool, NotAFilm> {
        for data in self.pictures.by_ref() {
            let data = data.map_err(because)?.data;
            // Some are never shown and only help to describe others.
            if let Some(picture) = self.decoder.decode(data).map_err(because)? {
                draw(&picture, screen)?;
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn because(error: impl fmt::Display) -> NotAFilm {
    NotAFilm(error.to_string())
}

fn draw(picture: &Picture<'_>, screen: &mut [Pixel]) -> Result<(), NotAFilm> {
    if (picture.width as usize, picture.height as usize) != (SCREEN_WIDTH, SCREEN_HEIGHT) {
        return Err(NotAFilm("it is not the size of the screen".to_owned()));
    }
    let light = picture.y.chunks(picture.y_stride);
    let blue = picture.u.chunks(picture.uv_stride);
    let red = picture.v.chunks(picture.uv_stride);
    // Two rows, and two pixels of each, share their colour.
    let colours = blue.zip(red).flat_map(|row| [row, row]);
    let rows = screen.as_chunks_mut::<SCREEN_WIDTH>().0.iter_mut();
    for ((row, light), (blue, red)) in rows.zip(light).zip(colours) {
        let pairs = row.as_chunks_mut::<2>().0.iter_mut();
        let light = light.as_chunks::<2>().0;
        for ((pair, light), (blue, red)) in pairs.zip(light).zip(blue.iter().zip(red)) {
            *pair = light.map(|light| pixel(light, *blue, *red));
        }
    }
    Ok(())
}

/// From light and colour as television has them (BT.601), where black is 16 and white 235.
#[inline]
fn pixel(light: u8, blue: u8, red: u8) -> Pixel {
    let light = (i32::from(light) - 16) * 298 + 128;
    let (blue, red) = (i32::from(blue) - 128, i32::from(red) - 128);
    let shown = |value: i32| (value >> 8).clamp(0, 255) as u8;
    [
        shown(light + 516 * blue),
        shown(light - 100 * blue - 208 * red),
        shown(light + 409 * red),
        0,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three pictures: the left half red, the right half blue.
    const HALVES: &[u8] = include_bytes!("film/halves.ivf");

    fn is_near(pixel: Pixel, wanted: Pixel) -> bool {
        let mut parts = pixel.iter().zip(wanted);
        parts.all(|(part, wanted)| part.abs_diff(wanted) <= 6)
    }

    #[test]
    fn all_pictures_come_in_their_colours() {
        let mut film = Film::new(HALVES).unwrap();
        for _ in 0..3 {
            let mut screen = vec![[9; 4]; SCREEN_WIDTH * SCREEN_HEIGHT];
            assert!(film.draw_next(&mut screen).unwrap());
            for row in screen.chunks(SCREEN_WIDTH) {
                assert!(is_near(row[100], [0, 0, 255, 0]), "{:?}", row[100]);
                assert!(is_near(row[600], [255, 0, 0, 0]), "{:?}", row[600]);
            }
        }
        assert!(!film.draw_next(&mut []).unwrap());
    }

    #[test]
    fn black_and_white_are_full() {
        assert_eq!(pixel(16, 128, 128), [0, 0, 0, 0]);
        assert_eq!(pixel(235, 128, 128), [255, 255, 255, 0]);
    }

    #[test]
    fn a_damaged_film_is_an_error() {
        assert!(Film::new(b"no film").is_err());
        let mut screen = vec![[0; 4]; SCREEN_WIDTH * SCREEN_HEIGHT];
        let mut film = Film::new(&HALVES[..HALVES.len() - 1]).unwrap();
        assert!((0..3).any(|_| film.draw_next(&mut screen).is_err()));
    }
}
