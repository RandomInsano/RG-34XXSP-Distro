//! One game: its box art, how things are, and what can be done.

use std::time::Duration;

use super::super::area::Area;
use super::super::colour::{BACKGROUND, CARD, DIM, LIT, SOLID, TEXT, WARNING, tint};
use super::super::marks::{Mark, SIZE};
use super::super::motion::{Curve, FILL, Part, Topic, Track, seen};
use super::super::text::{Block, Style};
use super::super::widgets::{Colours, MARGIN, PADDING, ROW_GAP, Value};
use super::tile::SIDE;
use super::{MAIN, Tools, WIDTH, rise};
use crate::copies::Finding;
use crate::menu::view::{CopyView, GameView, Progress, Row};

const LEFT: i32 = MARGIN + SIDE + 24;
const COLUMN: i32 = WIDTH - SIDE - 24;
const GAP: i32 = 12;
const ROW_HEIGHT: i32 = 48;
/// Something that was not there before.
const APPEARS: Duration = Duration::from_millis(260);
/// What can be done makes way for what stands above it.
const MAKES_WAY: (Duration, Curve) = (Duration::from_millis(220), Curve::Swift);
/// From an hourglass to a question mark and back.
const WONDERS: Duration = Duration::from_millis(3200);
const SMALL: Block = Block {
    width: COLUMN,
    line_height: 23,
    max_lines: 3,
};

const TITLE: Block = Block {
    width: COLUMN,
    line_height: 32,
    max_lines: 2,
};

