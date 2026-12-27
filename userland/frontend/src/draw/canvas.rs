//! The picture for the screen, and shapes on it.

use super::area::{Area, SCREEN};
use super::colour::{BACKGROUND, Opacity, SOLID, mix, share};
use super::picture::Picture;
use super::pixel::Pixel;
use super::text::Fonts;
use super::{SCREEN_HEIGHT, SCREEN_WIDTH};

/// A picture the size of the screen.
#[derive(Debug)]
pub struct Canvas {
    pixels: Vec<Pixel>,
    clip: Area,
    pub(super) fonts: Fonts,
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            pixels: vec![[0; 4]; SCREEN_WIDTH * SCREEN_HEIGHT],
            clip: SCREEN,
            fonts: Fonts::default(),
        }
    }
}

impl Canvas {
    /// The picture, row by row.
    #[must_use]
    pub fn pixels(&self) -> &[Pixel] {
        &self.pixels
    }

    /// The picture, to change it as a whole.
    pub fn pixels_mut(&mut self) -> &mut [Pixel] {
        &mut self.pixels
    }

    /// Draws only within this area until [`Self::unclip`].
    pub fn clip(&mut self, area: Area) {
        self.clip = area.overlap(SCREEN);
    }

    /// Draws everywhere again.
    pub const fn unclip(&mut self) {
        self.clip = SCREEN;
    }

    /// The part of a row that may be drawn on.
    fn row(&mut self, x: i32, y: i32, width: i32) -> &mut [Pixel] {
        let seen = Area::new(x, y, width, 1).overlap(self.clip);
        if seen.h == 0 {
            return &mut [];
        }
        let start = seen.y as usize * SCREEN_WIDTH + seen.x as usize;
        let row = self.pixels.get_mut(start..start + seen.w as usize);
        row.unwrap_or_default()
    }

    /// The same, with how many of its pixels cannot be drawn on at the start.
    pub(super) fn row_from(&mut self, x: i32, y: i32, width: i32) -> (usize, &mut [Pixel]) {
        let hidden = (self.clip.x - x).max(0) as usize;
        (hidden, self.row(x, y, width))
    }

    /// Fills a rectangle.
    pub fn fill(&mut self, area: Area, colour: Pixel, opacity: Opacity) {
        if opacity == 0 {
            return;
        }
        for y in area.y.max(0)..area.bottom().min(SCREEN.h) {
            let row = self.row(area.x, y, area.w);
            if opacity == SOLID {
                row.fill(colour);
            } else {
                let share = share(opacity);
                row.iter_mut()
                    .for_each(|pixel| *pixel = mix(*pixel, colour, share));
            }
        }
    }

    /// Draws one pixel.
    #[inline]
    pub(super) fn dot(&mut self, x: i32, y: i32, colour: Pixel, opacity: Opacity) {
        if opacity > 0
            && let Some(pixel) = self.row(x, y, 1).first_mut()
        {
            *pixel = mix(*pixel, colour, share(opacity));
        }
    }

    /// Fills a rectangle with round corners.
    pub fn rounded(&mut self, area: Area, radius: i32, colour: Pixel) {
        self.faint_card(area, radius, (colour, SOLID));
    }

    /// The same, partly see-through.
    pub(super) fn faint_card(&mut self, area: Area, radius: i32, (colour, seen): (Pixel, Opacity)) {
        let radius = radius.min(area.h / 2).min(area.w / 2);
        let Area { x, y, w, h } = area;
        self.fill(Area::new(x, y + radius, w, h - 2 * radius), colour, seen);
        for row in 0..radius {
            for y in [y + row, area.bottom() - 1 - row] {
                self.fill(Area::new(x + radius, y, w - 2 * radius, 1), colour, seen);
                for column in 0..radius {
                    let opacity = part(corner(column, row, radius), seen);
                    self.dot(x + column, y, colour, opacity);
                    self.dot(area.right() - 1 - column, y, colour, opacity);
                }
            }
        }
    }

    /// Darkens the topmost `height` rows of something with round corners. The last `fall` of them fade out.
    pub(super) fn shade(
        &mut self,
        area: Area,
        (radius, height, fall): (i32, i32, i32),
        (colour, seen): (Pixel, Opacity),
    ) {
        for row in 0..height.min(area.h) {
            let y = area.y + row;
            let seen = i32::from(seen) * (height - row).min(fall) / fall.max(1);
            let seen = seen as Opacity;
            let is_plain = row >= radius && y < area.bottom() - radius;
            let corner = if is_plain { 0 } else { radius };
            let middle = Area::new(area.x + corner, y, area.w - 2 * corner, 1);
            self.fill(middle, colour, seen);
            for column in 0..corner {
                let x = area.x + column;
                let opacity = part(inside(area, radius, x, y), seen);
                self.dot(x, y, colour, opacity);
                self.dot(area.right() - 1 - column, y, colour, opacity);
            }
        }
    }

    /// Draws a frame with round corners, just inside the area.
    pub fn ring(&mut self, area: Area, radius: i32, thickness: i32, colour: Pixel) {
        self.faint_ring(area, radius, thickness, (colour, SOLID));
    }

