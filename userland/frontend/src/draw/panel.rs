//! Panels that slide in over a screen or a game: the menu of a paused game from the left, and the power menu from the
//! right, where its button is.

use std::time::Duration;

use super::area::{Area, SCREEN};
use super::canvas::Canvas;
use super::colour::{BACKGROUND, CARD, DIM, Opacity, SOLID, TEXT, WARNING, colour, tint};
use super::motion::{CHANGE, Curve, Motion, Pace, Part, Topic, Track};
use super::pixel::Pixel;
use super::text::{Block, Style};
use super::widgets::{BAR_HEIGHT, MARGIN, PADDING, ROW_GAP, Value};
use crate::power::PowerView;

const WIDTH: i32 = 330;
/// The bar at the bottom stays.
const HEIGHT: i32 = SCREEN.h - BAR_HEIGHT;
const ROW_HEIGHT: i32 = 48;
/// From one row to the next.
const STEP: i32 = ROW_HEIGHT + ROW_GAP;
const SCRIM: Pixel = colour(0x05_06_08);
const SCRIM_OPACITY: Opacity = 153;
const COMES: (Duration, Curve) = (Duration::from_millis(200), Curve::Swift);
const GOES: (Duration, Curve) = (Duration::from_millis(160), Curve::In);

/// A panel on its way in or out.
#[derive(Debug, Default)]
struct Drawer {
    motion: Motion,
    is_open: bool,
}

/// Whether a panel should be there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Goal {
    In,
    Out,
}

impl Drawer {
    fn new(pace: Pace) -> Self {
        let motion = Motion::new(pace);
        Self {
            motion,
            is_open: false,
        }
    }

    /// How many of its pixels can be seen now.
    fn seen(&mut self, goal: Goal, now: Duration) -> i32 {
        self.motion.begin(now);
        let before = if self.is_open { WIDTH } else { 0 };
        let pace = if self.is_open { COMES } else { GOES };
        if self.motion.slide(Track::Panel, before, pace) == 0 && goal == Goal::In {
            self.motion.forget();
            self.motion.slide(Track::Panel, 0, COMES);
        }
        self.is_open = goal == Goal::In;
        match goal {
            Goal::In => self.motion.slide(Track::Panel, WIDTH, COMES),
            Goal::Out => self.motion.slide(Track::Panel, 0, GOES),
        }
    }
}

/// Draws rows below each other. `at` is the corner and the width of the first one's text.
fn rows(
    canvas: &mut Canvas,
    motion: &mut Motion,
    at: (i32, i32, i32),
    rows: &[(&str, String)],
    focus: usize,
) {
    let (x, top, width) = at;
    let area = |place: usize| {
        let (x, width) = (x - PADDING, width + 2 * PADDING);
        Area::new(x, top + place as i32 * STEP, width, ROW_HEIGHT)
    };
    // The highlight goes with the panel.
    let resting = Area {
        x: -PADDING,
        ..area(focus)
    };
    let highlight = motion.highlight((Part::Rows, focus), resting);
    let highlight = highlight.moved(x, 0);
    let cards = (0..rows.len()).map(|place| (place, area(place)));
    highlight.draw_with(canvas, cards, |_| None);
    for (place, (label, value)) in rows.iter().enumerate() {
        let colours = highlight.colours(place);
        let fresh = motion.words(Topic::Value(place), (label, value));
        let value = Value {
            text: value,
            size: 20,
            colour: tint(colours.card, colours.dim, fresh),
            below: ((1.0 - fresh) * 6.0).round() as i32,
        };
        let label_style = Style::bold(20, colours.text);
        canvas.label_and_value(area(place), label, label_style, &value);
    }
}

/// What a paused game shows.
#[derive(Clone, Debug)]
pub struct PauseView {
    /// The name of the game.
    pub game: String,
    /// What suddenly is not connected any more, if the game was paused because of that.
    pub lost: Option<String>,
    /// What can be chosen, with values.
    pub rows: Vec<(&'static str, String)>,
    /// The row the buttons act on.
    pub focus: usize,
}

/// The menu of a paused game.
#[derive(Debug, Default)]
pub struct PausePanel {
    drawer: Drawer,
    last: Option<PauseView>,
}

impl PausePanel {
    /// It is not there yet.
    #[must_use]
    pub fn new(pace: Pace) -> Self {
        let drawer = Drawer::new(pace);
        Self { drawer, last: None }
    }

    /// Whether any of it may be on the screen.
    #[must_use]
    pub const fn is_there(&self) -> bool {
        self.last.is_some()
    }

    /// A button was pressed.
    pub const fn touch(&mut self, now: Duration) {
        self.drawer.motion.touch(now);
    }

    /// When it has to be drawn again.
    #[must_use]
    pub const fn due(&self) -> Option<Duration> {
        self.drawer.motion.due()
    }

