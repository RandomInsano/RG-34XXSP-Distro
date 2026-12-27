//! Pieces that several screens share.

use super::area::{Area, SCREEN};
use super::canvas::Canvas;
use super::colour::{
    BACKGROUND, BAR, BAR_TEXT, BUTTON, CARD, DIM, INK, LIT, Opacity, SOLID, TEXT, WARNING, WHITE,
    mix, share, tint,
};
use super::marks::{Fan, Mark};
use super::pixel::Pixel;
use super::text::Style;

/// Height of the bar at the bottom.
pub const BAR_HEIGHT: i32 = 46;
/// The space left and right of everything.
pub const MARGIN: i32 = 20;
/// How far a row's text is from the row's edge. Rows reach out by that much, so that their text lines up with titles.
pub(super) const PADDING: i32 = 12;
/// The space between two rows.
pub(super) const ROW_GAP: i32 = 4;
/// How round rows and tiles are.
pub const RADIUS: i32 = 8;
/// Below this many percent the battery changes colour.
pub(super) const BATTERY_LOW: u8 = 15;

/// Whether the buttons act on something now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// They do.
    Here,
    /// They act on something else.
    Elsewhere,
}

impl Focus {
    /// The focus of item `place` when `chosen` has it.
    #[must_use]
    pub const fn at(place: usize, chosen: usize) -> Self {
        if place == chosen {
            Self::Here
        } else {
            Self::Elsewhere
        }
    }
}

impl Focus {
    /// The focus of item `place` of a list that may not have it at all.
    #[must_use]
    pub fn among(place: usize, chosen: Option<usize>) -> Self {
        chosen.map_or(Self::Elsewhere, |chosen| Self::at(place, chosen))
    }
}

/// The colours of something that can be chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Colours {
    pub(super) card: Pixel,
    pub(super) text: Pixel,
    /// For what matters less.
    pub(super) dim: Pixel,
}

impl Focus {
    pub(super) const fn colours(self) -> Colours {
        let (card, text, dim) = match self {
            Self::Here => (LIT, INK, INK),
            Self::Elsewhere => (CARD, TEXT, DIM),
        };
        Colours { card, text, dim }
    }
}

/// What stands at the right of a row.
#[derive(Clone, Copy, Debug)]
pub(super) struct Value<'a> {
    pub(super) text: &'a str,
    pub(super) size: u8,
    pub(super) colour: Pixel,
    /// How far below its place it is.
    pub(super) below: i32,
}

impl<'a> Value<'a> {
    pub(super) const fn new(text: &'a str, size: u8, colour: Pixel) -> Self {
        let below = 0;
        Self {
            text,
            size,
            colour,
            below,
        }
    }
}

/// What a button does here: its name, and the effect.
pub type Hint<'a> = (&'a str, &'a str);

/// What stands at the right of the bar at the bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gauges {
    /// The battery's level in percent, if there is one.
    pub battery: Option<u8>,
    /// How strong the Wi-Fi network in use is, from 1 to 4. Nothing shows without one.
    pub signal: Option<u8>,
    /// Whether anything is connected over Bluetooth.
    pub is_linked: bool,
}

/// The size of the signal in the bar, and the space after it.
const FAN: i32 = 24;
/// The same with the sign for Bluetooth below it, and how wide that is by itself.
const LINKED_FAN: i32 = 28;
const LINK: i32 = 12;
const FAN_GAP: i32 = 14;
/// How well the parts can be seen that a weak signal lacks.
pub(super) const WEAK: f32 = 0.25;

impl Canvas {
    /// Draws a row with a label and a value, such as a setting.
    pub fn labelled_row(&mut self, area: Area, label: &str, value: &str, focus: Focus) {
        let colours = focus.colours();
        self.rounded(area, RADIUS, colours.card);
        self.row_texts(area, (label, value), colours);
    }

    /// Writes the label and the value of a row that has its card.
    pub(super) fn row_texts(&mut self, area: Area, (label, value): (&str, &str), colours: Colours) {
        let value = Value::new(value, 20, colours.dim);
        self.label_and_value(area, label, Style::bold(20, colours.text), &value);
    }

