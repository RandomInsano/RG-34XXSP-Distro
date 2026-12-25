//! One pixel as the screen wants it, and the other forms emulators use.
#![expect(clippy::as_conversions, reason = "the values are masked to fit")]

/// Blue, green, red, and a byte the screen ignores.
pub type Pixel = [u8; 4];

/// How an emulator stores its pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PixelFormat {
    /// Two bytes: five bits each for red, green and blue. What libretro assumes when nothing is said.
    #[default]
    Rgb555,
    /// Four bytes, as the screen has them.
    Xrgb8888,
    /// Two bytes: five bits for red, six for green, five for blue.
    Rgb565,
}

impl PixelFormat {
    /// How many bytes a pixel takes.
    #[must_use]
    pub const fn size(self) -> usize {
        match self {
            Self::Rgb555 | Self::Rgb565 => 2,
            Self::Xrgb8888 => 4,
        }
    }

    /// Adds a row of an emulator's picture to `pixels`. Bytes left over at the end are ignored.
    pub fn append_row(self, row: &[u8], pixels: &mut Vec<Pixel>) {
        match self {
            Self::Rgb555 => pixels.extend(row.as_chunks().0.iter().map(|&two| from_555(two))),
            Self::Rgb565 => pixels.extend(row.as_chunks().0.iter().map(|&two| from_565(two))),
            Self::Xrgb8888 => pixels.extend_from_slice(row.as_chunks().0),
        }
    }
}

const fn from_555(bytes: [u8; 2]) -> Pixel {
    let value = u16::from_ne_bytes(bytes);
    [widen_5(value), widen_5(value >> 5), widen_5(value >> 10), 0]
}

const fn from_565(bytes: [u8; 2]) -> Pixel {
    let value = u16::from_ne_bytes(bytes);
    let green = (value >> 5 & 0x3f) as u8;
    [
        widen_5(value),
        green << 2 | green >> 4,
        widen_5(value >> 11),
        0,
    ]
}

/// The lowest five bits, stretched so that the largest value becomes 255.
const fn widen_5(value: u16) -> u8 {
    let five = (value & 0x1f) as u8;
    five << 3 | five >> 2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn converted(format: PixelFormat, value: u16) -> Vec<Pixel> {
        let mut pixels = Vec::new();
        format.append_row(&value.to_ne_bytes(), &mut pixels);
        pixels
    }

    #[test]
    fn full_colours_stay_full() {
        for (format, red, green, blue) in [
            (PixelFormat::Rgb555, 0x7c00, 0x03e0, 0x001f),
            (PixelFormat::Rgb565, 0xf800, 0x07e0, 0x001f),
        ] {
            assert_eq!(converted(format, red), [[0, 0, 255, 0]]);
            assert_eq!(converted(format, green), [[0, 255, 0, 0]]);
            assert_eq!(converted(format, blue), [[255, 0, 0, 0]]);
        }
    }

    #[test]
    fn half_a_pixel_at_the_end_is_ignored() {
        let mut pixels = Vec::new();
        PixelFormat::Xrgb8888.append_row(&[1, 2, 3, 4, 5, 6], &mut pixels);
        PixelFormat::Rgb565.append_row(&[0, 0, 9], &mut pixels);
        assert_eq!(pixels, [[1, 2, 3, 4], [0, 0, 0, 0]]);
    }
}