    /// Draws it on its way in, or out if there is nothing to show any more.
    pub fn draw(&mut self, canvas: &mut Canvas, view: Option<PauseView>, now: Duration) {
        let goal = if view.is_some() { Goal::In } else { Goal::Out };
        self.last = view.or(self.last.take());
        let seen = self.drawer.seen(goal, now);
        let Some(view) = self.last.as_ref().filter(|_| seen > 0 || goal == Goal::In) else {
            self.last = None;
            return;
        };
        let x = seen - WIDTH;
        canvas.unclip();
        canvas.fill(Area::new(x, 0, WIDTH, SCREEN.h), BACKGROUND, SOLID);
        let width = WIDTH - 2 * MARGIN;
        let x = x + MARGIN;
        canvas.text_within((x, 36), Style::bold(26, TEXT), "Paused", width);
        let below = view.lost.as_ref().map_or_else(
            || (view.game.clone(), DIM),
            |lost| (format!("{lost} disconnected"), WARNING),
        );
        canvas.text_within((x, 64), Style::regular(18, below.1), &below.0, width);
        let motion = &mut self.drawer.motion;
        rows(canvas, motion, (x, 90, width), &view.rows, view.focus);
    }
}

/// The power menu.
#[derive(Debug, Default)]
pub struct PowerPanel {
    drawer: Drawer,
    last: Option<PowerView>,
}

impl PowerPanel {
    /// It is not there yet.
    #[must_use]
    pub fn new(pace: Pace) -> Self {
        let drawer = Drawer::new(pace);
        Self { drawer, last: None }
    }

    /// Whether any of it may be on the screen.
    #[must_use]
    pub const fn is_there(&self) -> bool {
        self.last.is_some()
    }

    /// A button was pressed.
    pub const fn touch(&mut self, now: Duration) {
        self.drawer.motion.touch(now);
    }

    /// When it has to be drawn again.
    #[must_use]
    pub const fn due(&self) -> Option<Duration> {
        self.drawer.motion.due()
    }

    /// Draws it on its way in, or out if there is nothing to show any more.
    pub fn draw(&mut self, canvas: &mut Canvas, view: Option<PowerView>, now: Duration) {
        let goal = if view.is_some() { Goal::In } else { Goal::Out };
        self.last = view.or(self.last.take());
        let seen = self.drawer.seen(goal, now);
        let Some(view) = self.last.as_ref().filter(|_| seen > 0 || goal == Goal::In) else {
            self.last = None;
            return;
        };
        let x = SCREEN.w - seen;
        canvas.unclip();
        let opacity = i32::from(SCRIM_OPACITY) * seen / WIDTH;
        canvas.fill(Area::new(0, 0, x, HEIGHT), SCRIM, opacity as Opacity);
        canvas.fill(Area::new(x, 0, WIDTH, HEIGHT), BACKGROUND, SOLID);
        canvas.fill(Area::new(x, 0, 1, HEIGHT), CARD, SOLID);
        let (x, width) = (x + 1 + MARGIN, WIDTH - 1 - 2 * MARGIN);
        canvas.text((x, 35), Style::bold(26, TEXT), "Power");
        let motion = &mut self.drawer.motion;
        let labels = view.rows.map(|label| (label, String::new()));
        rows(canvas, motion, (x, 63, width), &labels, view.focus);
        let focus = view.focus.to_string();
        let fresh = motion.fresh(Topic::About, ("", &focus), CHANGE);
        let block = Block {
            width,
            line_height: 25,
            max_lines: 7,
        };
        let style = Style::regular(18, tint(BACKGROUND, DIM, fresh));
        let y = 227 + ((1.0 - fresh) * 6.0).round() as i32;
        canvas.paragraph((x, y), style, block, &view.about);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::{PowerMenu, Situation};

    #[test]
    fn a_panel_slides_in_and_out_and_then_is_gone() {
        let view = PowerMenu::default().view(Situation::default());
        let mut panel = PowerPanel::new(Pace::Moving);
        let mut canvas = Canvas::default();
        let mut width_at = |time, view| {
            canvas.fill(SCREEN, SCRIM, SOLID);
            let now = Duration::from_millis(time);
            panel.draw(&mut canvas, view, now);
            let row = &canvas.pixels()[..SCREEN.w as usize];
            let seen = row.iter().filter(|pixel| **pixel != SCRIM).count();
            // The highlight breathes more slowly than anything else moves.
            let moves = panel.due().is_some_and(|due| due <= now);
            (seen, moves, panel.is_there())
        };
        assert_eq!(width_at(1000, None), (0, false, false));
        assert_eq!(width_at(2000, Some(view.clone())), (0, true, true));
        let (part, ..) = width_at(2050, Some(view.clone()));
        assert!((100..330).contains(&part), "{part}");
        assert_eq!(width_at(2200, Some(view)), (330, false, true));
        assert_eq!(width_at(3000, None), (330, true, true));
        assert_eq!(width_at(3160, None), (0, false, false));
    }
}