    /// Writes a label on the left and a value on the right of a row.
    pub(super) fn label_and_value(
        &mut self,
        area: Area,
        label: &str,
        label_style: Style,
        value: &Value<'_>,
    ) {
        let value_style = Style::regular(value.size, value.colour);
        let (value, below) = (value.text, value.below);
        let half = area.w / 2 - 16;
        let inside = area.w - 2 * PADDING;
        let mut value_width = self.text_width(value_style, value);
        let gap = if value_width > 0 { 16 } else { 0 };
        let label_width = self.text_width(label_style, label);
        if label_width > inside - value_width - gap && value_width > half {
            value_width = inside - 16 - label_width.min(half);
        }
        let room = inside - value_width - gap;
        let middle = area.middle();
        self.text_within((area.x + PADDING, middle), label_style, label, room);
        let x = area.right() - PADDING - value_width;
        self.text_within((x, middle + below), value_style, value, value_width);
    }

    /// Shows that a list goes on above or below its area.
    pub fn fade_edges(&mut self, area: Area, scroll: i32, height: i32) {
        for i in 0..32 {
            let opacity = SOLID - i as u8 * 8;
            let edge = |y| Area::new(area.x, y, area.w, 1);
            if scroll > 0 {
                self.fill(edge(area.y + i), BACKGROUND, opacity);
            }
            if height > area.h && scroll < height - area.h {
                self.fill(edge(area.bottom() - 1 - i), BACKGROUND, opacity);
            }
        }
    }

