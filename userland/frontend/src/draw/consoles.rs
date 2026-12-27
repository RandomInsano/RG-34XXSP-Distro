//! The pictures of the consoles, which are part of this program.

use super::picture::Picture;

/// The file with the picture of a console.
fn file(id: &str) -> Option<&'static [u8]> {
    macro_rules! files {
        ($($id:literal)*) => {
            match id {
                $($id => Some(include_bytes!(concat!("consoles/", $id, ".png"))),)*
                _ => None,
            }
        };
    }
    files!(
        "nes" "snes" "gen" "gb" "gba" "n64" "gg" "psx" "gbc" "sms" "scd" "32x" "tg16" "a26" "lynx"
        "ngpc" "ws" "vb"
    )
}

/// What is on the tile of the console with this id, the shade under its text included.
#[must_use]
pub fn picture(id: &str) -> Option<Picture> {
    Picture::decode(file(id)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consoles::CONSOLES;

    #[test]
    fn every_console_has_a_picture_of_the_same_size() {
        for console in CONSOLES {
            let picture = picture(console.id).unwrap();
            assert_eq!((picture.width(), picture.height()), (160, 88));
        }
        assert!(picture("toaster").is_none());
    }
}
