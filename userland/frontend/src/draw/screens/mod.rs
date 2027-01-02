//! Paints what the menus show. How far lists have moved is remembered here, as only drawing knows sizes.

mod ask;
mod console;
mod facts;
mod first_drive;
mod game;
mod home;
mod list;
mod networks;
pub mod paused;
mod rows;
pub mod saves;
mod search;
mod tile;
mod turn;
mod typing;
mod versions;

use std::time::Duration;

use super::area::{Area, SCREEN};
use super::canvas::Canvas;
use super::colour::{BACKGROUND, CARD, DIM, LIT, SOLID, TEXT, WARNING, tint};
use super::motion::{FILL, Motion, Pace, Topic, Track};
use super::panel::PowerPanel;
use super::shelf::Shelf;
use super::text::{Block, Style};
use super::widgets::{BAR_HEIGHT, Gauges, Hint, MARGIN};
use crate::library::GameId;
use crate::menu::view::{Body, Header, Tone, View};
use turn::{Name, Placed, Turn};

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
#[derive(Clone, Copy, Debug, Default)]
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
    motion: Motion,
    /// Which screen was painted last, if any was.
    name: Option<Name>,
    turn: Option<Turn>,
    /// What the last screen showed.
    traces: Traces,
    power: PowerPanel,
}

/// What can only be known once a screen is painted.
#[derive(Debug, Default)]
struct Traces {
    /// The games whose box art would show, but is not there.
    lacking: Vec<GameId>,
    /// The box art that the buttons act on.
    chosen: Option<Placed>,
}

/// What the parts of a screen are painted with.
struct Tools<'a> {
    canvas: &'a mut Canvas,
    shelf: &'a Shelf,
    scroll: &'a mut Scroll,
    motion: &'a mut Motion,
    traces: &'a mut Traces,
}

impl Painter {
    /// Nothing is on the screen yet.
    #[must_use]
    pub fn new(pace: Pace) -> Self {
        Self {
            motion: Motion::new(pace),
            power: PowerPanel::new(pace),
            ..Self::default()
        }
    }

    /// The games on the screen that lack their box art.
    #[must_use]
    pub fn lacking(&self) -> &[GameId] {
        &self.traces.lacking
    }

    /// A button was pressed: what moves by itself waits a little.
    pub const fn touch(&mut self, now: Duration) {
        self.motion.touch(now);
        self.power.touch(now);
    }

    /// Something else had the screen: the next picture comes out of the dark.
    pub fn come_back(&mut self) {
        self.name = None;
    }

    /// Paints a screen. If something on it moves, gives the time to paint it again.
    pub fn paint(
        &mut self,
        canvas: &mut Canvas,
        view: &View,
        shelf: &Shelf,
        now: Duration,
    ) -> Option<Duration> {
        self.motion.begin(now);
        if view.power.is_some() {
            self.motion.hold_still();
        }
        self.turn_to(canvas, view);
        if self.place != view.place {
            self.place.clone_from(&view.place);
            self.scroll = Scroll::default();
        }
        canvas.unclip();
        canvas.fill(SCREEN, BACKGROUND, SOLID);
        let aside = self.motion.words(Topic::Aside, ("", &view.header.aside));
        header(canvas, &view.header, aside);
        self.traces = Traces::default();
        let next = self.paint_body(canvas, &view.body, shelf, now);
        self.mix_with_old(canvas, shelf);
        canvas.unclip();
        self.bar(canvas, view);
        self.power.draw(canvas, view.power.clone(), now);
        let next = [next, self.motion.due(), self.power.due()];
        next.into_iter().flatten().min()
    }

    /// Paints the same screen with everything where it belongs, for a picture that stays for a while.
    pub fn paint_still(&mut self, canvas: &mut Canvas, view: &View, shelf: &Shelf, now: Duration) {
        let pace = self.motion.set_pace(Pace::Still);
        self.paint(canvas, view, shelf, now);
        self.motion.set_pace(pace);
    }

    fn bar(&mut self, canvas: &mut Canvas, view: &View) {
        let hints = view.hints.iter();
        let hints: Vec<Hint<'_>> = hints.map(|hint| (hint.button, &*hint.effect)).collect();
        let gauges = Gauges {
            battery: view.battery,
            signal: view.signal,
            is_linked: view.is_linked,
        };
        let is_there = match (view.signal, view.is_linked) {
            (None, false) => "",
            (Some(_), false) => "Wi-Fi",
            (None, true) => "Bluetooth",
            (Some(_), true) => "both",
        };
        let fresh = self.motion.words(Topic::Signal, ("", is_there));
        canvas.bar_with(&hints, gauges, fresh);
    }

    /// If this is another screen than the last, that one starts to leave.
    fn turn_to(&mut self, canvas: &mut Canvas, view: &View) {
        let name = Name::of(view);
        if self.name.as_ref() == Some(&name) {
            return;
        }
        let now = self.motion.now();
        let cover = self.traces.chosen.take();
        self.turn = self.motion.moves().then(|| match &self.name {
            Some(old) => Turn::leave(canvas, (old, &name), view.side, cover, now),
            None => Turn::appear(now),
        });
        self.name = Some(name);
        self.motion.forget();
    }

