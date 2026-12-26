//! Search: keys on the left, the games found on the right.

use std::time::Duration;

use super::super::area::Area;
use super::super::colour::{BACKGROUND, BAR, CARD, DIM, FAINT, LIT, SOLID, TEXT, WHITE, tint};
use super::super::motion::{Curve, Highlight, Part, Topic, Track, pressed, seen};
use super::super::pixel::Pixel;
use super::super::text::{Block, Style};
use super::super::widgets::{Colours, MARGIN, PADDING, RADIUS, ROW_GAP};
use super::{MAIN, Tools, WIDTH};
use crate::menu::SEARCH_KEYS;
use crate::menu::view::{Row, SearchFocus, SearchView};

const LEFT: i32 = 306;
const FIELD: Area = Area::new(MARGIN, MAIN.y + 2, LEFT, 46);
const KEY_HEIGHT: i32 = 41;
const KEY_GAP: i32 = 6;
const KEYS_TOP: i32 = FIELD.y + FIELD.h + 8;
const RIGHT: i32 = WIDTH - LEFT - 20;
const RESULTS_AREA: Area = Area::new(
    MARGIN + LEFT + 20 - PADDING,
    MAIN.y,
    RIGHT + PADDING,
    MAIN.h,
);

/// The room for a game's name.
const NAME: Block = Block {
    width: RIGHT - PADDING,
    line_height: 24,
    max_lines: 3,
};

const QUICK: Duration = Duration::from_millis(120);
pub(super) const FLASH: Duration = Duration::from_millis(180);
const RESULTS: Duration = Duration::from_millis(160);
/// The cursor is seen for the first part of this time, and then not.
const BLINK: Duration = Duration::from_millis(1100);
const LIT_FOR: Duration = Duration::from_millis(600);
/// The keys below the letters, with the buttons that do the same.
const WIDE: [(&str, &str); 2] = [("Space", "Y"), ("Delete", "X")];

/// Every key's place, and the letter it types if it has one.
fn keys() -> impl Iterator<Item = ((usize, usize), Option<char>)> {
    let rows = SEARCH_KEYS.iter().enumerate();
    let letters = rows.flat_map(|(row, letters)| {
        let letters = letters.chars().enumerate();
        letters.map(move |(column, letter)| ((row, column), Some(letter)))
    });
    letters.chain((0..WIDE.len()).map(|column| ((SEARCH_KEYS.len(), column), None)))
}

/// The key that led from one text to another.
fn pressed_key(before: &str, after: &str) -> Option<(usize, usize)> {
    if after.len() < before.len() {
        return Some((SEARCH_KEYS.len(), 1));
    }
    let letter = after.chars().next_back()?;
    let found = keys().find(|(_, key)| *key == Some(letter));
    Some(found.map_or((SEARCH_KEYS.len(), 0), |(place, _)| place))
}

/// A key's place as one number.
const fn number((row, column): (usize, usize)) -> usize {
    row * 10 + column
}

