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
        let area = Area::new(
            MARGIN - PADDING,
            MAIN.y,
            WIDTH - RIGHT - 20 + PADDING,
            MAIN.h,
        );
        self.save_rows(view, area, 0);
        self.canvas.clip(MAIN);
        self.save_picture(view, PICTURE);
        let place = view.focus.to_string();
        let fresh = self.motion.fresh(Topic::Picture, ("", &place), OTHER);
        self.canvas
            .fill(PICTURE, BACKGROUND, SOLID - seen(0.35, fresh));
        let block = Block {
            width: RIGHT,
            line_height: 22,
            max_lines: 4,
        };
        let at = (PICTURE.x, PICTURE.bottom() + 8);
        let texts = (&*view.note, TEXT, &*view.room);
        self.canvas
            .paragraph_after(at, Style::regular(18, DIM), block, texts);
    }

    /// The picture of the chosen save, or what stands in for it, in the middle of this area.
    pub(super) fn save_picture(&mut self, view: &SavesView, room: Area) {
        let (width, height) = self.picture_size(view, (room.w, room.h));
        let x = room.x + (room.w - width) / 2;
        let y = room.y + (room.h - height) / 2;
        let art = view.picture.clone().map(Art::Save);
        if let Some(picture) = art.as_ref().and_then(|art| self.shelf.get(art)) {
            self.canvas.picture(picture, (x, y), RADIUS, 0);
        } else if art.is_none_or(|art| self.shelf.is_without(&art)) {
            self.no_picture(Area::new(x, y, width, height));
        }
    }

    /// How large that is, with this much room.
    pub(super) fn picture_size(&self, view: &SavesView, (width, height): (i32, i32)) -> (i32, i32) {
        let art = view.picture.clone().map(Art::Save);
        if let Some(picture) = art.and_then(|art| self.shelf.get(&art)) {
            return (picture.width() as i32, picture.height() as i32);
        }
        let shape = (view.shape as i32).max(1);
        let height = (width * 1000 / shape).min(height);
        (height * shape / 1000, height)
    }

    fn no_picture(&mut self, area: Area) {
        self.canvas.rounded(area, RADIUS, FAINT);
        let style = Style::regular(18, DIM);
        let block = Block {
            width: area.w - 24,
            line_height: 22,
            max_lines: 2,
        };
        let text = "No picture was kept with this save";
        self.canvas
            .paragraph((area.x + 12, area.y + 10), style, block, text);
    }

    /// The list, `right` of where it belongs while it slides in or out.
    pub(super) fn save_rows(&mut self, view: &SavesView, area: Area, right: i32) {
        let sizes = view.rows.iter().enumerate().map(|(place, row)| {
            let gap = if place == 0 { 0 } else { ROW_GAP };
            (gap, if row.value.is_empty() { 48 } else { 58 })
        });
        let list = self.list(area, sizes, view.focus);
        let highlight = self.highlight(Part::Rows, (&list, view.rows.len()), view.focus);
        // It counts from where the list belongs, so that it does not trail behind.
        let (highlight, list) = (highlight.moved(right, 0), list.moved(right));
        self.canvas
            .clip(Area::new(0, area.y, area.right() + right + 4, area.h));
        highlight.draw_with(self.canvas, list.seen(), |_| None);
        self.save_texts(view, &list, &highlight);
        list.fade(self.canvas);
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
