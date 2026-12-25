//! The save states of a game, with a picture of each.

use std::time::Duration;

use super::super::area::Area;
use super::super::colour::{BACKGROUND, DIM, FAINT, SOLID, TEXT};
use super::super::motion::{Highlight, Part, Topic, seen};
use super::super::shelf::Art;
use super::super::text::{Block, Style};
use super::super::widgets::{MARGIN, PADDING, RADIUS, ROW_GAP};
use super::list::List;
use super::{MAIN, Tools, WIDTH};
use crate::menu::view::SavesView;

/// The most room for a picture.
pub const PICTURE_SIZE: (usize, usize) = (380, 285);
/// The picture of another save.
const OTHER: Duration = Duration::from_millis(160);
const RIGHT: i32 = PICTURE_SIZE.0 as i32;
const PICTURE: Area = Area::new(
    MARGIN + WIDTH - RIGHT,
    MAIN.y + 4,
    RIGHT,
    PICTURE_SIZE.1 as i32,
);

impl Tools<'_> {
    pub(super) fn saves(&mut self, view: &SavesView) {
        self.save_rows(view);
        let art = view.picture.clone().map(Art::Save);
        let is_missing = art.as_ref().is_none_or(|art| self.shelf.is_without(art));
        let picture = art.and_then(|art| self.shelf.get(&art));
        if let Some(picture) = picture {
            let (width, height) = (picture.width() as i32, picture.height() as i32);
            let x = PICTURE.x + (PICTURE.w - width) / 2;
            let y = PICTURE.y + (PICTURE.h - height) / 2;
            self.canvas.picture(picture, (x, y), RADIUS, 0);
        } else if is_missing {
            self.no_picture(view.shape);
        }
        let place = view.focus.to_string();
        let fresh = self.motion.fresh(Topic::Picture, ("", &place), OTHER);
        self.canvas
            .fill(PICTURE, BACKGROUND, SOLID - seen(0.35, fresh));
        let block = Block {
            width: RIGHT,
            line_height: 22,
            max_lines: 4,
        };
        let mut y = PICTURE.bottom() + 8;
        let note = Style::regular(18, TEXT);
        y += self
            .canvas
            .paragraph((PICTURE.x, y), note, block, &view.note);
        let room = Style::regular(18, DIM);
        self.canvas
            .paragraph((PICTURE.x, y), room, block, &view.room);
    }

    fn no_picture(&mut self, shape: u32) {
        let shape = (shape as i32).max(1);
        let height = (PICTURE.w * 1000 / shape).min(PICTURE.h);
        let width = height * shape / 1000;
        let x = PICTURE.x + (PICTURE.w - width) / 2;
        let y = PICTURE.y + (PICTURE.h - height) / 2;
        self.canvas
            .rounded(Area::new(x, y, width, height), RADIUS, FAINT);
        let style = Style::regular(18, DIM);
        let lines = ["No picture was kept", "with this save"];
        for (line, middle) in lines.iter().zip([-11, 12]) {
            let width = self.canvas.text_width(style, line);
            let x = PICTURE.x + (PICTURE.w - width) / 2;
            self.canvas
                .text((x, PICTURE.middle() + middle), style, line);
        }
    }

    fn save_rows(&mut self, view: &SavesView) {
        let area = Area::new(
            MARGIN - PADDING,
            MAIN.y,
            WIDTH - RIGHT - 20 + PADDING,
            MAIN.h,
        );
        let sizes = view.rows.iter().enumerate().map(|(place, row)| {
            let gap = if place == 0 { 0 } else { ROW_GAP };
            (gap, if row.value.is_empty() { 48 } else { 58 })
        });
        let list = self.list(area, sizes, view.focus);
        let highlight = self.highlight(Part::Rows, (&list, view.rows.len()), view.focus);
        self.canvas
            .clip(Area::new(0, area.y, area.right() + 4, area.h));
        highlight.draw_with(self.canvas, list.seen(), |_| None);
        self.save_texts(view, &list, &highlight);
        list.fade(self.canvas);
        self.canvas.clip(MAIN);
    }

    fn save_texts(&mut self, view: &SavesView, list: &List, highlight: &Highlight) {
        for (place, item) in list.seen() {
            let Some(row) = view.rows.get(place) else {
                continue;
            };
            let colours = highlight.colours(place);
            let (label, value) = (
                Style::regular(20, colours.text),
                Style::regular(18, colours.dim),
            );
            let middle = item.middle() - if row.value.is_empty() { 0 } else { 12 };
            let (x, room) = (item.x + PADDING, item.w - 2 * PADDING);
            self.canvas
                .text_within((x, middle), label, &row.label, room);
            self.canvas
                .text_within((x, middle + 24), value, &row.value, room);
        }
    }
}
