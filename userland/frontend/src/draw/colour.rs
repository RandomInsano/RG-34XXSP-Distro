//! The colours of the menus, and mixing them.

use super::pixel::Pixel;

/// A colour from its usual number: `0xRRGGBB`.
#[must_use]
pub const fn colour(rgb: u32) -> Pixel {
    rgb.to_le_bytes()
}

/// Behind everything.
pub const BACKGROUND: Pixel = colour(0x14_17_1d);
/// The bar at the bottom.
pub const BAR: Pixel = colour(0x0d_0f_13);
/// Something that can be chosen.
pub const CARD: Pixel = colour(0x2a_2f_39);
/// Something that has been chosen.
pub const CHOSEN: Pixel = colour(0x45_4c_5a);
/// Behind a name that lies over a picture.
pub const SHADE: Pixel = colour(0x0c_0e_13);
/// What the buttons act on now.
pub const LIT: Pixel = colour(0x8a_b8_ff);
/// A key that stays pressed.
pub const CHOSEN_KEY: Pixel = colour(0x5a_63_73);
/// Text on something that cannot be chosen now.
pub const UNAVAILABLE: Pixel = colour(0x8b_93_a1);
/// Something empty, or less than a card.
pub const FAINT: Pixel = colour(0x1f_24_2d);
/// The part of a bar that is taken by others.
pub const TAKEN: Pixel = colour(0x6b_74_84);
/// Text.
pub const TEXT: Pixel = colour(0xf1_f3_f6);
/// Text that matters less.
pub const DIM: Pixel = colour(0xb3_ba_c6);
/// Text on [`LIT`].
pub const INK: Pixel = colour(0x0d_14_21);
/// The clearest text.
pub const WHITE: Pixel = colour(0xff_ff_ff);
/// Text in the bar at the bottom.
pub const BAR_TEXT: Pixel = colour(0xd5_da_e2);
/// A button's name in the bar.
pub const BUTTON: Pixel = colour(0x3a_41_4e);
/// The battery when it is almost empty.
pub const WARNING: Pixel = colour(0xff_9c_8f);

/// How much a colour covers what is below: from 0, not at all, to 255.
pub type Opacity = u8;
/// Covers everything below.
pub const SOLID: Opacity = 255;

/// A share of 256.
pub(super) const fn share(opacity: Opacity) -> u32 {
    opacity as u32 + (opacity as u32 >> 7)
}

/// Mixes two colours: `share` is how much of `over`, from 0 to 256.
#[inline]
pub(super) const fn mix(under: Pixel, over: Pixel, share: u32) -> Pixel {
    const EVEN: u32 = 0x00ff_00ff;
    let (under, over) = (u32::from_le_bytes(under), u32::from_le_bytes(over));
    let rest = 256 - share;
    let even = (((under & EVEN) * rest + (over & EVEN) * share) >> 8) & EVEN;
    let green = 0xff00;
    let odd = (((under & green) * rest + (over & green) * share) >> 8) & green;
    (even | odd).to_le_bytes()
}

/// A colour on its way from another, from 0 to 1.
pub(super) fn tint(from: Pixel, to: Pixel, far: f32) -> Pixel {
    mix(from, to, share((far * 255.0) as Opacity))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixing_stays_between_the_two() {
        assert_eq!(mix(BACKGROUND, WHITE, share(0)), BACKGROUND);
        assert_eq!(mix(BACKGROUND, LIT, share(SOLID)), LIT);
        assert_eq!(mix(colour(0), WHITE, 128), colour(0x7f_7f_7f));
    }
}