    /// Draws the bar at the bottom, with what the buttons do.
    pub fn bottom_bar(&mut self, hints: &[Hint<'_>], gauges: Gauges) {
        self.bar_with(hints, gauges, 1.0);
    }

    /// The same, while the signal comes: `fresh` goes from 0 to 1.
    pub(super) fn bar_with(&mut self, hints: &[Hint<'_>], gauges: Gauges, fresh: f32) {
        self.unclip();
        let top = SCREEN.h - BAR_HEIGHT;
        self.fill(Area::new(0, top, SCREEN.w, BAR_HEIGHT), BAR, SOLID);
        let middle = SCREEN.h - 23;
        let name = Style::bold(16, WHITE);
        let mut x = MARGIN;
        for (button, effect) in hints {
            let text_width = self.text_width(name, button);
            let width = (text_width + 12).max(26);
            self.rounded(Area::new(x, SCREEN.h - 36, width, 26), 13, BUTTON);
            self.text((x + (width - text_width) / 2, middle), name, button);
            x += width + 8;
            x += self.text((x, middle), Style::regular(18, BAR_TEXT), effect) + 18;
        }
        let left = match gauges.battery {
            Some(level) => self.battery(level) - FAN_GAP,
            None => SCREEN.w - MARGIN,
        };
        self.radios(gauges, (left, middle), tint(BAR, BAR_TEXT, fresh));
    }

    /// Draws Wi-Fi and Bluetooth, as far as they are in use, to the left of a point.
    fn radios(&mut self, gauges: Gauges, (left, middle): (i32, i32), colour: Pixel) {
        let Some(bars) = gauges.signal else {
            if gauges.is_linked {
                // The sign is in the middle of its square.
                let corner = (left - (FAN + LINK) / 2, middle - FAN / 2);
                self.mark_of(Mark::Link, FAN, corner, (colour, SOLID));
            }
            return;
        };
        let size = if gauges.is_linked { LINKED_FAN } else { FAN };
        let part = |part| if part < bars { 1.0 } else { WEAK };
        let fan = Fan {
            at: (left - size, middle - size / 2),
            size,
            parts: [0, 1, 2, 3].map(part),
        };
        if gauges.is_linked {
            self.linked_fan(&fan, colour);
        } else {
            self.fan(&fan, colour);
        }
    }

    /// Draws the bar over a game's picture, partly see-through.
    pub fn faded_bottom_bar(&mut self, hints: &[Hint<'_>], gauges: Gauges, opacity: Opacity) {
        let start = self.pixels().len() - (SCREEN.w * BAR_HEIGHT) as usize;
        let under = self.pixels().get(start..).unwrap_or_default().to_vec();
        self.bottom_bar(hints, gauges);
        let over = self.pixels_mut().get_mut(start..).unwrap_or_default();
        for (over, under) in over.iter_mut().zip(under) {
            *over = mix(under, *over, share(opacity));
        }
    }

    /// Draws only the battery, on a dark patch so that it can be read over a game.
    pub fn battery_notice(&mut self, level: u8) {
        self.unclip();
        let width = self.text_width(Style::regular(18, WHITE), &format!("{level}%"));
        let x = SCREEN.w - MARGIN - 34 - width - 18;
        self.rounded(Area::new(x, SCREEN.h - 39, width + 62, 32), RADIUS, BAR);
        self.battery(level);
    }

    /// Gives where it begins.
    fn battery(&mut self, level: u8) -> i32 {
        let colour = if level > BATTERY_LOW {
            BAR_TEXT
        } else {
            WARNING
        };
        self.battery_in(level, (colour, BAR))
    }

    /// Draws the battery in this colour, on what is below it. Gives where it begins.
    pub(super) fn battery_in(&mut self, level: u8, (colour, under): (Pixel, Pixel)) -> i32 {
        let level = level.min(100);
        let style = Style::regular(18, colour);
        let text = format!("{level}%");
        let (x, y) = (SCREEN.w - MARGIN - 34, SCREEN.h - 23);
        let width = self.text_width(style, &text);
        self.text((x - 8 - width, y), style, &text);
        self.rounded(Area::new(x, y - 8, 30, 16), 4, colour);
        self.rounded(Area::new(x + 2, y - 6, 26, 12), 2, under);
        let filled = (22 * i32::from(level) + 50) / 100;
        self.fill(Area::new(x + 4, y - 4, filled, 8), colour, SOLID);
        self.rounded(Area::new(x + 31, y - 4, 3, 8), 1, colour);
        x - 8 - width
    }
}

/// How a list moves to what the buttons act on.
#[derive(Clone, Copy, Debug)]
pub(super) struct Follow {
    /// How much of the list can be seen.
    pub(super) view: i32,
    /// How long all of it is.
    pub(super) length: i32,
    /// How much of the neighbours to show: before and after.
    pub(super) peek: (i32, i32),
}

impl Follow {
    /// Moves the list just far enough. It starts at `scroll`.
    pub(super) fn to(self, scroll: i32, (start, end): (i32, i32)) -> i32 {
        let scroll = scroll.max(end + self.peek.1 - self.view);
        let scroll = scroll.min(start - self.peek.0);
        scroll.min(self.length - self.view).max(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_moves_only_when_it_has_to() {
        let list = Follow {
            view: 200,
            length: 1000,
            peek: (10, 20),
        };
        assert_eq!(list.to(0, (50, 100)), 0);
        assert_eq!(list.to(0, (300, 350)), 170);
        assert_eq!(list.to(300, (100, 150)), 90);
        assert_eq!(list.to(300, (950, 1000)), 800);
        assert_eq!(list.to(300, (0, 50)), 0);
        let short = Follow {
            length: 100,
            ..list
        };
        assert_eq!(short.to(300, (0, 50)), 0);
    }

    #[test]
    fn a_long_label_leaves_room_for_the_value() {
        let mut canvas = Canvas::default();
        let long = "A very long label ".repeat(10);
        let area = Area::new(100, 100, 300, 48);
        canvas.labelled_row(area, &long, &long, Focus::Here);
        canvas.labelled_row(area, &long, "", Focus::Elsewhere);
        let outside = canvas.pixels().iter().enumerate().filter(|(place, pixel)| {
            let x = (place % 720) as i32;
            **pixel != [0; 4] && !(100..400).contains(&x)
        });
        assert_eq!(outside.count(), 0);
    }
}