    /// The same, partly see-through.
    pub(super) fn faint_ring(
        &mut self,
        area: Area,
        radius: i32,
        thickness: i32,
        (colour, seen): (Pixel, Opacity),
    ) {
        let inner = area.grown(-thickness);
        let inner_radius = (radius - thickness).max(1);
        for y in area.y..area.bottom() {
            let is_side =
                y >= area.y + radius + thickness && y < area.bottom() - radius - thickness;
            let mut x = area.x;
            while x < area.right() {
                if is_side && x == inner.x {
                    x = inner.right();
                }
                let outside = u32::from(inside(area, radius, x, y));
                let hole = u32::from(inside(inner, inner_radius, x, y));
                let opacity = (outside * (255 - hole) / 255) as u8;
                self.dot(x, y, colour, part(opacity, seen));
                x += 1;
            }
        }
    }

    /// Draws a picture with round corners, faded towards the background by `fade`.
    pub fn picture(&mut self, picture: &Picture, (x, y): (i32, i32), radius: i32, fade: Opacity) {
        let area = Area::new(x, y, picture.width() as i32, picture.height() as i32);
        for (line, y) in picture.rows().zip(y..) {
            let is_plain = y >= area.y + radius && y < area.bottom() - radius;
            if is_plain && fade == 0 {
                // Most of a screen of box art is drawn here.
                let (hidden, row) = self.row_from(x, y, area.w);
                let seen = line.get(hidden..).unwrap_or_default();
                row.iter_mut().zip(seen).for_each(|(to, from)| *to = *from);
                continue;
            }
            for (pixel, x) in line.iter().zip(x..) {
                let opacity = if is_plain {
                    SOLID
                } else {
                    inside(area, radius, x, y)
                };
                self.dot(x, y, mix(*pixel, BACKGROUND, share(fade)), opacity);
            }
        }
    }
}

/// This part of an opacity.
pub(super) fn part(opacity: Opacity, seen: Opacity) -> Opacity {
    (u32::from(opacity) * u32::from(seen) / 255) as Opacity
}

/// How much of a pixel lies inside a rounded rectangle.
fn inside(area: Area, radius: i32, x: i32, y: i32) -> Opacity {
    let (from_left, from_right) = (x - area.x, area.right() - 1 - x);
    let (from_top, from_bottom) = (y - area.y, area.bottom() - 1 - y);
    let (column, row) = (from_left.min(from_right), from_top.min(from_bottom));
    if column < 0 || row < 0 {
        0
    } else if column >= radius || row >= radius {
        SOLID
    } else {
        corner(column, row, radius)
    }
}

/// How much of a pixel lies inside a round corner, counted from the corner.
fn corner(column: i32, row: i32, radius: i32) -> Opacity {
    let far = |place: i32| (radius - place) as f32 - 0.5;
    let distance = (far(column) * far(column) + far(row) * far(row)).sqrt();
    ((radius as f32 + 0.5 - distance) * 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::colour::{WHITE, colour};

    fn at(canvas: &Canvas, x: usize, y: usize) -> Pixel {
        canvas.pixels()[y * SCREEN_WIDTH + x]
    }

    #[test]
    fn nothing_is_drawn_outside_the_clip() {
        let mut canvas = Canvas::default();
        canvas.clip(Area::new(10, 10, 5, 5));
        canvas.fill(Area::new(-100, -100, 2000, 2000), WHITE, SOLID);
        canvas.rounded(Area::new(-5, -5, 30, 30), 8, WHITE);
        let count = |canvas: &Canvas| {
            let pixels = canvas.pixels().iter();
            pixels.filter(|pixel| **pixel == WHITE).count()
        };
        assert_eq!(count(&canvas), 25);
        assert_eq!(at(&canvas, 14, 14), WHITE);
        canvas.unclip();
        canvas.fill(Area::new(719, 479, 10, 10), WHITE, SOLID);
        assert_eq!(count(&canvas), 26);
        canvas.fill(Area::new(-20, 0, 10, 10), WHITE, SOLID);
        assert_eq!(count(&canvas), 26);
    }

    #[test]
    fn corners_are_round_and_the_same_on_all_sides() {
        let mut canvas = Canvas::default();
        canvas.rounded(Area::new(0, 0, 40, 30), 8, WHITE);
        assert_eq!(at(&canvas, 0, 0), colour(0));
        assert_eq!(at(&canvas, 8, 0), WHITE);
        assert_eq!(at(&canvas, 20, 15), WHITE);
        for (x, y) in [(1, 3), (2, 2), (4, 1)] {
            let pixel = at(&canvas, x, y);
            assert_eq!(pixel, at(&canvas, 39 - x, y));
            assert_eq!(pixel, at(&canvas, x, 29 - y));
        }
    }

    #[test]
    fn a_ring_is_empty_inside() {
        let mut canvas = Canvas::default();
        canvas.ring(Area::new(0, 0, 60, 60), 12, 4, WHITE);
        assert_eq!(at(&canvas, 30, 1), WHITE);
        assert_eq!(at(&canvas, 1, 30), WHITE);
        assert_eq!(at(&canvas, 58, 30), WHITE);
        assert_eq!(at(&canvas, 30, 30), colour(0));
        assert_eq!(at(&canvas, 0, 0), colour(0));
    }
}
