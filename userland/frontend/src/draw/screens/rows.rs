//! A list, such as the settings, with headings and choices.

use super::super::area::Area;
use super::super::colour::{BACKGROUND, CARD, CHOSEN, DIM, LIT, SOLID, TAKEN, TEXT, WHITE, tint};
use super::super::motion::{Highlight, MAKE_WAY, Part, Topic, Track, seen};
use super::super::pixel::Pixel;
use super::super::text::{Block, Style};
use super::super::widgets::{MARGIN, PADDING, RADIUS, ROW_GAP, Value};
use super::{MAIN, Tools, WIDTH, rise};
use crate::menu::view::{Bar, ListRow, Look, RowsView};

const ROW_HEIGHT: i32 = 48;
const HEADING: i32 = 34;
const NOTE: Block = Block {
    width: WIDTH,
    line_height: 25,
    max_lines: 4,
};

impl Tools<'_> {
    pub(super) fn rows(&mut self, view: &RowsView) {
        let top = MAIN.y + view.bar.map_or(0, |bar| self.bar(bar));
        let area = Area::new(MARGIN, top, WIDTH, MAIN.bottom() - top).wider(PADDING);
        let style = Style::regular(18, DIM);
        let note = self.canvas.paragraph_height(style, NOTE, &view.note);
        let has_note = usize::from(note > 0);
        let heads = headings(&view.rows);
        let sizes = sizes(&heads).chain((0..has_note).map(|_| (10, note)));
        // The last row brings the note into view.
        let is_last = view.focus + 1 >= view.rows.len();
        let focus = view.focus + has_note * usize::from(is_last);
        let mut list = self.list(area, sizes, focus);
        let arrived = list.make_way(self, view.rows.iter().map(|row| &*row.row.label));
        let highlight = self.highlight(Part::Rows, (&list, view.rows.len()), view.focus);
        self.canvas.clip(Area::new(0, top, MAIN.w, area.h));
        let cards = list.seen().filter(|(place, _)| *place < view.rows.len());
        highlight.draw_with(self.canvas, cards, |place| card(view.rows.get(place)?.look));
        for (place, item) in list.seen() {
            if let Some(row) = view.rows.get(place) {
                self.group(heads.get(place).copied().flatten(), item.y);
                self.list_row((place, row), item, &highlight);
                self.cover(item, arrived.get(place));
            } else {
                let at = (MARGIN, item.y);
                self.canvas.paragraph(at, style, NOTE, &view.note);
            }
        }
        list.fade(self.canvas);
        self.canvas.clip(MAIN);
    }

    /// A row that has just come fades in.
    pub(super) fn cover(&mut self, row: Area, arrived: Option<&f32>) {
        if let Some(far) = arrived.filter(|far| **far < 1.0) {
            let opacity = SOLID - seen(0.0, *far);
            self.canvas.fill(row, BACKGROUND, opacity);
        }
    }

    /// The heading above a row, if it starts a group.
    fn group(&mut self, heading: Option<&str>, row_top: i32) {
        let middle = row_top - 15;
        let style = Style::bold(18, DIM);
        self.canvas
            .text((MARGIN, middle), style, heading.unwrap_or_default());
    }

    /// Gives the height it takes.
    fn bar(&mut self, bar: Bar) -> i32 {
        let area = Area::new(MARGIN, MAIN.y, WIDTH, 8);
        self.canvas.rounded(area, 4, CARD);
        let wide = |part: u32| WIDTH * part.min(1000) as i32 / 1000;
        let ends = [wide(bar.done), wide(bar.done + bar.lit), 0, 0];
        let [done, lit, ..] = self.motion.glide(Track::Bar, ends, MAKE_WAY);
        // The whole bar is round, and its parts meet in straight lines.
        self.canvas.clip(Area { w: lit, ..area });
        self.canvas.rounded(area, 4, LIT);
        self.canvas.clip(Area { w: done, ..area });
        self.canvas.rounded(area, 4, TAKEN);
        self.canvas.clip(MAIN);
        16
    }

    fn list_row(&mut self, (place, row): (usize, &ListRow), area: Area, highlight: &Highlight) {
        let has_focus = highlight.is_at(place);
        let (label, dim) = match row.look {
            Look::Plain => (Style::bold(20, highlight.ink(place, TEXT)), DIM),
            Look::Off => (Style::regular(20, highlight.ink(place, DIM)), DIM),
            Look::On => (Style::bold(20, highlight.ink(place, WHITE)), TEXT),
        };
        if row.look == Look::On && has_focus {
            self.canvas.ring(area, RADIUS, 3, WHITE);
        }
        let (name, value) = (&row.row.label, &row.row.value);
        let fresh = self.motion.words(Topic::Value(place), (name, value));
        let under = if has_focus {
            highlight.colour
        } else {
            card(row.look).unwrap_or(BACKGROUND)
        };
        let value = Value {
            text: value,
            size: 20,
            colour: tint(under, highlight.ink(place, dim), fresh),
            below: rise(fresh),
        };
        self.canvas.label_and_value(area, name, label, &value);
    }
}

fn card(look: Look) -> Option<Pixel> {
    match look {
        Look::Plain | Look::Off => None,
        Look::On => Some(CHOSEN),
    }
}

/// The space above each row, and its height.
fn sizes(heads: &[Option<&str>]) -> impl Iterator<Item = (i32, i32)> {
    heads.iter().enumerate().map(|(place, heading)| {
        let gap = if place == 0 { 0 } else { ROW_GAP };
        (gap + heading.map_or(0, |_| HEADING), ROW_HEIGHT)
    })
}

/// The heading above each row, where a new group starts.
fn headings(rows: &[ListRow]) -> Vec<Option<&'static str>> {
    let mut last = "";
    let rows = rows.iter().map(|row| {
        let is_new = row.group != last && !row.group.is_empty();
        last = row.group;
        is_new.then_some(row.group)
    });
    rows.collect()
}
