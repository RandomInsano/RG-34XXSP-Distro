//! Pictures from files: box art and the pictures of save states.

use std::fmt;
use std::io::{self, Cursor, Write};

use image::codecs::jpeg::JpegEncoder;
use image::imageops::{FilterType, resize};
use image::{ExtendedColorType, ImageEncoder, ImageReader, Limits, RgbaImage};

use super::pixel::Pixel;
use crate::limits::{PICTURE_MAX_MEMORY, PICTURE_MAX_SIDE};

/// The width and height of box art.
pub const COVER: usize = 128;
const JPEG_QUALITY: u8 = 90;

/// A picture of any size, at least one pixel.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    width: usize,
    pixels: Vec<Pixel>,
}

/// The bytes are not a picture, or not one we accept.
#[derive(Debug)]
pub struct NotAPicture(String);

impl fmt::Display for NotAPicture {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "the picture cannot be used: {}", self.0)
    }
}

impl std::error::Error for NotAPicture {}

impl fmt::Debug for Picture {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Picture({}x{})", self.width, self.height())
    }
}

impl Picture {
    /// The picture with these pixels, row by row, if they fill at least one row and leave none unfinished.
    #[must_use]
    pub fn new(width: usize, pixels: Vec<Pixel>) -> Option<Self> {
        let is_whole = width > 0 && !pixels.is_empty() && pixels.len().is_multiple_of(width);
        is_whole.then_some(Self { width, pixels })
    }

    /// Its width in pixels.
    #[must_use]
    pub const fn width(&self) -> usize {
        self.width
    }

    /// Its height in pixels.
    #[must_use]
    pub const fn height(&self) -> usize {
        self.pixels.len() / self.width
    }

    /// Its rows, from the top.
    pub fn rows(&self) -> impl Iterator<Item = &[Pixel]> {
        self.pixels.chunks(self.width)
    }

    /// Its pixels, row by row.
    #[must_use]
    pub fn pixels(&self) -> &[Pixel] {
        &self.pixels
    }

    /// Reads a PNG or JPEG file.
    ///
    /// # Errors
    ///
    /// When it is damaged, something else, or too large.
    pub fn decode(file: &[u8]) -> Result<Self, NotAPicture> {
        let mut reader = ImageReader::new(Cursor::new(file));
        let mut limits = Limits::default();
        limits.max_image_width = Some(PICTURE_MAX_SIDE);
        limits.max_image_height = Some(PICTURE_MAX_SIDE);
        limits.max_alloc = Some(PICTURE_MAX_MEMORY);
        reader.limits(limits);
        let reader = reader.with_guessed_format().map_err(because)?;
        let picture = reader.decode().map_err(because)?.into_rgba8();
        let width = picture.width() as usize;
        let mut pixels = picture.into_raw().as_chunks().0.to_vec();
        pixels.iter_mut().for_each(swap_red_and_blue);
        Self::new(width, pixels).ok_or_else(|| NotAPicture("it is empty".to_owned()))
    }

    /// The same picture at another size.
    #[must_use]
    pub fn resized(&self, width: usize, height: usize) -> Self {
        let pixels = self.pixels.as_flattened().to_vec();
        let (width, height) = (width.max(1), height.max(1));
        let resized = RgbaImage::from_raw(self.width as u32, self.height() as u32, pixels)
            .map(|picture| resize(&picture, width as u32, height as u32, FilterType::Triangle));
        resized.map_or_else(
            || self.clone(),
            |picture| Self {
                width,
                pixels: picture.into_raw().as_chunks().0.to_vec(),
            },
        )
    }

    /// The same picture, as large as it can be within this width and height without changing its shape.
    #[must_use]
    pub fn fitted(&self, width: usize, height: usize) -> Self {
        let (own_width, own_height) = (self.width, self.height());
        if own_width * height > own_height * width {
            self.resized(width, own_height * width / own_width)
        } else {
            self.resized(own_width * height / own_height, height)
        }
    }

    /// The whole picture as a tile of box art. Its own edges, stretched outward and darkened, fill what is left.
    #[must_use]
    pub fn as_cover(&self) -> Self {
        let whole = self.fitted(COVER, COVER);
        let (width, height) = (whole.width, whole.height());
        let (left, top) = ((COVER - width) / 2, (COVER - height) / 2);
        let mut pixels = Vec::with_capacity(COVER * COVER);
        for y in 0..COVER {
            for x in 0..COVER {
                let inside = (left..left + width).contains(&x) && (top..top + height).contains(&y);
                let column = x.saturating_sub(left).min(width - 1);
                let row = y.saturating_sub(top).min(height - 1);
                let pixel = whole.pixels.get(row * width + column);
                let pixel = pixel.copied().unwrap_or_default();
                pixels.push(if inside { pixel } else { darkened(pixel) });
            }
        }
        Self {
            width: COVER,
            pixels,
        }
    }

