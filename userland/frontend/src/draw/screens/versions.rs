//! The versions of a game, by kind, with what the tags in a name mean.

use std::time::Duration;

use super::super::area::Area;
use super::super::colour::{BACKGROUND, CARD, DIM, LIT, SOLID, TEXT, WHITE};
use super::super::motion::{FILL, Highlight, Part, Topic, Track, seen};
use super::super::text::{Block, Style};
use super::super::widgets::{MARGIN, PADDING, ROW_GAP, Value};
use super::list::List;
use super::{MAIN, Tools, WIDTH};
use crate::menu::view::VersionsView;

const NOTES_WIDTH: i32 = 262;
const LIST_TOP: i32 = MAIN.y + 6 + 50 + 4;
const LIST_HEIGHT: i32 = MAIN.y + MAIN.h - LIST_TOP;
const LINE: i32 = 23;
const NOTE_GAP: i32 = 10;

/// Another kind of version, or the notes of another one.
const OTHER: Duration = Duration::from_millis(160);

/// Notes that do not fit move by themselves: they wait, move, wait and start again.
const STEP: Duration = Duration::from_millis(100);
const STEP_PIXELS: u128 = 2;
const WAIT_STEPS: u128 = 20;

/// How far notes have moved, of `more` pixels, and how long until they move on.
fn moved(more: i32, since: Duration) -> (i32, Duration) {
    let moving = u128::from(more.unsigned_abs()).div_ceil(STEP_PIXELS);
    let step = since.as_millis() / STEP.as_millis() % (2 * WAIT_STEPS + moving);
    let steps = step.saturating_sub(WAIT_STEPS);
    let wait = if step < WAIT_STEPS {
        WAIT_STEPS - step
    } else if steps >= moving {
        2 * WAIT_STEPS + moving - step
    } else {
        1
    };
    let far = i32::try_from(steps * STEP_PIXELS).unwrap_or(more);
    (far.min(more), STEP * wait as u32)
}

const NOTE: Block = Block {
    width: NOTES_WIDTH,
    line_height: LINE,
    max_lines: 9,
};

impl Tools<'_> {
    /// Gives the time until something moves.
    pub(super) fn versions(&mut self, view: &VersionsView, since: Duration) -> Option<Duration> {
        let bar = Area::new(MARGIN, MAIN.y, WIDTH, 6);
        self.canvas.rounded(bar, 3, CARD);
        let done = WIDTH * i32::from(view.percent.min(100)) / 100;
        let done = self.motion.slide(Track::Bar, done, FILL);
        self.canvas.rounded(Area { w: done, ..bar }, 3, LIT);
        self.tabs(view);
        self.version_rows(view);
        self.notes(&view.notes, since)
    }

    fn tabs(&mut self, view: &VersionsView) {
        let top = MAIN.y + 12;
        let mut x = MARGIN;
        for (place, tab) in view.tabs.iter().enumerate() {
            let colour = if place == view.tab { WHITE } else { DIM };
            let style = Style::regular(18, colour);
            let width = self.canvas.text((x + 12, top + 21), style, tab) + 24;
            if place == view.tab {
                self.canvas
                    .fill(Area::new(x, top + 41, width, 3), LIT, SOLID);
            }
            x += width;
        }
    }

    fn version_rows(&mut self, view: &VersionsView) {
        let tab = view.tab.to_string();
        let fresh = self.motion.fresh(Topic::Tab, ("", &tab), OTHER);
        let below = (8.0 * (1.0 - fresh)).round() as i32;
        let width = WIDTH - NOTES_WIDTH - 20 + PADDING;
        let area = Area::new(MARGIN - PADDING, LIST_TOP + below, width, LIST_HEIGHT);
        let hidden = if view.hidden.is_empty() { 0 } else { 1 };
        let gap = |place| if place == 0 { 0 } else { ROW_GAP };
        let rows = (0..view.total).map(|place| (gap(place), 50));
        let sizes = rows.chain((0..hidden).map(|_| (6, LINE)));
        // The last version brings the line about hidden ones into view.
        let is_last = view.focus + 1 == view.total;
        let more = if is_last { hidden } else { 0 };
        let list = self.list(area, sizes, view.focus + more);
        let highlight = self.highlight(Part::Rows, (&list, view.total), view.focus);
        let clip = Area::new(0, LIST_TOP, area.right() + 4, LIST_HEIGHT);
        self.canvas.clip(clip);
        let cards = list.seen().filter(|(place, _)| *place < view.total);
        highlight.draw_with(self.canvas, cards, |_| None);
        self.version_texts(view, &list, &highlight);
        list.fade(self.canvas);
        self.canvas.fill(clip, BACKGROUND, SOLID - seen(0.0, fresh));
        self.canvas.clip(MAIN);
    }

    fn version_texts(&mut self, view: &VersionsView, list: &List, highlight: &Highlight) {
        for (place, item) in list.seen() {
            if place == view.total {
                let style = Style::regular(18, DIM);
                let at = (MARGIN, item.middle());
                let room = item.w - PADDING;
                self.canvas.text_within(at, style, &view.hidden, room);
                continue;
            }
            let near = place.checked_sub(view.first);
            let Some(row) = near.and_then(|place| view.rows.get(place)) else {
                continue;
            };
            let colours = highlight.colours(place);
            let label = Style::regular(20, colours.text);
            let value = Value::new(&row.value, 18, colours.dim);
            self.canvas.label_and_value(item, &row.label, label, &value);
        }
    }

    fn notes(&mut self, notes: &[(String, String)], since: Duration) -> Option<Duration> {
        let x = MARGIN + WIDTH - NOTES_WIDTH;
        let area = Area::new(x, LIST_TOP + 4, NOTES_WIDTH, LIST_HEIGHT - 14);
        let (tag_style, style) = (Style::bold(18, LIT), Style::regular(18, TEXT));
        let mut height = 0;
        for (_, text) in notes {
            height += LINE + self.canvas.paragraph_height(style, NOTE, text) + NOTE_GAP;
        }
        let more = height - NOTE_GAP - area.h;
        let wait = (more > 0).then(|| moved(more, since));
        let far = wait.map_or(0, |(far, _)| far);
        self.canvas.clip(area);
        let mut y = area.y - far;
        for (tag, text) in notes {
            self.canvas
                .text_within((x, y + LINE / 2), tag_style, tag, NOTES_WIDTH);
            y += LINE;
            y += self.canvas.paragraph((x, y), style, NOTE, text) + NOTE_GAP;
        }
        self.canvas.fade_edges(area, far, height - NOTE_GAP);
        let tags: String = notes.iter().map(|(tag, _)| &**tag).collect();
        let fresh = self.motion.fresh(Topic::Notes, ("", &tags), OTHER);
        self.canvas
            .fill(area, BACKGROUND, SOLID - seen(0.35, fresh));
        self.canvas.clip(MAIN);
        wait.map(|(_, wait)| wait)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_wait_at_the_start_and_at_the_end() {
        let at = |steps: u32| moved(100, STEP * steps);
        assert_eq!(at(0), (0, STEP * 20));
        assert_eq!(at(15), (0, STEP * 5));
        assert_eq!(at(21), (2, STEP));
        assert_eq!(at(70), (100, STEP * 20));
        assert_eq!(at(89), (100, STEP));
        assert_eq!(at(90), (0, STEP * 20));
    }
}
