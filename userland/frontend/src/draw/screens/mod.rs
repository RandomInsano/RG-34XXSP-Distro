//! Paints what the menus show. How far lists have moved is remembered here, as only drawing knows sizes.

mod ask;
mod console;
mod game;
mod home;
mod list;
mod rows;
pub mod saves;
mod search;
mod tile;
mod versions;

use std::time::Duration;

use super::area::{Area, SCREEN};
use super::canvas::Canvas;
use super::colour::{BACKGROUND, DIM, LIT, SOLID, TEXT, WARNING};
use super::shelf::Shelf;
use super::text::{Block, Style};
use super::widgets::{BAR_HEIGHT, Hint, MARGIN};
use crate::menu::view::{Body, Header, Tone, View};

const HEADER_HEIGHT: i32 = 52;
/// The width of what is between the margins.
const WIDTH: i32 = SCREEN.w - 2 * MARGIN;
/// Between the header and the bar at the bottom.
const MAIN: Area = Area::new(
    0,
    HEADER_HEIGHT,
    SCREEN.w,
    SCREEN.h - HEADER_HEIGHT - BAR_HEIGHT,
);

/// How far the lists of a screen have moved.
#[derive(Debug, Default)]
struct Scroll {
    down: i32,
    right: i32,
}

/// Paints screens, one after the other.
#[derive(Debug, Default)]
pub struct Painter {
    /// The screen the lists belong to.
    place: String,
    scroll: Scroll,
    /// What moves by itself, and since when.
    moving: (Vec<(String, String)>, Duration),
}

/// What the parts of a screen are painted with.
struct Tools<'a> {
    canvas: &'a mut Canvas,
    shelf: &'a Shelf,
    scroll: &'a mut Scroll,
}

impl Painter {
    /// Paints a screen. If something on it moves, gives the time to paint it again.
    pub fn paint(
        &mut self,
        canvas: &mut Canvas,
        view: &View,
        shelf: &Shelf,
        now: Duration,
    ) -> Option<Duration> {
        if self.place != view.place {
            self.place.clone_from(&view.place);
            self.scroll = Scroll::default();
        }
        canvas.unclip();
        canvas.fill(SCREEN, BACKGROUND, SOLID);
        header(canvas, &view.header);
        let next = self.paint_body(canvas, &view.body, shelf, now);
        let hints = view.hints.iter();
        let hints: Vec<Hint<'_>> = hints.map(|hint| (hint.button, &*hint.effect)).collect();
        canvas.bottom_bar(&hints, view.battery);
        next
    }

    fn paint_body(
        &mut self,
        canvas: &mut Canvas,
        body: &Body,
        shelf: &Shelf,
        now: Duration,
    ) -> Option<Duration> {
        canvas.clip(MAIN);
        let mut tools = Tools {
            canvas,
            shelf,
            scroll: &mut self.scroll,
        };
        match body {
            Body::Home(view) => tools.home(view),
            Body::Console(view) => tools.console(view),
            Body::Game(view) => tools.game(view),
            Body::Versions(view) => {
                if self.moving.0 != view.notes {
                    self.moving = (view.notes.clone(), now);
                }
                let since = now.saturating_sub(self.moving.1);
                return tools.versions(view, since).map(|wait| now + wait);
            }
            Body::Ask(view) => tools.ask(view),
            Body::Saves(view) => tools.saves(view),
            Body::Rows(view) => tools.rows(view),
            Body::Search(view) => tools.search(view),
            Body::Text(text) => tools.words(text),
        }
        None
    }
}

impl Tools<'_> {
    /// Only a text.
    fn words(&mut self, text: &str) {
        let block = Block {
            width: 620,
            line_height: 28,
            max_lines: 12,
        };
        let style = Style::regular(20, TEXT);
        let place = (MARGIN, MAIN.y + 12);
        self.canvas.paragraph(place, style, block, text);
    }
}

fn header(canvas: &mut Canvas, header: &Header) {
    let middle = HEADER_HEIGHT / 2;
    let small = Style::regular(18, DIM);
    let aside_width = canvas.text_width(small, &header.aside).min(440);
    let colour = match header.tone {
        Tone::Quiet => DIM,
        Tone::News => LIT,
        Tone::Trouble => WARNING,
    };
    let x = SCREEN.w - MARGIN - aside_width;
    let aside = small.with_colour(colour);
    canvas.text_within((x, middle), aside, &header.aside, aside_width);
    let title = Style::bold(26, TEXT);
    let room = x - 2 * MARGIN;
    let width = canvas.text_within((MARGIN, middle), title, &header.title, room);
    if !header.space.is_empty() {
        let room = room - width - 20;
        canvas.text_within(
            (MARGIN + width + 20, middle + 2),
            small,
            &header.space,
            room,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::view::{ListRow, Row, RowsView, SearchFocus, SearchView, VersionsView};

    fn view(place: &str, body: Body) -> View {
        View {
            place: place.to_owned(),
            header: Header::default(),
            body,
            hints: Vec::new(),
            battery: None,
        }
    }

    fn list(count: usize, focus: usize) -> Body {
        Body::Rows(RowsView {
            rows: vec![ListRow::new("Row", "Value"); count],
            focus,
            ..RowsView::default()
        })
    }

    fn paint(painter: &mut Painter, view: &View, now: u64) -> Option<Duration> {
        let mut canvas = Canvas::default();
        let now = Duration::from_millis(now);
        painter.paint(&mut canvas, view, &Shelf::default(), now)
    }

    #[test]
    fn a_list_stays_where_it_is_until_another_screen_opens() {
        let mut painter = Painter::default();
        paint(&mut painter, &view("one", list(50, 49)), 0);
        let end = painter.scroll.down;
        paint(&mut painter, &view("one", list(50, 47)), 0);
        assert_eq!(painter.scroll.down, end);
        paint(&mut painter, &view("one", list(50, 0)), 0);
        assert_eq!(painter.scroll.down, 0);
        paint(&mut painter, &view("one", list(50, 30)), 0);
        assert!(painter.scroll.down > 0);
        paint(&mut painter, &view("two", list(3, 0)), 0);
        assert_eq!(painter.scroll.down, 0);
    }

    #[test]
    fn long_notes_move_and_short_ones_do_not() {
        let versions = |count: usize| {
            let note = (
                "[!]".to_owned(),
                "Verified good dump of the original".to_owned(),
            );
            view(
                "versions",
                Body::Versions(VersionsView {
                    percent: 0,
                    tabs: Vec::new(),
                    tab: 0,
                    rows: vec![Row::new("USA", "")],
                    focus: 0,
                    hidden: String::new(),
                    notes: vec![note; count],
                }),
            )
        };
        let mut painter = Painter::default();
        assert_eq!(paint(&mut painter, &versions(2), 1000), None);
        let seconds = Duration::from_secs;
        // Two seconds to start reading, then it moves.
        assert_eq!(paint(&mut painter, &versions(9), 1000), Some(seconds(3)));
        let next = Some(Duration::from_millis(3100));
        assert_eq!(paint(&mut painter, &versions(9), 3000), next);
    }

    #[test]
    fn odd_numbers_are_harmless() {
        let search = SearchView {
            query: "a very long name that does not fit".to_owned(),
            focus: SearchFocus::Found(99),
            found: vec![Row::new("A game with a name ".repeat(9), "Console")],
            note: "",
        };
        let mut painter = Painter::default();
        paint(&mut painter, &view("one", Body::Search(search)), 0);
        paint(&mut painter, &view("two", list(0, 5)), 0);
        paint(&mut painter, &view("three", list(2, 500)), 0);
    }
}
