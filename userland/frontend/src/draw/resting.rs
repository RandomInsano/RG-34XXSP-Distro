//! The resting screen: the time over what was on the screen, which has gone dark, with the battery and what is being
//! unpacked below. The menus and a paused game slowly go over to it, and are back at once.

use std::time::Duration;

use super::area::{Area, SCREEN};
use super::canvas::Canvas;
use super::colour::{
    BAR, BAR_TEXT, BUTTON, LIT, Opacity, SOLID, TEXT, WARNING, colour, mix, share,
};
use super::motion::{Motion, Pace};
use super::pixel::Pixel;
use super::text::Style;
use super::widgets::{BAR_HEIGHT, BATTERY_LOW, MARGIN};
use crate::idle::{RestJob, RestView};

const BLACK: Pixel = colour(0);
/// How dark the last screen gets.
const DARKNESS: Opacity = 179;
const TIME: Style = Style::bold(104, TEXT);
const HALF: Style = Style::regular(32, BAR_TEXT);
/// The digits of the time stand a little closer than usual.
const CLOSER: i32 = 2;
const HALF_GAP: i32 = 12;
/// The most room for what is being unpacked, up to the battery.
const JOB_WIDTH: i32 = SCREEN.w - MARGIN - 134;
const JOB_GAP: i32 = 14;
/// The bar that shows how far that is.
const JOB_BAR: (i32, i32) = (110, 8);
const PERCENT_WIDTH: i32 = 42;

/// How long the resting screen takes to come, and to go.
const RESTS: Duration = Duration::from_millis(900);
const WAKES: Duration = Duration::from_millis(200);

impl Canvas {
    /// Draws the resting screen over what is there.
    pub fn resting(&mut self, view: &RestView) {
        self.unclip();
        let digits: Vec<_> = view.time.chars().map(String::from).collect();
        let widths = digits
            .iter()
            .map(|digit| self.text_width(TIME, digit) - CLOSER);
        let time: i32 = widths.sum();
        let mut x = (SCREEN.w - time - HALF_GAP - self.text_width(HALF, view.half)) / 2;
        let middle = SCREEN.h / 2;
        for digit in &digits {
            x += self.text((x, middle), TIME, digit) - CLOSER;
        }
        // Both stand on the same line.
        let below = (f32::from(TIME.size - HALF.size) * 0.357).round() as i32;
        self.text((x + HALF_GAP, middle + below), HALF, view.half);
        let under = darkened(BAR);
        if let Some(level) = view.battery {
            let colour = if level > BATTERY_LOW {
                BAR_TEXT
            } else {
                WARNING
            };
            self.battery_in(level, (colour, under));
        }
        if let Some(job) = &view.job {
            self.job(job);
        }
    }

    /// What is being unpacked, where the buttons are explained otherwise.
    fn job(&mut self, job: &RestJob) {
        let middle = SCREEN.h - BAR_HEIGHT / 2;
        let (text, colour, percent) = match job {
            RestJob::Underway(text, percent) => (text, BAR_TEXT, Some(*percent)),
            RestJob::Ready(text) => (text, LIT, None),
            RestJob::Failed(text) => (text, WARNING, None),
        };
        let style = Style::regular(18, colour);
        let (width, height) = JOB_BAR;
        let after = percent.map_or(0, |_| width + PERCENT_WIDTH + 2 * JOB_GAP);
        let mut x = MARGIN;
        x += self.text_within((x, middle), style, text, JOB_WIDTH - after) + JOB_GAP;
        let Some(percent) = percent else { return };
        let bar = Area::new(x, middle - height / 2, width, height);
        self.rounded(bar, height / 2, BUTTON);
        let done = width * i32::from(percent.min(100)) / 100;
        self.clip(Area { w: done, ..bar });
        self.rounded(bar, height / 2, LIT);
        self.unclip();
        let place = (bar.right() + JOB_GAP, middle);
        self.text(place, style, &format!("{percent}%"));
    }
}

