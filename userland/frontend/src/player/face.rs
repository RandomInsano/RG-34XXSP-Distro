//! What can be seen of a game: its picture, and what is drawn over that.

use std::time::Duration;

use super::notices::Notices;
use crate::draw::canvas::Canvas;
use crate::draw::enlarge::{Enlarger, Fit};
#[cfg(target_os = "linux")]
use crate::draw::level;
use crate::draw::level::LevelBar;
use crate::draw::motion::Pace;
use crate::draw::panel::PowerPanel;
use crate::draw::picture::Picture;
#[cfg(target_os = "linux")]
use crate::draw::pixel::Pixel;
use crate::draw::resting::Curtain;
use crate::draw::screens::paused::{PausePanel, PauseView};
use crate::draw::shelf::Shelf;
use crate::draw::widgets::Hint;
use crate::idle::RestView;
use crate::levels::Level;
use crate::power::PowerView;
use crate::sys::emulator::Output;

const POWER_HINTS: [Hint<'_>; 2] = [("A", "Select"), ("B", "Cancel")];
/// The largest picture of a save state.
const SAVE_PICTURE: (usize, usize) = (380, 285);

/// The screen of a game.
#[derive(Debug, Default)]
pub(super) struct Face {
    canvas: Canvas,
    enlarger: Enlarger,
    pub(super) notices: Notices,
    pause: PausePanel,
    power: PowerPanel,
    level: LevelBar,
    curtain: Curtain,
    /// When the way to the resting screen, or back, goes on.
    curtain_due: Option<Duration>,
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
    pub(super) fn new(pace: Pace) -> Self {
        Self {
            pause: PausePanel::new(pace),
            power: PowerPanel::new(pace),
            level: LevelBar::new(pace),
            curtain: Curtain::new(pace),
            ..Self::default()
        }
    }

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

    /// The game, with the menus that are open over it or the notices that are due.
    pub(super) fn show(
        &mut self,
        (output, usual_shape): (&Output, u32),
        (pause, pictures, power): (Option<PauseView>, &Shelf, Option<PowerView>),
        now: Duration,
    ) {
        self.curtain.begin(&mut self.canvas, None, now);
        self.game(output, usual_shape);
        let hints = match (&power, &pause) {
            (Some(_), _) => Some(POWER_HINTS.to_vec()),
            (None, Some(pause)) => Some(pause.hints()),
            (None, None) => None,
        };
        if hints.is_none() && self.notices.show(now) {
            self.notices.draw(&mut self.canvas, now);
            self.is_covered = true;
        }
        self.pause.draw((&mut self.canvas, pictures), pause, now);
        if let Some(hints) = hints {
            self.canvas.bottom_bar(&hints, self.notices.gauges());
            self.is_covered = true;
        }
        self.power.draw(&mut self.canvas, power, now);
        self.is_covered |= self.pause.is_there() || self.power.is_there();
        self.is_covered |= self.level.draw(&mut self.canvas, now);
        self.finish_curtain();
    }

    fn finish_curtain(&mut self) {
        self.curtain_due = self.curtain.finish(&mut self.canvas);
        self.is_covered |= self.curtain_due.is_some();
    }

    /// The resting screen.
    pub(super) fn rest(&mut self, view: Option<&RestView>, now: Duration) {
        self.curtain.begin(&mut self.canvas, view, now);
        self.is_covered = true;
        self.finish_curtain();
    }

    /// A button was pressed.
    pub(super) const fn touch(&mut self, now: Duration) {
        self.pause.touch(now);
        self.power.touch(now);
    }

    /// The volume or the brightness was changed.
    pub(super) fn show_level(&mut self, level: Level, now: Duration) {
        self.level.show(level, now);
    }

    /// What shows of that over a game that paints its own pictures.
    #[cfg(target_os = "linux")]
    pub(super) fn level(&self, now: Duration) -> Option<Level> {
        self.level.level(now)
    }

    /// When that ends.
    #[cfg(target_os = "linux")]
    pub(super) fn level_end(&self, now: Duration) -> Option<Duration> {
        self.level.end(now)
    }

    /// The same as a picture for a layer above the game's.
    #[cfg(target_os = "linux")]
    pub(super) fn level_picture(&mut self, level: Level) -> Vec<Pixel> {
        self.is_covered = true;
        level::picture(&mut self.canvas, level)
    }

    /// When a menu on its way in or out has to be painted again.
    pub(super) fn menu_due(&self) -> Option<Duration> {
        [self.pause.due(), self.power.due(), self.curtain_due]
            .into_iter()
            .flatten()
            .min()
    }

    /// When anything has to be painted again.
    #[cfg(target_os = "linux")]
    pub(super) fn due(&self, now: Duration) -> Option<Duration> {
        [self.menu_due(), self.level.due(now)]
            .into_iter()
            .flatten()
            .min()
    }

    /// The handheld is switching off.
    pub(super) fn farewell(&mut self, title: &str, text: &str) {
        self.curtain.lift();
        self.curtain_due = None;
        self.canvas.farewell(title, text);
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
