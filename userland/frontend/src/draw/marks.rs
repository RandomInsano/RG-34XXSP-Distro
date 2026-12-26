//! Small marks drawn with lines: whether a game is a known copy, and what is known of a Wi-Fi network.

use super::area::Area;
use super::canvas::Canvas;
use super::colour::Opacity;
use super::pixel::Pixel;

/// Marks are drawn in a square of 24, and shown in one of this size.
pub(super) const SIZE: i32 = 18;

/// The points of a line, and how thick it is.
type Line = (&'static [(f32, f32)], f32);

const TICK: &[Line] = &[(&[(5.0, 12.5), (9.7, 17.2), (19.0, 7.5)], 3.0)];
const HOURGLASS: &[Line] = &[
    (&[(6.0, 3.0), (18.0, 3.0)], 2.2),
    (&[(6.0, 21.0), (18.0, 21.0)], 2.2),
    (
        &[
            (8.0, 3.0),
            (8.0, 6.5),
            (12.0, 12.0),
            (8.0, 17.5),
            (8.0, 21.0),
        ],
        2.2,
    ),
    (
        &[
            (16.0, 3.0),
            (16.0, 6.5),
            (12.0, 12.0),
            (16.0, 17.5),
            (16.0, 21.0),
        ],
        2.2,
    ),
];
const QUESTION: &[Line] = &[
    (
        &[
            (8.0, 8.5),
            (8.6, 6.4),
            (10.2, 5.0),
            (12.4, 4.6),
            (14.5, 5.4),
            (15.8, 7.2),
            (15.9, 9.4),
            (14.8, 11.3),
            (13.8, 12.1),
            (12.5, 13.2),
            (12.0, 14.7),
        ],
        2.6,
    ),
    (&[(12.0, 19.4), (12.0, 19.6)], 3.2),
];

/// A mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    Tick,
    Hourglass,
    Question,
}

/// How far a point is from a line between two others.
fn distance(at: (f32, f32), from: (f32, f32), to: (f32, f32)) -> f32 {
    let (across, down) = (to.0 - from.0, to.1 - from.1);
    let length = (across * across + down * down).max(f32::EPSILON);
    let along = ((at.0 - from.0) * across + (at.1 - from.1) * down) / length;
    let along = along.clamp(0.0, 1.0);
    (at.0 - from.0 - along * across).hypot(at.1 - from.1 - along * down)
}

/// How much of a pixel the lines cover, given its middle in the square of 24.
fn covered(lines: &[Line], at: (f32, f32), scale: f32) -> f32 {
    let mut most = 0.0_f32;
    for (points, thickness) in lines {
        for ends in points.windows(2) {
            if let [from, to] = ends {
                let far = distance(at, *from, *to) - thickness / 2.0;
                most = most.max(0.5 - far * scale);
            }
        }
    }
    most.min(1.0)
}

/// A signal, in a square of this size: a dot with three arcs above it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Fan {
    /// The corner.
    pub(super) at: (i32, i32),
    pub(super) size: i32,
    /// How well each part can be seen, from 0 to 1, starting with the dot.
    pub(super) parts: [f32; 4],
}

/// The dot's middle and radius, in a square of 24.
const DOT: ((f32, f32), f32) = ((12.0, 18.5), 1.9);
const STROKE: f32 = 2.2;

/// An arc over a point below its middle: that point, its radius, and half of how wide it is.
struct Arc {
    y: f32,
    radius: f32,
    half: f32,
}

const ARCS: [Arc; 3] = [
    Arc {
        y: 18.228,
        radius: 4.9,
        half: 3.4,
    },
    Arc {
        y: 17.947,
        radius: 9.3,
        half: 6.4,
    },
    Arc {
        y: 17.529,
        radius: 13.6,
        half: 9.4,
    },
];

impl Arc {
    /// How far a point is from it. `across` counts from its middle.
    fn distance(&self, (across, y): (f32, f32)) -> f32 {
        let (across, up) = (across.abs(), self.y - y);
        let end = (self.radius * self.radius - self.half * self.half).sqrt();
        if across * end <= up * self.half {
            (across.hypot(up) - self.radius).abs()
        } else {
            (across - self.half).hypot(up - end)
        }
    }
}

