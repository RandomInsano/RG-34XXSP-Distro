//! The notice, and a picture that shows how the display chip mixes colours.
#![expect(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    reason = "a tool for developers, with values that fit"
)]

use rg_front::draw::area::Area;
use rg_front::draw::canvas::Canvas;
use rg_front::draw::colour::{SOLID, TEXT};
use rg_front::draw::pixel::Pixel;
use rg_front::draw::text::Style;
use rg_front::draw::{SCREEN_WIDTH, area::SCREEN};

pub(crate) const WIDTH: u16 = 560;
pub(crate) const HEIGHT: u16 = 150;
/// How much of the game the panel hides.
const PANEL: u8 = 150;
const HALF: Pixel = [128, 128, 128, 0];
const BLACK: Pixel = [0; 4];
/// Two squares on the notice. Their pixels are half see-through white, stored in the two ways there are: the colour
/// already counts how much it covers, or it does not.
const SQUARES: [(Area, Pixel); 2] = [
    (Area::new(100, 25, 100, 100), [128, 128, 128, 128]),
    (Area::new(360, 25, 100, 100), [255, 255, 255, 128]),
];

/// `strength` fades all of it: from 0, invisible, to 255.
pub(crate) fn draw(strength: u8) -> Vec<Pixel> {
    let mut canvas = Canvas::default();
    canvas.fill(SCREEN, BLACK, SOLID);
    let style = Style::bold(24, TEXT);
    canvas.text((24, 56), style, "A see-through notice above the game");
    let rows = canvas.pixels().chunks(SCREEN_WIDTH).take(HEIGHT.into());
    let pixels = rows.flat_map(|row| row.iter().take(WIDTH.into()));
    pixels.map(|&pixel| panel(pixel, strength)).collect()
}

fn share(value: u8, of: u8) -> u8 {
    (u16::from(value) * u16::from(of) / 255) as u8
}

/// Black and see-through where there is no text.
fn panel([blue, green, red, _]: Pixel, strength: u8) -> Pixel {
    let text = blue.max(green).max(red);
    let cover = PANEL + share(255 - PANEL, text);
    [blue, green, red, share(cover, strength)]
}

/// For the layer: only the squares.
pub(crate) fn squares() -> Vec<Pixel> {
    let places = (0..i32::from(HEIGHT)).flat_map(|y| (0..i32::from(WIDTH)).map(move |x| (x, y)));
    let pixel = |(x, y)| {
        let here = Area::new(x, y, 1, 1);
        let square = SQUARES.iter().find(|(area, _)| area.overlap(here) == here);
        square.map_or(BLACK, |(_, pixel)| *pixel)
    };
    places.map(pixel).collect()
}

/// For below the layer: grey, and black behind the squares. Half white above black is this grey, so the square that is
/// stored as the chip wants it cannot be seen.
pub(crate) fn below_squares((left, top): (u16, u16)) -> Canvas {
    let mut canvas = Canvas::default();
    canvas.fill(SCREEN, HALF, SOLID);
    for (area, _) in SQUARES {
        let (x, y) = (area.x + i32::from(left), area.y + i32::from(top));
        canvas.fill(Area::new(x, y, area.w, area.h), BLACK, SOLID);
    }
    let style = Style::bold(24, BLACK);
    canvas.text((40, 40), style, "One square should be visible below.");
    canvas.text((40, 80), style, "Left or right? Darker or brighter?");
    canvas
}