    fn mix_with_old(&mut self, canvas: &mut Canvas, shelf: &Shelf) {
        let now = self.motion.now();
        self.turn = self.turn.take().filter(|turn| !turn.is_over(now));
        let new = self.traces.chosen.clone();
        let Some(turn) = &mut self.turn else { return };
        if let Some(lands) = turn.lift(new.as_ref()) {
            self.motion.hold_ring(lands);
        }
        canvas.unclip();
        let flying = turn.mix(canvas, &mut self.motion, new.as_ref());
        if let Some((tile, place)) = flying {
            canvas.clip(MAIN);
            let mut tools = Tools {
                canvas,
                shelf,
                scroll: &mut self.scroll,
                motion: &mut self.motion,
                traces: &mut self.traces,
            };
            tools.tile(&tile, place, 0);
        }
    }

    fn paint_body(
        &mut self,
        canvas: &mut Canvas,
        body: &Body,
        shelf: &Shelf,
        now: Duration,
    ) -> Option<Duration> {
        let since = self.time_of_notes(body, now);
        canvas.clip(MAIN);
        let mut tools = Tools {
            canvas,
            shelf,
            scroll: &mut self.scroll,
            motion: &mut self.motion,
            traces: &mut self.traces,
        };
        tools.body(body, since).map(|wait| now + wait)
    }

    /// How long the notes about a version have been there.
    fn time_of_notes(&mut self, body: &Body, now: Duration) -> Duration {
        if let Body::Versions(view) = body
            && self.moving.0 != view.notes
        {
            self.moving = (view.notes.clone(), now);
        }
        now.saturating_sub(self.moving.1)
    }
}

/// How far below its place a text is that has just changed.
fn rise(fresh: f32) -> i32 {
    (6.0 * (1.0 - fresh)).round() as i32
}

impl Tools<'_> {
    /// Gives how long it can stay like this, if it moves by itself. `since` is for how long the notes have been there.
    fn body(&mut self, body: &Body, since: Duration) -> Option<Duration> {
        match body {
            Body::Home(view) => self.home(view),
            Body::Console(view) => self.console(view),
            Body::Game(view) => self.game(view),
            Body::Versions(view) => return self.versions(view, since),
            Body::Ask(view) => self.ask(view),
            Body::Saves(view) => self.saves(view),
            Body::Rows(view) => self.rows(view),
            Body::Search(view) => self.search(view),
            Body::Networks(view) => self.networks(view),
            Body::Typing(view) => self.typing(view),
            Body::Facts(groups) => self.facts(groups),
            Body::Text(text) => {
                self.words(text);
            }
            Body::Ways(view) => self.ways(view),
            Body::Cards(view) => self.cards(view),
            Body::Waiting(view) => self.waiting(view),
        }
        None
    }

    /// How far something is that takes a while.
    fn progress_bar(&mut self, area: Area, percent: u8) {
        self.canvas.rounded(area, 6, CARD);
        let done = area.w * i32::from(percent.min(100)) / 100;
        // A round end needs some length.
        let done = if done > 0 { done.max(area.h) } else { 0 };
        let done = self.motion.slide(Track::Bar, done, FILL);
        self.canvas.rounded(Area { w: done, ..area }, 6, LIT);
    }

    /// Only a text. Gives its height.
    fn words(&mut self, text: &str) -> i32 {
        let block = Block {
            width: 620,
            line_height: 28,
            max_lines: 12,
        };
        let style = Style::regular(20, TEXT);
        let place = (MARGIN, MAIN.y + 12);
        self.canvas.paragraph(place, style, block, text)
    }
}

