//! A list, such as the settings, with headings and choices.

use super::super::area::Area;
use super::super::colour::{CARD, CHOSEN, DIM, LIT, TAKEN, TEXT, WHITE};
use super::super::text::{Block, Style};
use super::super::widgets::{Focus, MARGIN, RADIUS};
use super::list::List;
use super::{MAIN, Tools, WIDTH};
use crate::menu::view::{Bar, ListRow, Look, RowsView};

const ROW_HEIGHT: i32 = 48;
const GAP: i32 = 6;
const HEADING: i32 = 32;
const NOTE: Block = Block {
    width: WIDTH,
    line_height: 25,
    max_lines: 4,
};

impl Tools<'_> {
    pub(super) fn rows(&mut self, view: &RowsView) {
        let mut top = MAIN.y;
        if let Some(bar) = view.bar {
            self.bar(bar);
            top += 16;
        }
        let area = Area::new(MARGIN, top, WIDTH, MAIN.bottom() - top);
        let style = Style::regular(18, DIM);
        let note = self.canvas.paragraph_height(style, NOTE, &view.note);
        let has_note = usize::from(note > 0);
        let heads = headings(&view.rows);
        let sizes = heads.iter().enumerate().map(|(place, heading)| {
            let gap = if place == 0 { 0 } else { GAP };
            (gap + heading.map_or(0, |_| HEADING), ROW_HEIGHT)
        });
        let sizes = sizes.chain((0..has_note).map(|_| (12, note)));
        // The last row brings the note into view.
        let is_last = view.focus + 1 >= view.rows.len();
        let focus = view.focus + if is_last { has_note } else { 0 };
        let list = List::new(area, sizes, focus, &mut self.scroll.down);
        self.canvas.clip(Area::new(0, top, MAIN.w, area.h));
        for (place, item) in list.seen() {
            if let Some(row) = view.rows.get(place) {
                self.group(heads.get(place).copied().flatten(), item.y);
                self.list_row(row, item, Focus::at(place, view.focus));
            } else {
                let at = (item.x, item.y);
                self.canvas.paragraph(at, style, NOTE, &view.note);
            }
        }
        list.fade(self.canvas);
        self.canvas.clip(MAIN);
    }

    /// The heading above a row, if it starts a group.
    fn group(&mut self, heading: Option<&str>, row_top: i32) {
        let middle = row_top - HEADING / 2 - 1;
        let style = Style::bold(18, DIM);
        self.canvas
            .text((MARGIN, middle), style, heading.unwrap_or_default());
    }

    fn bar(&mut self, bar: Bar) {
        let area = Area::new(MARGIN, MAIN.y, WIDTH, 8);
        self.canvas.rounded(area, 4, CARD);
        let wide = |part: u32| WIDTH * part.min(1000) as i32 / 1000;
        let (done, lit) = (wide(bar.done), wide(bar.done + bar.lit));
        // The whole bar is round, and its parts meet in straight lines.
        self.canvas.clip(Area { w: lit, ..area });
        self.canvas.rounded(area, 4, LIT);
        self.canvas.clip(Area { w: done, ..area });
        self.canvas.rounded(area, 4, TAKEN);
        self.canvas.clip(MAIN);
    }

    fn list_row(&mut self, row: &ListRow, area: Area, focus: Focus) {
        let mut colours = focus.colours();
        let has_focus = focus == Focus::Here;
        let label = match row.look {
            Look::Card => Style::bold(20, colours.text),
            Look::Off => Style::regular(20, if has_focus { colours.text } else { DIM }),
            Look::On => Style::bold(20, if has_focus { colours.text } else { WHITE }),
        };
        if row.look == Look::On && !has_focus {
            colours.card = CHOSEN;
            colours.dim = TEXT;
        }
        if row.look != Look::Off || has_focus {
            self.canvas.rounded(area, RADIUS, colours.card);
        }
        if row.look == Look::On && has_focus {
            self.canvas.ring(area, RADIUS, 3, WHITE);
        }
        let (name, value) = (&row.row.label, &row.row.value);
        self.canvas
            .label_and_value(area, name, value, (label, 20, colours.dim));
    }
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
