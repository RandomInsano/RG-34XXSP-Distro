//! A list, such as the settings, with headings and choices.

use super::super::area::Area;
use super::super::colour::{
    BACKGROUND, CARD, CHOSEN, CHOSEN_KEY, DIM, LIT, SOLID, TAKEN, TEXT, WARNING, WHITE, tint,
};
use super::super::motion::{Highlight, MAKE_WAY, Part, Topic, Track, seen};
use super::super::pixel::Pixel;
use super::super::text::{Block, Style};
use super::super::widgets::{MARGIN, PADDING, RADIUS, ROW_GAP, Value};
use super::list::EDGE;
use super::{MAIN, Tools, WIDTH, rise};
use crate::menu::view::{Bar, ListRow, Look, RowsView, Sides, Stir};

const ROW_HEIGHT: i32 = 48;
const HEADING: i32 = 35;
/// The rows of a list of what goes and what stays.
const SIDED_HEIGHT: i32 = 42;
const GOES: &str = "Goes back to the archive. Your saves are kept.";
const STAYS: &str = "Stays";
/// Three dots at the end of a row, and the space before them.
const DOTS: i32 = 28;
const DOTS_GAP: i32 = 12;
/// Between those that go and those that stay: the line, and the heading below it.
const LINE: i32 = 40;
const LINE_THICKNESS: i32 = 2;
const NOTE: Block = Block {
    width: WIDTH,
    line_height: 25,
    max_lines: 4,
};