const fn darkened(pixel: Pixel) -> Pixel {
    mix(pixel, BLACK, share(DARKNESS))
}

/// Goes from the menus or a game to the resting screen, and back.
#[derive(Default)]
pub struct Curtain {
    motion: Motion,
    is_resting: bool,
    old: Option<(Vec<Pixel>, Duration)>,
    /// What was on the screen before it rests, without the buttons it explained, and dark.
    below: Vec<Pixel>,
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
            self.below = Vec::new();
            if view.is_some() {
                self.lie_on(canvas);
            }
        }
        if let Some(view) = view {
            canvas.pixels_mut().copy_from_slice(&self.below);
            canvas.resting(view);
        }
    }

    /// From now on the resting screen lies on this picture.
    pub fn lie_on(&mut self, canvas: &mut Canvas) {
        canvas.unclip();
        let bar = Area::new(0, SCREEN.h - BAR_HEIGHT, SCREEN.w, BAR_HEIGHT);
        canvas.fill(bar, BAR, SOLID);
        self.below = canvas.pixels().iter().copied().map(darkened).collect();
    }

    /// Whether the resting screen is there, or on its way.
    #[must_use]
    pub const fn is_resting(&self) -> bool {
        self.is_resting
    }

    /// Comes after painting. When there is more to see soon, gives the time for that.
    pub fn finish(&mut self, canvas: &mut Canvas) -> Option<Duration> {
        let (old, since) = self.old.take()?;
        let takes = if self.is_resting { RESTS } else { WAKES };
        let come = (self.motion.since(since, takes) * 256.0) as u32;
        for (new, old) in canvas.pixels_mut().iter_mut().zip(&old) {
            *new = mix(*old, *new, come);
        }
        let due = self.motion.due();
        self.old = due.map(|_| (old, since));
        due
    }

    /// Something else was on the screen, such as nothing at all.
    pub fn lift(&mut self) {
        (self.is_resting, self.old) = (false, None);
        self.below = Vec::new();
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
            battery: Some(100),
            job: None,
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
        let half = mix(WHITE, darkened(WHITE), 128);
        assert_eq!(paint(None, 0), (WHITE, false));
        assert_eq!(paint(Some(&view), 1000), (WHITE, true));
        assert_eq!(paint(Some(&view), 1450), (half, true));
        assert_eq!(paint(Some(&view), 1900), (darkened(WHITE), false));
        assert_eq!(paint(Some(&view), 60_000), (darkened(WHITE), false));
        assert_eq!(paint(None, 61_000), (darkened(WHITE), true));
        assert_eq!(paint(None, 61_200), (WHITE, false));
    }

    /// The columns of the rows from `top` that have something in them: the first and the last.
    fn columns(canvas: &Canvas, top: usize, height: usize) -> (i32, i32) {
        let pixels = &canvas.pixels()[720 * top..720 * (top + height)];
        let places = pixels.iter().enumerate();
        let places = places.filter(|(_, pixel)| **pixel != BLACK);
        let columns: Vec<_> = places.map(|(place, _)| (place % 720) as i32).collect();
        (
            *columns.iter().min().unwrap(),
            *columns.iter().max().unwrap(),
        )
    }

    #[test]
    fn everything_fits_on_the_screen() {
        let mut canvas = Canvas::default();
        let text =
            "Unpacking a game with a name that does not fit in the room it has there".to_owned();
        canvas.pixels_mut().fill(BLACK);
        canvas.resting(&RestView {
            job: Some(RestJob::Underway(text, 99)),
            battery: None,
            ..view()
        });
        let (left, right) = columns(&canvas, 0, 400);
        assert!(
            left > 100 && (left - (719 - right)).abs() < 12,
            "{left} {right}"
        );
        let (left, right) = columns(&canvas, 434, 46);
        assert!(
            left >= MARGIN && right <= MARGIN + JOB_WIDTH,
            "{left} {right}"
        );
    }
}
