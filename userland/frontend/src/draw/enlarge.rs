//! Fits an emulator's picture to the screen with sharp pixels: only where the edge between two of them falls inside
//! a pixel of the screen are their colours mixed.

use super::area::{Area, SCREEN};
use super::canvas::Canvas;
use super::colour::mix;
use super::pixel::Pixel;
use super::{SCREEN_HEIGHT, SCREEN_WIDTH};

/// Shapes further from a square than this are a mistake.
const SENSIBLE_SHAPES: std::ops::RangeInclusive<f32> = 0.2..=5.0;

/// Which pixel of the emulator's picture to show, and how much of the next one, from 0 to 256.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Step {
    from: usize,
    next: u32,
}

/// Where an emulator's picture of one size goes on the screen. Worked out once, as the size rarely changes.
#[derive(Debug, Default)]
pub struct Enlarger {
    size: (usize, usize),
    shape: f32,
    /// First column and row on the screen.
    corner: (usize, usize),
    columns: Vec<Step>,
    rows: Vec<Step>,
    /// The last two rows that were widened, each with its number.
    widened: [(Option<usize>, Vec<Pixel>); 2],
}

/// Whether the size of the picture has changed, so that the bars beside it need cleaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// As before.
    Same,
    /// Another size or shape.
    Changed,
}

impl Enlarger {
    /// Prepares for pictures of `width` by `height` pixels, shown `shape` times as wide as high.
    pub fn fit(&mut self, (width, height): (usize, usize), shape: f32) -> Fit {
        if (width, height) == self.size && shape.to_bits() == self.shape.to_bits() {
            return Fit::Same;
        }
        self.size = (width, height);
        self.shape = shape;
        let natural = width as f32 / height.max(1) as f32;
        let shape = [shape, natural]
            .into_iter()
            .find(|shape| SENSIBLE_SHAPES.contains(shape));
        let area = shown_area(shape.unwrap_or(1.0));
        self.corner = (area.x as usize, area.y as usize);
        self.columns = steps(width, area.w as usize);
        self.rows = steps(height, area.h as usize);
        self.widened = [(None, Vec::new()), (None, Vec::new())];
        Fit::Changed
    }

    /// How wide and high the picture is on the screen.
    #[must_use]
    pub const fn shown_size(&self) -> (usize, usize) {
        (self.columns.len(), self.rows.len())
    }

    /// Draws a picture of the size given to [`Self::fit`].
    pub fn draw(&mut self, picture: &[Pixel], canvas: &mut Canvas) {
        self.widened
            .iter_mut()
            .for_each(|(number, _)| *number = None);
        let (x, y) = self.corner;
        let rows = canvas.pixels_mut().chunks_mut(SCREEN_WIDTH).skip(y);
        for (place, row) in rows.take(self.rows.len()).enumerate() {
            let step = self.rows.get(place).copied().unwrap_or_default();
            self.widen(step.from, picture);
            if step.next > 0 {
                self.widen(step.from + 1, picture);
            }
            let Some(row) = row.get_mut(x..x + self.columns.len()) else {
                return;
            };
            let [even, odd] = &self.widened;
            let (this, next) = if step.from.is_multiple_of(2) {
                (even, odd)
            } else {
                (odd, even)
            };
            if step.next == 0 {
                row.copy_from_slice(&this.1);
            } else {
                for ((pixel, this), next) in row.iter_mut().zip(&this.1).zip(&next.1) {
                    *pixel = mix(*this, *next, step.next);
                }
            }
        }
    }

    /// Stretches one row of the picture to its width on the screen, unless that was just done.
    fn widen(&mut self, number: usize, picture: &[Pixel]) {
        let [even, odd] = &mut self.widened;
        let kept = if number.is_multiple_of(2) { even } else { odd };
        if kept.0 == Some(number) {
            return;
        }
        let start = number * self.size.0;
        let row = picture.get(start..start + self.size.0).unwrap_or_default();
        let at = |place: usize| row.get(place).copied().unwrap_or_default();
        kept.1.clear();
        kept.1
            .extend(self.columns.iter().map(|step| match step.next {
                0 => at(step.from),
                share => mix(at(step.from), at(step.from + 1), share),
            }));
        kept.0 = Some(number);
    }
}

/// The largest area of this shape, in the middle of the screen.
fn shown_area(shape: f32) -> Area {
    let (width, height) = (SCREEN_WIDTH as f32, SCREEN_HEIGHT as f32);
    let (w, h) = if height * shape > width {
        (width, width / shape)
    } else {
        (height * shape, height)
    };
    let (w, h) = (w.round() as i32, h.round() as i32);
    Area::new((SCREEN.w - w) / 2, (SCREEN.h - h) / 2, w, h)
}

/// Spreads `from` pixels over `to`.
fn steps(from: usize, to: usize) -> Vec<Step> {
    // In 256ths of an emulator's pixel.
    let edge = |place: usize| place * from * 256 / to;
    let step = |place: usize| {
        let (start, end) = (edge(place), edge(place + 1));
        let (first, last) = (start / 256, end.saturating_sub(1) / 256);
        let is_mixed = last > first && first + 1 < from;
        Step {
            from: first,
            next: if is_mixed {
                ((end - (first + 1) * 256) * 256 / (end - start).max(1)) as u32
            } else {
                0
            },
        }
    };
    (0..to).map(step).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::colour::{WHITE, colour};

    #[test]
    fn a_whole_multiple_mixes_nothing() {
        let steps = steps(240, 720);
        assert!(steps.iter().all(|step| step.next == 0));
        assert_eq!(steps[3].from, 1);
        assert_eq!(steps[719].from, 239);
    }

    #[test]
    fn pictures_keep_their_shape_in_the_middle() {
        assert_eq!(shown_area(1.5), SCREEN);
        assert_eq!(shown_area(4.0 / 3.0), Area::new(40, 0, 640, 480));
        assert_eq!(shown_area(3.0), Area::new(0, 120, 720, 240));
    }

    #[test]
    fn a_picture_fills_its_area_and_no_more() {
        let mut canvas = Canvas::default();
        let mut enlarger = Enlarger::default();
        assert_eq!(enlarger.fit((160, 144), 10.0 / 9.0), Fit::Changed);
        assert_eq!(enlarger.fit((160, 144), 10.0 / 9.0), Fit::Same);
        enlarger.draw(&vec![WHITE; 160 * 144], &mut canvas);
        let lit = canvas.pixels().iter().filter(|pixel| **pixel != [0; 4]);
        assert_eq!(lit.count(), 533 * 480);
        assert!(canvas.pixels()[93..626].iter().all(|pixel| *pixel == WHITE));
    }

    #[test]
    fn nonsense_does_no_harm() {
        let mut canvas = Canvas::default();
        for (size, shape) in [((1, 1), f32::NAN), ((3000, 1), 0.0), ((7, 1000), -1.0)] {
            let mut enlarger = Enlarger::default();
            enlarger.fit(size, shape);
            enlarger.draw(&vec![colour(1); size.0 * size.1], &mut canvas);
            enlarger.draw(&[], &mut canvas);
        }
    }
}