    /// Writes it as a JPEG file.
    ///
    /// # Errors
    ///
    /// When `output` cannot take it.
    pub fn write_jpeg(&self, output: &mut dyn Write) -> io::Result<()> {
        let encoder = JpegEncoder::new_with_quality(output, JPEG_QUALITY);
        self.encode(encoder)
    }

    /// Writes it as a PNG file.
    ///
    /// # Errors
    ///
    /// When `output` cannot take it.
    pub fn write_png(&self, output: &mut dyn Write) -> io::Result<()> {
        self.encode(image::codecs::png::PngEncoder::new(output))
    }

    fn encode(&self, encoder: impl ImageEncoder) -> io::Result<()> {
        let bytes: Vec<u8> = self
            .pixels
            .iter()
            .flat_map(|[blue, green, red, _]| [*red, *green, *blue])
            .collect();
        let (width, height) = (self.width as u32, self.height() as u32);
        encoder
            .write_image(&bytes, width, height, ExtendedColorType::Rgb8)
            .map_err(io::Error::other)
    }
}

/// A little more than half as light, and never quite black.
const fn darkened([blue, green, red, _]: Pixel) -> Pixel {
    const fn side(light: u8, least: u8) -> u8 {
        (light as u32 * 14 / 25) as u8 + least
    }
    [side(blue, 6), side(green, 5), side(red, 4), 0]
}

fn because(error: impl fmt::Display) -> NotAPicture {
    NotAPicture(error.to_string())
}

/// Files have red first. The fourth byte, which says how solid the pixel is, is not used.
const fn swap_red_and_blue(pixel: &mut Pixel) {
    let [red, green, blue, _] = *pixel;
    *pixel = [blue, green, red, 0];
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::colour::colour;

    fn halves() -> Picture {
        let row = [[colour(0xff_00_00); 20], [colour(0x00_00_ff); 20]].concat();
        Picture::new(40, row.repeat(20)).unwrap()
    }

    #[test]
    fn a_png_comes_back_the_same() {
        let mut file = Vec::new();
        halves().write_png(&mut file).unwrap();
        assert_eq!(Picture::decode(&file).unwrap(), halves());
    }

    #[test]
    fn a_jpeg_comes_back_almost_the_same() {
        let mut file = Vec::new();
        halves().write_jpeg(&mut file).unwrap();
        let picture = Picture::decode(&file).unwrap();
        assert_eq!((picture.width(), picture.height()), (40, 20));
        assert!(picture.pixels()[0][2] > 240 && picture.pixels()[39][0] > 240);
    }

    #[test]
    fn fitting_keeps_the_shape() {
        let size = |picture: Picture| (picture.width(), picture.height());
        assert_eq!(size(halves().fitted(100, 100)), (100, 50));
        assert_eq!(size(halves().fitted(100, 10)), (20, 10));
        assert_eq!(size(halves().fitted(1, 1)), (1, 1));
        assert_eq!(halves().fitted(10, 10).pixels()[0], colour(0xff_00_00));
    }

    #[test]
    fn box_art_is_shown_whole_with_its_edges_around_it() {
        let cover = halves().as_cover();
        assert_eq!((cover.width(), cover.height()), (COVER, COVER));
        let at = |x: usize, y: usize| cover.pixels()[y * COVER + x];
        assert_eq!(at(3, 64), colour(0xff_00_00));
        assert_eq!(at(120, 64), colour(0x00_00_ff));
        assert_eq!(at(3, 5), colour(0x92_05_06));
        assert_eq!(at(3, 125), colour(0x92_05_06));
        assert_eq!(cover.as_cover(), cover);
    }

    #[test]
    fn damaged_files_are_refused() {
        let mut file = Vec::new();
        halves().write_png(&mut file).unwrap();
        for bad in [&b""[..], b"text", &file[..file.len() / 2]] {
            assert!(Picture::decode(bad).is_err());
        }
        assert_eq!(Picture::new(3, vec![[0; 4]; 4]), None);
        assert_eq!(Picture::new(0, Vec::new()), None);
    }
}
