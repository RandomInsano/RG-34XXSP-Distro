//! Typing a password: the text above, and the keys on a tray below.

use std::time::Duration;

use super::super::area::{Area, SCREEN};
use super::super::colour::{
    BAR, BUTTON, CARD, CHOSEN_KEY, DIM, FAINT, TEXT, UNAVAILABLE, WARNING, tint,
};
use super::super::motion::{Curve, Highlight, Part, Topic, pressed};
use super::super::pixel::Pixel;
use super::super::text::Style;
use super::super::widgets::{MARGIN, RADIUS};
use super::search::FLASH;
use super::{MAIN, Tools};
use crate::menu::view::{Layer, TypingView};

const LEFT: i32 = 12;
const FIELD: Area = Area::new(LEFT, MAIN.y, SCREEN.w - 2 * LEFT, 48);
const NOTE_HEIGHT: i32 = 32;
/// What the keys are on.
pub(super) const TRAY: Area = Area::new(
    0,
    FIELD.y + FIELD.h + NOTE_HEIGHT,
    SCREEN.w,
    MAIN.y + MAIN.h - FIELD.y - FIELD.h - NOTE_HEIGHT,
);
const TRAY_RADIUS: i32 = 14;
const KEYS_TOP: i32 = TRAY.y + 9;
const KEY_HEIGHT: i32 = 52;
const KEY_GAP: i32 = 6;

/// Other letters come row by row.
const LETTERS: Duration = Duration::from_millis(140);
const NEXT_ROW: Duration = Duration::from_millis(18);

/// The row below the letters, and its keys: which one does what.
const WIDE_ROW: usize = 4;
const WIDE: usize = 5;
const CAPITALS: usize = 0;
const SYMBOLS: usize = 1;
const SPACE: usize = 2;
const DELETE: usize = 3;

type Key = (usize, usize);

fn key_area((row, column): Key) -> Area {
    let count = if row == WIDE_ROW { WIDE } else { 10 };
    let start = |column: usize| (FIELD.w + KEY_GAP) * column as i32 / count as i32;
    let y = KEYS_TOP + row as i32 * (KEY_HEIGHT + KEY_GAP);
    let (x, next) = (start(column), start(column + 1));
    Area::new(LEFT + x, y, next - x - KEY_GAP, KEY_HEIGHT)
}

/// A key's place as one number.
const fn number((row, column): Key) -> usize {
    row * 10 + column
}

const fn name(layer: Layer) -> &'static str {
    match layer {
        Layer::Small => "small",
        Layer::Capitals => "capitals",
        Layer::Symbols => "symbols",
    }
}

/// The key that led from one text to another.
fn typed(before: &str, view: &TypingView) -> Option<Key> {
    if view.text.len() < before.len() {
        return Some((WIDE_ROW, DELETE));
    }
    let letter = view.text.chars().next_back()?;
    let mut rows = view.layer.keys().into_iter().enumerate();
    let found =
        rows.find_map(|(row, keys)| Some((row, keys.chars().position(|key| key == letter)?)));
    Some(found.unwrap_or((WIDE_ROW, SPACE)))
}