impl Tools<'_> {
    pub(super) fn search(&mut self, view: &SearchView) {
        self.field((FIELD, 12), &view.query);
        let (key, found) = match view.focus {
            SearchFocus::Key(row, column) => (Some((row, column)), None),
            SearchFocus::Found(place) => (None, Some(place)),
        };
        self.keys(key, &view.query);
        self.found(view, found);
        let fresh = self.motion.fresh(Topic::Query, ("", &view.query), RESULTS);
        let opacity = SOLID - seen(0.3, fresh);
        self.canvas.fill(RESULTS_AREA, BACKGROUND, opacity);
    }

    /// What was typed, with the cursor. `inset` is how far the text is from the edges.
    pub(super) fn field(&mut self, (field, inset): (Area, i32), query: &str) {
        self.canvas.rounded(field, RADIUS, BAR);
        let style = Style::regular(22, TEXT);
        let width = self.canvas.text_width(style, query);
        let room = field.w - 2 * inset - 6;
        // The end of a long text matters more than its start.
        let left = field.x + inset;
        let x = left + (room - width).min(0);
        self.canvas.clip(Area::new(left, field.y, room, field.h));
        // A new letter rises to its place.
        let fresh = self.motion.fresh(Topic::Query, ("", query), QUICK);
        let is_longer = query.len() > self.motion.before(Topic::Query).len();
        let last = query.char_indices().next_back().map_or(0, |(at, _)| at);
        let (start, last) = query.split_at(if is_longer { last } else { query.len() });
        self.canvas.text((x, field.middle()), style, start);
        let below = (10.0 * (1.0 - fresh)).round() as i32;
        let end = width - self.canvas.text_width(style, last);
        let style = style.with_colour(tint(BAR, TEXT, fresh));
        self.canvas
            .text((x + end, field.middle() + below), style, last);
        self.canvas.clip(MAIN);
        let caret = (Duration::from_millis(90), Curve::Out);
        let x = self.motion.slide(Track::Caret, x + width + 2, caret);
        self.cursor(Area::new(x, field.y + (field.h - 26) / 2, 2, 26));
    }

    /// It blinks, but not while someone types.
    fn cursor(&mut self, cursor: Area) {
        let since = self.motion.changed(Topic::Query).unwrap_or_default();
        if self.motion.moves() {
            let passed = self.motion.now().saturating_sub(since).as_millis() % BLINK.as_millis();
            let passed = Duration::from_millis(passed as u64);
            if passed >= LIT_FOR {
                return self.motion.wake(BLINK.saturating_sub(passed));
            }
            self.motion.wake(LIT_FOR.saturating_sub(passed));
        }
        self.canvas.fill(cursor, LIT, SOLID);
    }

    fn keys(&mut self, focus: Option<(usize, usize)>, query: &str) {
        let highlight = focus.map_or(Highlight::NONE, |key| {
            self.motion
                .highlight((Part::Keys, number(key)), key_area(key))
        });
        let fresh = self.motion.fresh(Topic::Query, ("", query), FLASH);
        let hit = pressed_key(self.motion.before(Topic::Query), query).filter(|_| fresh < 1.0);
        let is_wide = |place: usize| place >= number((SEARCH_KEYS.len(), 0));
        let areas = keys().map(|(key, _)| (number(key), key_area(key)));
        let card = |place| Some(if is_wide(place) { FAINT } else { CARD });
        highlight.draw_with(self.canvas, areas, card);
        for (key, letter) in keys() {
            let place = number(key);
            if hit == Some(key) {
                let card = if highlight.is_at(place) {
                    highlight.colour
                } else {
                    card(place).unwrap_or(CARD)
                };
                self.canvas
                    .rounded(key_area(key), RADIUS, pressed(card, fresh));
            }
            let colour = highlight.ink(place, TEXT);
            match (letter, WIDE.get(key.1)) {
                (Some(letter), _) => self.letter_key(letter, key_area(key), colour),
                (None, Some(names)) => self.wide_key(*names, key_area(key), (colour, BAR)),
                (None, None) => {}
            }
        }
    }

    fn letter_key(&mut self, letter: char, area: Area, colour: Pixel) {
        let name = letter.to_uppercase().to_string();
        let style = Style::regular(20, colour);
        let x = area.x + (area.w - self.canvas.text_width(style, &name)) / 2;
        self.canvas.text((x, area.middle()), style, &name);
    }

    /// A key with the button that does the same.
    pub(super) fn wide_key(
        &mut self,
        (name, button): (&str, &str),
        area: Area,
        (colour, badge): (Pixel, Pixel),
    ) {
        let style = Style::regular(18, colour);
        let bold = Style::bold(14, WHITE);
        let button_width = self.canvas.text_width(bold, button);
        let badge_width = (button_width + 12).max(24);
        let width = self.canvas.text_width(style, name);
        let x = area.x + (area.w - width - 8 - badge_width) / 2;
        self.canvas.text((x, area.middle()), style, name);
        let x = x + width + 8;
        let circle = Area::new(x, area.middle() - 12, badge_width, 24);
        self.canvas.rounded(circle, 12, badge);
        let x = x + (badge_width - button_width) / 2;
        self.canvas.text((x, area.middle()), bold, button);
    }

    fn found(&mut self, view: &SearchView, focus: Option<usize>) {
        let area = RESULTS_AREA;
        let style = Style::regular(20, DIM);
        self.canvas
            .paragraph((area.x + PADDING, area.y + 12), style, NAME, view.note);
        let mut heights = Vec::new();
        for row in &view.found {
            let lines = self.canvas.paragraph_height(style, NAME, &row.label);
            let gap = if heights.is_empty() { 0 } else { ROW_GAP };
            heights.push((gap, lines + 22 + 12));
        }
        let list = self.list(area, heights.into_iter(), focus.unwrap_or_default());
        let highlight = focus.map_or(Highlight::NONE, |focus| {
            self.highlight(Part::Found, (&list, view.found.len()), focus)
        });
        highlight.draw_with(self.canvas, list.seen(), |_| None);
        for (place, item) in list.seen() {
            if let Some(row) = view.found.get(place) {
                self.found_game(row, item, highlight.colours(place));
            }
        }
        list.fade(self.canvas);
    }

    fn found_game(&mut self, row: &Row, area: Area, colours: Colours) {
        let (x, y) = (area.x + PADDING, area.y + 6);
        let name = Style::regular(20, colours.text);
        let height = self.canvas.paragraph((x, y), name, NAME, &row.label);
        let console = Style::regular(18, colours.dim);
        self.canvas.text((x, y + height + 11), console, &row.value);
    }
}

fn key_area((row, column): (usize, usize)) -> Area {
    let across = if row < SEARCH_KEYS.len() { 6 } else { 2 };
    let width = (LEFT - (across - 1) * KEY_GAP) / across;
    let x = MARGIN + column as i32 * (width + KEY_GAP);
    let y = KEYS_TOP + row as i32 * (KEY_HEIGHT + KEY_GAP);
    Area::new(x, y, width, KEY_HEIGHT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_that_was_pressed_is_known_from_the_text() {
        assert_eq!(pressed_key("", "a"), Some((0, 0)));
        assert_eq!(pressed_key("ab", "a"), Some((SEARCH_KEYS.len(), 1)));
        assert_eq!(pressed_key("a", "a "), Some((SEARCH_KEYS.len(), 0)));
        assert_eq!(pressed_key("", ""), None);
    }
}