impl Tools<'_> {
    pub(super) fn rows(&mut self, view: &RowsView) {
        let top = MAIN.y + view.bar.map_or(0, |bar| self.bar(bar));
        // The first row starts right below the header.
        let above = top - EDGE;
        let area = Area::new(MARGIN, above, WIDTH, MAIN.bottom() - above).wider(PADDING);
        let style = Style::regular(18, DIM);
        let note = self.canvas.paragraph_height(style, NOTE, &view.note);
        let has_note = usize::from(note > 0);
        let heads = headings(view);
        let sizes = sizes(&heads, view.sides).chain((0..has_note).map(|_| (10, note)));
        // The last row brings the note into view.
        let is_last = view.focus + 1 >= view.rows.len();
        let focus = view.focus + has_note * usize::from(is_last);
        let mut list = self.list(area, sizes, focus);
        let arrived = list.make_way(self, view.rows.iter().map(|row| &*row.row.label));
        let highlight = self.highlight(Part::Rows, (&list, view.rows.len()), view.focus);
        self.canvas
            .clip(Area::new(0, top, MAIN.w, MAIN.bottom() - top));
        let cards = list.seen().filter(|(place, _)| *place < view.rows.len());
        highlight.draw_with(self.canvas, cards, |place| card(view.rows.get(place)?.look));
        for (place, item) in list.seen() {
            if let Some(row) = view.rows.get(place) {
                self.above(heads.get(place).copied().unwrap_or_default(), item.y);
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

    /// What is above a row, from the bottom up.
    fn above(&mut self, above: Above, row_top: i32) {
        let style = Style::bold(18, DIM);
        let mut bottom = row_top;
        if above.is_line {
            self.canvas.text((MARGIN, bottom - 15), style, STAYS);
            let rule = Area::new(MARGIN, bottom - LINE + 6, WIDTH, LINE_THICKNESS);
            self.canvas.fill(rule, CHOSEN_KEY, SOLID);
            bottom -= LINE;
        }
        if above.is_nothing {
            let style = Style::regular(20, DIM);
            let middle = bottom - SIDED_HEIGHT / 2;
            self.canvas.text((MARGIN, middle), style, "Nothing yet");
            bottom -= SIDED_HEIGHT;
        }
        self.canvas.text(
            (MARGIN, bottom - 15),
            style,
            above.heading.unwrap_or_default(),
        );
    }

    /// Gives the height it takes.
    fn bar(&mut self, bar: Bar) -> i32 {
        let area = Area::new(MARGIN, MAIN.y, WIDTH, 8);
        self.canvas.rounded(area, 4, CARD);
        let wide = |part: u32| WIDTH * part.min(1000) as i32 / 1000;
        let ends = [wide(bar.used), wide(bar.from), wide(bar.from + bar.lit), 0];
        let [used, from, to, _] = self.motion.glide(Track::Bar, ends, MAKE_WAY);
        // The whole bar is round, and its parts meet in straight lines.
        self.canvas.clip(Area { w: used, ..area });
        self.canvas.rounded(area, 4, TAKEN);
        let (x, w) = (area.x + from, to - from);
        self.canvas.clip(Area { x, w, ..area });
        self.canvas.rounded(area, 4, LIT);
        self.canvas.clip(MAIN);
        20
    }

    fn list_row(&mut self, (place, row): (usize, &ListRow), area: Area, highlight: &Highlight) {
        let has_focus = highlight.is_at(place);
        let under = if has_focus {
            highlight.colour
        } else {
            card(row.look).unwrap_or(BACKGROUND)
        };
        let (label, value_style) = styles((place, row), highlight);
        if row.look == Look::On && has_focus {
            self.canvas.ring(area, RADIUS, 3, WHITE);
        }
        let dim = highlight.ink(place, value_style.colour);
        let area = if row.stir == Stir::Busy {
            self.dots(place, area, (under, dim))
        } else {
            area
        };
        let (name, value) = (&row.row.label, &row.row.value);
        let fresh = self.motion.words(Topic::Value(place), (name, value));
        let value = Value {
            text: value,
            style: value_style.with_colour(tint(under, dim, fresh)),
            below: rise(fresh),
        };
        self.canvas.label_and_value(area, name, label, &value);
    }
}

/// The styles of a row's label, and of its value without the highlight.
fn styles((place, row): (usize, &ListRow), highlight: &Highlight) -> (Style, Style) {
    let (label, dim) = match row.look {
        Look::Plain => (Style::regular(20, TEXT), Style::regular(20, DIM)),
        Look::Off => (Style::regular(20, DIM), Style::regular(20, DIM)),
        Look::On => (Style::bold(20, WHITE), Style::bold(20, WHITE)),
    };
    let label = label.with_colour(highlight.ink(place, label.colour));
    if row.stir == Stir::Trouble {
        (label, dim.with_colour(WARNING))
    } else {
        (label, dim)
    }
}

impl Tools<'_> {
    /// Three dots that light up one after another, as something goes on.
    /// Gives what is left of the row.
    fn dots(&mut self, place: usize, row: Area, (under, colour): (Pixel, Pixel)) -> Area {
        let left = row.right() - PADDING - DOTS;
        let parts = self.sweeping(place);
        for (dot, part) in (0..3).zip(parts) {
            let area = Area::new(left + 1 + 10 * dot, row.middle() - 3, 6, 6);
            self.canvas.rounded(area, 3, tint(under, colour, part));
        }
        Area {
            w: row.w - DOTS - DOTS_GAP,
            ..row
        }
    }
}

fn card(look: Look) -> Option<Pixel> {
    match look {
        Look::Plain | Look::Off => None,
        Look::On => Some(CHOSEN),
    }
}

/// What stands above a row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Above {
    heading: Option<&'static str>,
    /// In place of rows that go, when there are none.
    is_nothing: bool,
    /// From here on, rows stay.
    is_line: bool,
}

impl Above {
    const fn height(self) -> i32 {
        let heading = if self.heading.is_some() { HEADING } else { 0 };
        let nothing = if self.is_nothing { SIDED_HEIGHT } else { 0 };
        let line = if self.is_line { LINE } else { 0 };
        heading + nothing + line
    }
}

/// The space above each row, and its height.
fn sizes(heads: &[Above], sides: Option<Sides>) -> impl Iterator<Item = (i32, i32)> {
    let height = sides.map_or(ROW_HEIGHT, |_| SIDED_HEIGHT);
    heads.iter().enumerate().map(move |(place, above)| {
        let gap = if place == 0 { 0 } else { ROW_GAP };
        (gap + above.height(), height)
    })
}

/// What is above each row: a heading where a new group starts, or the line.
fn headings(view: &RowsView) -> Vec<Above> {
    let mut last = "";
    let rows = view.rows.iter().enumerate().map(|(place, row)| {
        if let Some(sides) = view.sides {
            let starts = place == sides.before;
            return Above {
                heading: starts.then_some(GOES),
                is_nothing: starts && sides.going == 0,
                is_line: place == sides.before + sides.going,
            };
        }
        let is_new = row.group != last && !row.group.is_empty();
        last = row.group;
        Above {
            heading: is_new.then_some(row.group),
            ..Above::default()
        }
    });
    rows.collect()
}
