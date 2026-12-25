//! Search: keys on the left, the games found on the right.

use super::super::area::Area;
use super::super::colour::{BAR, DIM, FAINT, LIT, SOLID, TEXT, WHITE};
use super::super::text::{Block, Style};
use super::super::widgets::{Focus, MARGIN, RADIUS};
use super::list::List;
use super::{MAIN, Tools, WIDTH};
use crate::menu::SEARCH_KEYS;
use crate::menu::view::{Row, SearchFocus, SearchView};

const LEFT: i32 = 306;
const FIELD: Area = Area::new(MARGIN, MAIN.y + 2, LEFT, 46);
const KEY_HEIGHT: i32 = 41;
const KEY_GAP: i32 = 6;
const KEYS_TOP: i32 = FIELD.y + FIELD.h + 8;
const RIGHT: i32 = WIDTH - LEFT - 20;

/// The room for a game's name.
const NAME: Block = Block {
    width: RIGHT - 28,
    line_height: 24,
    max_lines: 3,
};

/// A key to type with.
struct KeyCap<'a> {
    name: &'a str,
    /// The button that does the same.
    button: &'a str,
}

impl Tools<'_> {
    pub(super) fn search(&mut self, view: &SearchView) {
        self.field(&view.query);
        let (key, found) = match view.focus {
            SearchFocus::Key(row, column) => (Some((row, column)), None),
            SearchFocus::Found(place) => (None, Some(place)),
        };
        for (row, letters) in SEARCH_KEYS.iter().enumerate() {
            for (column, letter) in letters.chars().enumerate() {
                let name = letter.to_uppercase().to_string();
                let cap = KeyCap {
                    name: &name,
                    button: "",
                };
                self.key(&cap, key_area(row, column, 6), focus_of((row, column), key));
            }
        }
        let wide = [("Space", "Y"), ("Delete", "X")];
        for (column, (name, button)) in wide.into_iter().enumerate() {
            let row = SEARCH_KEYS.len();
            let area = key_area(row, column, 2);
            self.key(&KeyCap { name, button }, area, focus_of((row, column), key));
        }
        self.found(view, found);
    }

    fn field(&mut self, query: &str) {
        self.canvas.rounded(FIELD, RADIUS, BAR);
        let style = Style::regular(22, TEXT);
        let width = self.canvas.text_width(style, query);
        let room = FIELD.w - 24 - 6;
        // The end of a long text matters more than its start.
        let x = FIELD.x + 12 + (room - width).min(0);
        self.canvas
            .clip(Area::new(FIELD.x + 12, FIELD.y, room, FIELD.h));
        self.canvas.text((x, FIELD.middle()), style, query);
        self.canvas.clip(MAIN);
        let cursor = Area::new(x + width + 2, FIELD.y + 10, 2, 26);
        self.canvas.fill(cursor, LIT, SOLID);
    }

    fn key(&mut self, cap: &KeyCap<'_>, area: Area, focus: Focus) {
        let is_wide = !cap.button.is_empty();
        let mut colours = focus.colours();
        if is_wide && focus == Focus::Elsewhere {
            colours.card = FAINT;
        }
        self.canvas.rounded(area, RADIUS, colours.card);
        let style = Style::regular(if is_wide { 18 } else { 20 }, colours.text);
        let width = self.canvas.text_width(style, cap.name);
        let badge = if is_wide { 8 + 24 } else { 0 };
        let x = area.x + (area.w - width - badge) / 2;
        self.canvas.text((x, area.middle()), style, cap.name);
        if is_wide {
            let x = x + width + 8;
            let circle = Area::new(x, area.middle() - 12, 24, 24);
            self.canvas.rounded(circle, 12, BAR);
            let style = Style::bold(14, WHITE);
            let width = self.canvas.text_width(style, cap.button);
            let x = x + (24 - width) / 2;
            self.canvas.text((x, area.middle()), style, cap.button);
        }
    }

    fn found(&mut self, view: &SearchView, focus: Option<usize>) {
        let area = Area::new(MARGIN + LEFT + 20, MAIN.y, RIGHT, MAIN.h);
        let style = Style::regular(20, DIM);
        self.canvas
            .paragraph((area.x, area.y + 12), style, NAME, view.note);
        let mut heights = Vec::new();
        for row in &view.found {
            let lines = self.canvas.paragraph_height(style, NAME, &row.label);
            let gap = if heights.is_empty() { 0 } else { 6 };
            heights.push((gap, lines + 22 + 12));
        }
        let place = focus.unwrap_or_default();
        let list = List::new(area, heights.into_iter(), place, &mut self.scroll.down);
        for (place, item) in list.seen() {
            if let Some(row) = view.found.get(place) {
                self.found_game(row, item, Focus::among(place, focus));
            }
        }
        list.fade(self.canvas);
    }

    fn found_game(&mut self, row: &Row, area: Area, focus: Focus) {
        let colours = focus.colours();
        self.canvas.rounded(area, RADIUS, colours.card);
        let (x, y) = (area.x + 14, area.y + 6);
        let name = Style::regular(20, colours.text);
        let height = self.canvas.paragraph((x, y), name, NAME, &row.label);
        let console = Style::regular(18, colours.dim);
        self.canvas.text((x, y + height + 11), console, &row.value);
    }
}

fn focus_of(key: (usize, usize), chosen: Option<(usize, usize)>) -> Focus {
    if chosen == Some(key) {
        Focus::Here
    } else {
        Focus::Elsewhere
    }
}

fn key_area(row: usize, column: usize, across: i32) -> Area {
    let width = (LEFT - (across - 1) * KEY_GAP) / across;
    let x = MARGIN + column as i32 * (width + KEY_GAP);
    let y = KEYS_TOP + row as i32 * (KEY_HEIGHT + KEY_GAP);
    Area::new(x, y, width, KEY_HEIGHT)
}
