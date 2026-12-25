//! The resting screen: black, with only the time and the battery. The menus and a paused game slowly go over to it, and
//! are back at once.

use std::time::Duration;

use super::area::SCREEN;
use super::canvas::Canvas;
use super::colour::{BACKGROUND, SOLID, TAKEN, colour, mix};
use super::motion::{Curve, Motion, Pace};
use super::pixel::Pixel;
use super::text::Style;
use super::widgets::BATTERY_LOW;
use crate::idle::RestView;

const BLACK: Pixel = colour(0);
const TIME: Style = Style::bold(104, colour(0x8b_93_a1));
const HALF: Style = Style::regular(32, TAKEN);
const DAY: Style = Style::regular(22, TAKEN);
/// The digits of the time stand a little closer than usual.
const CLOSER: i32 = 2;
const HALF_GAP: i32 = 12;
/// The middle of the time and of the day, from the top.
const TIME_MIDDLE: i32 = 222;
const DAY_MIDDLE: i32 = 295;
/// The low battery's colour while the screen rests.
const EMPTY: Pixel = super::colour::WARNING;

/// How long the picture before takes to go, and the next to come.
const GOES: Duration = Duration::from_millis(200);
const RESTS: Duration = Duration::from_millis(900);
const WAKES: Duration = Duration::from_millis(240);

impl Canvas {
    /// Draws the resting screen.
    pub fn resting(&mut self, view: &RestView) {
        self.unclip();
        self.fill(SCREEN, BLACK, SOLID);
        let digits: Vec<_> = view.time.chars().map(String::from).collect();
        let widths = digits
            .iter()
            .map(|digit| self.text_width(TIME, digit) - CLOSER);
        let time: i32 = widths.sum();
        let mut x = (SCREEN.w - time - HALF_GAP - self.text_width(HALF, view.half)) / 2;
        for digit in &digits {
            x += self.text((x, TIME_MIDDLE), TIME, digit) - CLOSER;
        }
        // Both stand on the same line.
        let below = (f32::from(TIME.size - HALF.size) * 0.357).round() as i32;
        self.text((x + HALF_GAP, TIME_MIDDLE + below), HALF, view.half);
        let x = (SCREEN.w - self.text_width(DAY, &view.day)) / 2;
        self.text((x, DAY_MIDDLE), DAY, &view.day);
        if let Some(level) = view.battery {
            let colour = if level > BATTERY_LOW { TAKEN } else { EMPTY };
            self.battery_in(level, (colour, BLACK));
        }
    }
}

/// Goes from the menus or a game to the resting screen, and back.
#[derive(Default)]
pub struct Curtain {
    motion: Motion,
    is_resting: bool,
    old: Option<(Vec<Pixel>, Duration)>,
}

impl std::fmt::Debug for Curtain {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut curtain = formatter.debug_struct("Curtain");
        curtain
            .field("is_resting", &self.is_resting)
            .finish_non_exhaustive()
    }
}

impl Curtain {
    /// The screen does not rest.
    #[must_use]
    pub fn new(pace: Pace) -> Self {
        Self {
            motion: Motion::new(pace),
            ..Self::default()
        }
    }

    /// Comes before painting, while the canvas still has the last picture. `view` is there while the screen rests, and
    /// is painted here. Without it, the menus or the game have to be painted next.
    pub fn begin(&mut self, canvas: &mut Canvas, view: Option<&RestView>, now: Duration) {
        self.motion.begin(now);
        if self.is_resting != view.is_some() {
            self.is_resting = view.is_some();
            let old = self.motion.moves().then(|| canvas.pixels().to_vec());
            self.old = old.map(|old| (old, now));
        }
        if let Some(view) = view {
            canvas.resting(view);
        }
    }

    /// Comes after painting. When there is more to see soon, gives the time for that.
    pub fn finish(&mut self, canvas: &mut Canvas) -> Option<Duration> {
        let (old, since) = self.old.take()?;
        let comes = if self.is_resting { RESTS } else { WAKES };
        let gone = Curve::In.at(self.motion.since(since, GOES));
        let come = self.motion.since(since, comes);
        let share = |far: f32| (far * 256.0) as u32;
        let (kept, come) = (share(1.0 - gone), share(come));
        for (new, old) in canvas.pixels_mut().iter_mut().zip(&old) {
            *new = mix(mix(BACKGROUND, *new, come), *old, kept);
        }
        let due = self.motion.due();
        self.old = due.map(|_| (old, since));
        due
    }

    /// Something else was on the screen, such as nothing at all.
    pub fn lift(&mut self) {
        (self.is_resting, self.old) = (false, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::colour::WHITE;

    fn view() -> RestView {
        RestView {
            time: "12:58".to_owned(),
            half: "PM",
            day: "Wednesday, September 30".to_owned(),
            battery: Some(100),
        }
    }

    #[test]
    fn it_goes_slowly_and_comes_back_quickly() {
        let mut curtain = Curtain::new(Pace::Moving);
        let mut canvas = Canvas::default();
        let mut paint = |view: Option<&RestView>, time| {
            let now = Duration::from_millis(time);
            curtain.begin(&mut canvas, view, now);
            if view.is_none() {
                canvas.fill(SCREEN, WHITE, SOLID);
            }
            let due = curtain.finish(&mut canvas);
            (canvas.pixels()[0], due.is_some())
        };
        let view = view();
        assert_eq!(paint(None, 0), (WHITE, false));
        assert_eq!(paint(Some(&view), 1000), (WHITE, true));
        assert_eq!(paint(Some(&view), 1200), (mix(BACKGROUND, BLACK, 56), true));
        assert_eq!(paint(Some(&view), 1900), (BLACK, false));
        assert_eq!(paint(Some(&view), 60_000), (BLACK, false));
        assert_eq!(paint(None, 61_000), (BLACK, true));
        assert_eq!(paint(None, 61_240), (WHITE, false));
    }

    #[test]
    fn everything_fits_on_the_screen() {
        let mut canvas = Canvas::default();
        canvas.resting(&view());
        let columns: Vec<_> = canvas.pixels()[..720 * 400]
            .iter()
            .enumerate()
            .filter(|(_, pixel)| **pixel != BLACK)
            .map(|(place, _)| place % 720)
            .collect();
        let (left, right) = (columns.iter().min(), columns.iter().max());
        let (left, right) = (*left.unwrap() as i32, *right.unwrap() as i32);
        assert!(
            left > 100 && (left - (719 - right)).abs() < 12,
            "{left} {right}"
        );
    }
}
