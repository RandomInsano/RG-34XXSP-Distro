//! What can be seen of a game: its picture, and what is drawn over that.

use std::time::Duration;

use super::notices::Notices;
use crate::draw::canvas::Canvas;
use crate::draw::enlarge::{Enlarger, Fit};
use crate::draw::picture::Picture;
use crate::draw::widgets::Hint;
use crate::sys::emulator::Output;

const PAUSE_HINTS: [Hint<'_>; 2] = [("A", "Select"), ("B", "Resume")];
/// The largest picture of a save state.
const SAVE_PICTURE: (usize, usize) = (380, 285);

/// The screen of a game.
#[derive(Debug, Default)]
pub(super) struct Face {
    canvas: Canvas,
    enlarger: Enlarger,
    pub(super) notices: Notices,
    /// Something was drawn over the game, perhaps beside its picture, where nothing else would clean it away.
    is_covered: bool,
}

/// How many times as wide as high the picture is, if the emulator does not say: in thousandths, 0 for unknown.
fn shape(output: &Output, usual: u32) -> f32 {
    if output.shape > 0.0 {
        output.shape
    } else {
        f32::from(u16::try_from(usual).unwrap_or_default()) / 1000.0
    }
}

impl Face {
    pub(super) const fn canvas(&self) -> &Canvas {
        &self.canvas
    }

    fn game(&mut self, output: &Output, usual_shape: u32) {
        let height = output.pixels.len().checked_div(output.width);
        let size = (output.width, height.unwrap_or_default());
        if size.0 == 0 {
            self.canvas.pixels_mut().fill([0; 4]);
            return;
        }
        let fit = self.enlarger.fit(size, shape(output, usual_shape));
        if fit == Fit::Changed || self.is_covered {
            self.canvas.pixels_mut().fill([0; 4]);
        }
        self.is_covered = false;
        self.enlarger.draw(&output.pixels, &mut self.canvas);
    }

    /// The running game, with the notices that are due.
    pub(super) fn playing(&mut self, output: &Output, usual_shape: u32, now: Duration) {
        self.game(output, usual_shape);
        if self.notices.show(now) {
            self.notices.draw(&mut self.canvas, now);
            self.is_covered = true;
        }
    }

    /// The game behind the pause menu.
    pub(super) fn paused(
        &mut self,
        (output, usual_shape): (&Output, u32),
        title: &str,
        (rows, focus): &(Vec<(&str, String)>, usize),
    ) {
        self.game(output, usual_shape);
        self.canvas.pause_panel(title, rows, *focus);
        self.canvas.bottom_bar(&PAUSE_HINTS, self.notices.battery());
        self.is_covered = true;
    }

    /// The handheld is switching off.
    pub(super) fn farewell(&mut self, text: &str) {
        self.canvas.farewell("Switching off", text);
        self.is_covered = true;
    }
}

/// The picture for a save state, and how large to make it.
pub(super) fn save_picture(output: &Output, usual_shape: u32) -> Option<(Picture, (usize, usize))> {
    let picture = Picture::new(output.width, output.pixels.clone())?;
    let mut enlarger = Enlarger::default();
    enlarger.fit(
        (picture.width(), picture.height()),
        shape(output, usual_shape),
    );
    Some((picture, fitted(enlarger.shown_size())))
}

/// The largest size for [`SAVE_PICTURE`] with the shape of this one.
fn fitted((width, height): (usize, usize)) -> (usize, usize) {
    let (most_width, most_height) = SAVE_PICTURE;
    let scaled = |side: usize, most: usize, other: usize| {
        side.saturating_mul(most)
            .checked_div(other)
            .unwrap_or_default()
    };
    let by_height = scaled(width, most_height, height);
    if by_height <= most_width {
        (by_height, most_height)
    } else {
        (most_width, scaled(height, most_width, width))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_of_a_save_keeps_its_shape() {
        assert_eq!(fitted((640, 480)), (380, 285));
        assert_eq!(fitted((533, 480)), (316, 285));
        assert_eq!(fitted((720, 240)), (380, 126));
        assert_eq!(fitted((0, 0)), (0, 285));
    }
}