/// The part of `aside` that has changed lately comes from below.
fn header(canvas: &mut Canvas, header: &Header, fresh: f32) {
    let middle = HEADER_HEIGHT / 2;
    let small = Style::regular(18, DIM);
    let space_width = canvas.text_width(small, &header.space);
    let mut right = SCREEN.w - MARGIN - space_width;
    canvas.text((right, middle), small, &header.space);
    if !header.space.is_empty() {
        right -= 20;
    }
    let aside_width = canvas.text_width(small, &header.aside).min(440);
    let colour = match header.tone {
        Tone::Quiet => DIM,
        Tone::News => LIT,
        Tone::Trouble => WARNING,
    };
    let x = right - aside_width;
    let aside = small.with_colour(tint(BACKGROUND, colour, fresh));
    canvas.text_within((x, middle + rise(fresh)), aside, &header.aside, aside_width);
    let title = Style::bold(26, TEXT);
    canvas.text_within((MARGIN, middle), title, &header.title, x - 2 * MARGIN);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::view::{
        ConsoleCard, GameView, HomeFocus, HomeView, Layer, ListRow, NetworkRow, NetworkState,
        NetworksShown, NetworksView, Row, RowsView, SearchFocus, SearchView, Side, Signal, Tile,
        TypingView, VersionsView,
    };

    fn view(place: &str, body: Body) -> View {
        View {
            place: place.to_owned(),
            header: Header::default(),
            body,
            hints: Vec::new(),
            battery: None,
            signal: None,
            is_linked: false,
            depth: 1,
            side: Side::default(),
            power: None,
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
                    total: 1,
                    first: 0,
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

    fn picture(painter: &mut Painter, canvas: &mut Canvas, view: &View, now: u64) -> bool {
        let now = Duration::from_millis(now);
        painter
            .paint(canvas, view, &Shelf::default(), now)
            .is_some()
    }

    fn card() -> ConsoleCard {
        ConsoleCard {
            id: "nes",
            name: "Nintendo".to_owned(),
            count: "3 games".to_owned(),
        }
    }

    fn home_and_game() -> (Body, Body) {
        let tile = Tile {
            game: GameId::new("nes/A"),
            title: "A".to_owned(),
            progress: None,
        };
        let home = Body::Home(HomeView {
            recent: ["nes/B", "nes/A", "nes/C"]
                .map(|game| Tile {
                    game: GameId::new(game),
                    ..tile.clone()
                })
                .to_vec(),
            consoles: vec![card(); 9],
            focus: HomeFocus::Recent(1),
        });
        let game = Body::Game(GameView {
            tile,
            version: "USA".to_owned(),
            copy: None,
            problem: Some(("Damaged".to_owned(), "Copy it again.".to_owned())),
            progress: None,
            rows: vec![Row::new("Play", ""), Row::new("Emulator", "Other")],
            focus: 1,
            room: String::new(),
            is_ready: true,
        });
        (home, game)
    }

    #[test]
    fn every_movement_ends_in_the_picture_without_any() {
        let (home, game) = home_and_game();
        let mut painter = Painter::new(Pace::Moving);
        let (mut canvas, mut still) = (Canvas::default(), Canvas::default());
        let screens = [
            (1, list(9, 0)),
            (1, list(9, 8)),
            (2, home.clone()),
            (3, game),
            (2, home),
            (3, networks()),
        ];
        for (number, (depth, body)) in screens.into_iter().enumerate() {
            let screen = View {
                depth,
                ..view(&depth.to_string(), body)
            };
            let start = number as u64 * 1000;
            painter.touch(Duration::from_millis(start));
            assert!(
                picture(&mut painter, &mut canvas, &screen, start),
                "{number}"
            );
            picture(&mut painter, &mut canvas, &screen, start + 100);
            // By now only the highlight still waits to breathe.
            let end = Duration::from_millis(start + 450);
            let due = painter.paint(&mut canvas, &screen, &Shelf::default(), end);
            assert_eq!(due, Some(Duration::from_millis(start + 500)), "{number}");
            still_like(&painter).paint(&mut still, &screen, &Shelf::default(), Duration::ZERO);
            assert!(canvas.pixels() == still.pixels(), "{number}");
        }
    }

    fn networks() -> Body {
        let row = |name: &str, state| NetworkRow {
            row: Row::new(name, "Value"),
            state,
            signal: Some(Signal {
                bars: 2,
                is_locked: true,
            }),
        };
        Body::Networks(NetworksView {
            shown: NetworksShown::All,
            rows: vec![
                row("A", NetworkState::Connected),
                row("B", NetworkState::Trouble),
            ],
            focus: 1,
        })
    }

    #[test]
    fn a_keyboard_comes_from_below_and_goes_there() {
        let typing = Body::Typing(TypingView {
            text: "abc".to_owned(),
            note: "A note",
            is_wrong: true,
            layer: Layer::Small,
            focus: (4, 2),
            send: "Join",
            can_send: false,
        });
        let (networks, typing) = (view("1", networks()), view("2", typing));
        let typing = View { depth: 2, ..typing };
        let mut painter = Painter::new(Pace::Moving);
        let (mut canvas, mut still) = (Canvas::default(), Canvas::default());
        // The cursor is seen at every full turn of its blinking.
        for (number, screen) in [(0, &networks), (1, &typing), (2, &networks)] {
            let start = number * 2200;
            painter.touch(Duration::from_millis(start));
            for later in [0, 90, 2200 - 1700] {
                picture(&mut painter, &mut canvas, screen, start + later);
            }
            picture(&mut painter, &mut still, screen, start + 90);
            still_like(&painter).paint(&mut still, screen, &Shelf::default(), Duration::ZERO);
            assert!(canvas.pixels() == still.pixels(), "{number}");
        }
    }

    /// A painter without movements, whose lists are at the same place.
    fn still_like(painter: &Painter) -> Painter {
        Painter {
            scroll: painter.scroll,
            place: painter.place.clone(),
            ..Painter::default()
        }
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
