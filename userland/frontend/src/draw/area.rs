//! Rectangles on the screen.

use super::{SCREEN_HEIGHT, SCREEN_WIDTH};

/// A rectangle, in pixels from the top left corner of the screen. It may lie partly outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    /// The first column.
    pub x: i32,
    /// The first row.
    pub y: i32,
    /// The width.
    pub w: i32,
    /// The height.
    pub h: i32,
}

/// The whole screen.
pub const SCREEN: Area = Area::new(0, 0, SCREEN_WIDTH as i32, SCREEN_HEIGHT as i32);

impl Area {
    /// The rectangle at `x`, `y` with this width and height.
    #[must_use]
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    /// The part that lies in both.
    #[must_use]
    pub fn overlap(self, other: Self) -> Self {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let right = (self.x + self.w).min(other.x + other.w);
        let bottom = (self.y + self.h).min(other.y + other.h);
        Self::new(x, y, (right - x).max(0), (bottom - y).max(0))
    }

    /// The same area, reaching this much further to the left and right.
    #[must_use]
    pub const fn wider(self, by: i32) -> Self {
        Self::new(self.x - by, self.y, self.w + 2 * by, self.h)
    }

    /// The same shape, larger by this much on every side, or smaller.
    #[must_use]
    pub const fn grown(self, by: i32) -> Self {
        Self::new(self.x - by, self.y - by, self.w + 2 * by, self.h + 2 * by)
    }

    /// The height of its middle.
    #[must_use]
    pub const fn middle(self) -> i32 {
        self.y + self.h / 2
    }

    /// The first row below it.
    #[must_use]
    pub const fn bottom(self) -> i32 {
        self.y + self.h
    }

    /// The first column to its right.
    #[must_use]
    pub const fn right(self) -> i32 {
        self.x + self.w
    }

    /// Whether some of it can be seen.
    #[must_use]
    pub fn is_visible(self) -> bool {
        let seen = self.overlap(SCREEN);
        seen.w > 0 && seen.h > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas_apart_have_nothing_in_common() {
        let one = Area::new(0, 0, 10, 10);
        assert_eq!(one.overlap(Area::new(5, 5, 10, 10)), Area::new(5, 5, 5, 5));
        assert_eq!(one.overlap(Area::new(20, 0, 5, 5)).w, 0);
        assert!(!Area::new(-50, 0, 50, 10).is_visible());
        assert!(Area::new(-50, 0, 51, 10).is_visible());
    }
}