impl Tools<'_> {
    pub(super) fn game(&mut self, view: &GameView) {
        let top = MAIN.y + 4;
        // Its name is beside it.
        self.tile(&view.tile, (MARGIN, top), 0);
        self.traces.chosen = Some((view.tile.clone(), (MARGIN, top)));
        let (small, dim) = (Style::regular(18, TEXT), Style::regular(18, DIM));
        let canvas = &mut *self.canvas;
        let mut y = top;
        y += canvas.paragraph((LEFT, y), Style::bold(28, TEXT), TITLE, &view.tile.title);
        y += canvas.paragraph((LEFT, y + 4), dim, SMALL, &view.version) + 4;
        y = self.copy(view, y) + GAP;
        let canvas = &mut *self.canvas;
        let above = y;
        if let Some((what, help)) = &view.problem {
            y += canvas.paragraph((LEFT, y), small.with_colour(WARNING), SMALL, what);
            y += canvas.paragraph((LEFT, y), dim, SMALL, help) + GAP;
        }
        if let Some(progress) = &view.progress {
            self.progress(progress, y);
            y += 28 + 6 + 12 + GAP;
        }
        let shift = self.news(view, Area::new(LEFT - 16, above, COLUMN + 32, y - above));
        let room = self.canvas.paragraph_height(dim, SMALL, &view.room);
        let space = MAIN.bottom() - 6 - y - if room > 0 { room + GAP } else { 0 };
        let count = (view.rows.len() as i32).max(1);
        let pitch = ((space + ROW_GAP) / count).min(ROW_HEIGHT + ROW_GAP);
        self.actions(view, (shift, y), pitch);
        y += pitch * count;
        self.canvas
            .paragraph((LEFT, y + GAP - ROW_GAP), dim, SMALL, &view.room);
    }

    /// Says whether the game is a known copy, after the version or below it. Gives where that ends.
    fn copy(&mut self, view: &GameView, y: i32) -> i32 {
        let fresh = self.copy_changed(view);
        let Some(copy) = view.copy else { return y };
        let colour = if copy == CopyView::Is(Finding::Bad) {
            WARNING
        } else {
            DIM
        };
        let style = Style::regular(18, colour);
        let is_plain = matches!(copy, CopyView::Is(Finding::Bad | Finding::Unknown));
        let has_mark = view.progress.is_none() && !is_plain;
        let before = if has_mark { SIZE + 6 } else { 0 };
        let version = self.canvas.text_width(style, &view.version) + 12;
        // Its place does not change with the percentage.
        let words = self.canvas.text_width(style, &copy.at_its_widest().text());
        let is_same_line = version + before + words <= COLUMN;
        let (x, y) = if is_same_line {
            (LEFT + version, y)
        } else {
            (LEFT, y + SMALL.line_height)
        };
        let middle = y - SMALL.line_height / 2 - 1;
        if has_mark {
            self.copy_mark(copy, (x, middle - SIZE / 2), fresh);
        }
        self.canvas.text((x + before, middle), style, &copy.text());
        y
    }

    /// How long ago that was something else. The percentage counts up without a stir.
    fn copy_changed(&mut self, view: &GameView) -> f32 {
        let shown = view.copy.map(CopyView::at_its_widest);
        let shown = shown.map(|copy| (copy, view.progress.is_none()));
        let context = format!("{} {}", view.tile.game, view.version);
        self.motion
            .fresh(Topic::Copy, (&context, &format!("{shown:?}")), APPEARS)
    }

    /// An hourglass fades to a question mark and back while the game is read.
    fn copy_mark(&mut self, copy: CopyView, at: (i32, i32), fresh: f32) {
        if let CopyView::Is(_) = copy {
            return self.canvas.mark(Mark::Tick, at, (DIM, seen(0.0, fresh)));
        }
        let turn = if self.motion.moves() {
            self.motion.wake(Duration::from_millis(33));
            (self.motion.now().as_secs_f32() / WONDERS.as_secs_f32()).fract()
        } else {
            0.0
        };
        let asks = ((turn - 0.38) / 0.12).clamp(0.0, 1.0) - ((turn - 0.88) / 0.12).max(0.0);
        let canvas = &mut *self.canvas;
        canvas.mark(Mark::Question, at, (DIM, seen(0.0, asks)));
        canvas.mark(Mark::Hourglass, at, (DIM, seen(0.0, 1.0 - asks)));
    }

    fn progress(&mut self, progress: &Progress, y: i32) {
        let row = Area::new(LEFT - PADDING, y, COLUMN + 2 * PADDING, 28);
        let style = Style::regular(20, TEXT);
        self.canvas.label_and_value(
            row,
            &progress.what,
            style,
            &Value::new(&progress.left, 20, TEXT),
        );
        let bar = Area::new(LEFT, y + 34, COLUMN, 12);
        self.canvas.rounded(bar, 6, CARD);
        let done = COLUMN * i32::from(progress.percent.min(100)) / 100;
        // A round end needs some length.
        let done = if done > 0 { done.max(12) } else { 0 };
        let done = self.motion.slide(Track::Bar, done, FILL);
        self.canvas.rounded(Area { w: done, ..bar }, 6, LIT);
    }

    /// Shows what has just happened: a problem or the progress fades in, a problem shakes the row with the highlight, and
    /// a game that is ready makes it brighten. Gives how far to the side that row is.
    fn news(&mut self, view: &GameView, area: Area) -> i32 {
        let mut fresh = 1.0_f32;
        let is = |there: bool| if there { "yes" } else { "no" };
        for (topic, there) in [
            (Topic::Problem, view.problem.is_some()),
            (Topic::Progress, view.progress.is_some()),
        ] {
            fresh = fresh.min(self.motion.fresh(topic, ("", is(there)), APPEARS));
        }
        self.canvas.fill(area, BACKGROUND, SOLID - seen(0.0, fresh));
        let last = self.motion.changed(Topic::Ready);
        self.motion
            .fresh(Topic::Ready, ("", is(view.is_ready)), APPEARS);
        if view.is_ready && self.motion.changed(Topic::Ready) != last {
            self.motion.flash();
        }
        let failed = self.motion.changed(Topic::Problem);
        let failed = failed.filter(|_| view.problem.is_some());
        failed.map_or(0, |since| self.motion.shake(since))
    }

    /// The rows are `pitch` apart, and lower if they would not all fit. The one with the highlight is `shift` pixels to
    /// the side.
    fn actions(&mut self, view: &GameView, (shift, top): (i32, i32), pitch: i32) {
        let top = self.motion.slide(Track::Actions, top, MAKES_WAY);
        let area = |place: usize| {
            let x = LEFT + if place == view.focus { shift } else { 0 };
            let x = x - PADDING;
            Area::new(
                x,
                place as i32 * pitch,
                COLUMN + 2 * PADDING,
                pitch - ROW_GAP,
            )
        };
        let resting = Area {
            x: LEFT - PADDING,
            ..area(view.focus)
        };
        let highlight = self.motion.highlight((Part::Rows, view.focus), resting);
        let highlight = highlight.moved(shift, top);
        let area = |place| {
            let area = area(place);
            Area {
                y: top + area.y,
                ..area
            }
        };
        let cards = (0..view.rows.len()).map(|place| (place, area(place)));
        highlight.draw_with(self.canvas, cards, |_| None);
        for (place, row) in view.rows.iter().enumerate() {
            self.action((place, row), area(place), highlight.colours(place));
        }
    }

    fn action(&mut self, (place, row): (usize, &Row), area: Area, colours: Colours) {
        let topic = Topic::Value(place);
        let fresh = self.motion.words(topic, ("", &row.value));
        let value = Value {
            text: &row.value,
            size: 20,
            colour: tint(colours.card, colours.dim, fresh),
            below: rise(fresh),
        };
        let changed = self.motion.words(Topic::Label(place), ("", &row.label));
        let label = Style::bold(20, tint(colours.card, colours.text, changed));
        self.canvas.label_and_value(area, &row.label, label, &value);
    }
}