/// How much of a pixel with this middle is covered by a signal.
fn fan_at(parts: [f32; 4], at: (f32, f32), scale: f32) -> f32 {
    let from_middle = (at.0 - DOT.0.0, at.1);
    let dot = from_middle.0.hypot(at.1 - DOT.0.1) - DOT.1;
    let arcs = ARCS.map(|arc| arc.distance(from_middle) - STROKE / 2.0);
    let far = std::iter::once(dot).chain(arcs);
    let shares = far.zip(parts).map(|(far, part)| {
        let covered = 0.5 - far * scale;
        covered.clamp(0.0, 1.0) * part
    });
    shares.fold(0.0, f32::max)
}

impl Canvas {
    pub(super) fn fan(&mut self, fan: &Fan, colour: Pixel) {
        let scale = fan.size as f32 / 24.0;
        let middle = |place: i32| (place as f32 + 0.5) / scale;
        for y in 0..fan.size {
            for x in 0..fan.size {
                let share = fan_at(fan.parts, (middle(x), middle(y)), scale);
                let (x, y) = (fan.at.0 + x, fan.at.1 + y);
                self.dot(x, y, colour, (share * 255.0) as Opacity);
            }
        }
    }

    /// A lock, 14 wide and 18 high.
    pub(super) fn lock(&mut self, (left, top): (i32, i32), colour: Pixel) {
        for y in 0..8 {
            for x in 0..14 {
                let across = x as f32 + 0.5 - 7.0;
                // The legs go straight down from the middle of the arc.
                let up = (5.5 - (y as f32 + 0.5)).max(0.0);
                let far = (across.hypot(up) - 3.5).abs() - 1.0;
                let share = (0.5 - far).clamp(0.0, 1.0);
                self.dot(left + x, top + y, colour, (share * 255.0) as Opacity);
            }
        }
        self.rounded(Area::new(left + 1, top + 8, 12, 9), 2, colour);
    }

    /// Draws a mark. The corner is its top left one.
    pub(super) fn mark(
        &mut self,
        mark: Mark,
        (left, top): (i32, i32),
        (colour, seen): (Pixel, Opacity),
    ) {
        if seen == 0 {
            return;
        }
        let lines = match mark {
            Mark::Tick => TICK,
            Mark::Hourglass => HOURGLASS,
            Mark::Question => QUESTION,
        };
        let scale = SIZE as f32 / 24.0;
        let middle = |place: i32| (place as f32 + 0.5) / scale;
        for y in 0..SIZE {
            for x in 0..SIZE {
                let share = covered(lines, (middle(x), middle(y)), scale);
                let opacity = share * f32::from(seen);
                self.dot(left + x, top + y, colour, opacity as Opacity);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::colour::{SOLID, WHITE};
    use super::*;
    use crate::draw::SCREEN_WIDTH;

    #[test]
    fn marks_stay_in_their_square_and_differ() {
        let picture = |mark| {
            let mut canvas = Canvas::default();
            canvas.mark(mark, (10, 10), (WHITE, SOLID));
            let pixels = canvas.pixels().iter().enumerate();
            for (place, _) in pixels.filter(|(_, pixel)| **pixel != [0; 4]) {
                let (x, y) = (place % SCREEN_WIDTH, place / SCREEN_WIDTH);
                assert!((10..28).contains(&x) && (10..28).contains(&y), "{x} {y}");
            }
            canvas.pixels().to_vec()
        };
        let pictures = [Mark::Tick, Mark::Hourglass, Mark::Question].map(picture);
        assert!(pictures[0] != pictures[1] && pictures[1] != pictures[2]);
    }

    #[test]
    fn a_signal_shows_how_strong_it_is() {
        let seen = |parts| {
            let mut canvas = Canvas::default();
            let (at, size) = ((10, 10), 28);
            canvas.fan(&Fan { at, size, parts }, WHITE);
            let pixels = canvas.pixels().iter();
            pixels.map(|pixel| u64::from(pixel[0])).sum::<u64>()
        };
        let weak = seen([1.0, 0.25, 0.25, 0.25]);
        assert!(seen([0.0; 4]) == 0 && weak > 0);
        assert!(seen([1.0; 4]) > 2 * weak);
    }
}