impl Tools<'_> {
    pub(super) fn typing(&mut self, view: &TypingView) {
        self.field((FIELD, 14), &view.text);
        let colour = if view.is_wrong { WARNING } else { DIM };
        let at = (MARGIN, FIELD.bottom() + NOTE_HEIGHT / 2);
        self.canvas.text(at, Style::regular(18, colour), view.note);
        // Only its upper corners are round.
        let tray = Area {
            h: TRAY.h + TRAY_RADIUS,
            ..TRAY
        };
        self.canvas.rounded(tray, TRAY_RADIUS, BAR);
        let highlight = self
            .motion
            .highlight((Part::Keys, number(view.focus)), key_area(view.focus));
        let letters = (0..WIDE_ROW).flat_map(|row| (0..10).map(move |column| (row, column)));
        let keys = letters.chain((0..WIDE).map(|column| (WIDE_ROW, column)));
        let cards = keys.map(|key| (number(key), key_area(key)));
        highlight.draw_with(self.canvas, cards, |place| Some(card(place, view.layer)));
        self.flashes(view, &highlight);
        self.letter_keys(view.layer, &highlight);
        self.wide_keys(view, &highlight);
    }

    /// Keys that were pressed just now, also by their own buttons.
    fn flashes(&mut self, view: &TypingView, highlight: &Highlight) {
        let shown = self
            .motion
            .fresh(Topic::Layer, ("", name(view.layer)), FLASH);
        if shown < 1.0 {
            let was_symbols = self.motion.before(Topic::Layer) == name(Layer::Symbols);
            let key = match view.layer {
                Layer::Capitals => CAPITALS,
                Layer::Small if !was_symbols => CAPITALS,
                Layer::Symbols | Layer::Small => SYMBOLS,
            };
            self.flash_key(((WIDE_ROW, key), shown), view, highlight);
        }
        let fresh = self.motion.fresh(Topic::Query, ("", &view.text), FLASH);
        let hit = typed(self.motion.before(Topic::Query), view);
        if let Some(key) = hit.filter(|_| fresh < 1.0) {
            self.flash_key((key, fresh), view, highlight);
        }
    }

    /// The key was pressed, this part of a moment ago.
    fn flash_key(&mut self, (key, fresh): (Key, f32), view: &TypingView, highlight: &Highlight) {
        let card = if highlight.is_at(number(key)) {
            highlight.colour
        } else {
            card(number(key), view.layer)
        };
        self.canvas
            .rounded(key_area(key), RADIUS, pressed(card, fresh));
    }

    fn letter_keys(&mut self, layer: Layer, highlight: &Highlight) {
        let changed = self.motion.changed(Topic::Layer);
        let way = if layer == Layer::Small { -8.0 } else { 8.0 };
        for (row, letters) in layer.keys().into_iter().enumerate() {
            let start = changed.map(|since| since + NEXT_ROW * row as u32);
            let far = start.map_or(1.0, |start| {
                Curve::Swift.at(self.motion.since(start, LETTERS))
            });
            let below = ((1.0 - far) * way).round() as i32;
            for (column, letter) in letters.char_indices() {
                let place = number((row, column));
                let area = key_area((row, column));
                let under = if highlight.is_at(place) {
                    highlight.colour
                } else {
                    CARD
                };
                let style = Style::regular(22, tint(under, highlight.ink(place, TEXT), far));
                let letter = letter.to_string();
                let x = area.x + (area.w - self.canvas.text_width(style, &letter)) / 2;
                self.canvas.text((x, area.middle() + below), style, &letter);
            }
        }
    }

    fn wide_keys(&mut self, view: &TypingView, highlight: &Highlight) {
        let keys = [
            ("Capitals", "L1"),
            ("Symbols", "R1"),
            ("Space", "Y"),
            ("Delete", "X"),
            (view.send, "START"),
        ];
        for (column, names) in keys.into_iter().enumerate() {
            let key = (WIDE_ROW, column);
            let place = number(key);
            let is_available = names.0 != view.send || view.can_send;
            let plain = if is_available { TEXT } else { UNAVAILABLE };
            let badge = if highlight.is_at(place) { BAR } else { BUTTON };
            let colours = (highlight.ink(place, plain), badge);
            self.wide_key(names, key_area(key), colours);
        }
    }
}

fn card(place: usize, layer: Layer) -> Pixel {
    let active = match layer {
        Layer::Small => None,
        Layer::Capitals => Some(CAPITALS),
        Layer::Symbols => Some(SYMBOLS),
    };
    match place.checked_sub(number((WIDE_ROW, 0))) {
        None => CARD,
        wide if wide == active => CHOSEN_KEY,
        Some(_) => FAINT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_fill_the_tray() {
        assert_eq!((TRAY.y, TRAY.bottom()), (132, MAIN.bottom()));
        for last in [(0, 9), (WIDE_ROW, WIDE - 1)] {
            assert_eq!(key_area(last).right(), FIELD.right());
            assert!(key_area(last).bottom() < TRAY.bottom());
        }
    }

    #[test]
    fn the_key_that_was_pressed_is_found() {
        let view = |text: &str| TypingView {
            text: text.to_owned(),
            note: "",
            is_wrong: false,
            layer: Layer::Symbols,
            focus: (0, 0),
            send: "Join",
            can_send: true,
        };
        assert_eq!(typed("a", &view("a@")), Some((1, 1)));
        assert_eq!(typed("a", &view("a ")), Some((WIDE_ROW, SPACE)));
        assert_eq!(typed("a", &view("")), Some((WIDE_ROW, DELETE)));
    }
}
