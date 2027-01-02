//! For tests: menus with made-up games, buttons to press, and the screen as text.
#![cfg(test)]

use std::collections::HashSet;
use std::fmt::Write;
use std::sync::Arc;

use super::Menus;
use super::request::{Contents, Event, JobId, Order, Request, Storage, Task, Trouble, Unpacking};
use super::room::Space;
use super::view::{
    AskView, Body, CardsView, ConsoleFocus, ConsoleView, GameView, HomeFocus, HomeView,
    NetworksView, Row, RowsView, SearchFocus, SearchView, Tile, TypingView, View, WaysView,
};
use crate::key::Key;
use crate::library::build::build;
use crate::library::index;
use crate::library::unpacked::Unpacked;
use crate::library::{GameId, Library};
use crate::power::Off;
use crate::saves::{SaveState, Saves, read_name};
use crate::settings::Settings;

pub(super) const MB: u64 = 1_000_000;
/// 24 December 2026, 14:30.
pub(super) const NOW: u64 = 1_798_122_600;

/// A few games of every sort. PlayStation discs take 100 MB each.
const GAMES: &str = "library 1\n\
    F\tnes\t1\t1\troms/nes/Contra (U) [!].nes\n\
    F\tsnes\t1\t1\troms/snes/Alpha (U) [!].zip\n\
    M\t30000000\t30000000\t0\tAlpha (U) [!].sfc\n\
    F\tsnes\t1\t1\troms/snes/Beta (U) [!].zip\n\
    M\t30000000\t30000000\t0\tBeta (U) [!].sfc\n\
    F\tsnes\t1\t1\troms/snes/Beta (U) [!].smv\n\
    F\tsnes\t1\t1\troms/snes/Nihongo (J).zip\n\
    M\t30000000\t30000000\t0\tNihongo (J).sfc\n\
    F\tgb\t1\t1\troms/gb/Card.7z\n\
    M\t30000000\t30000000\t0\tCard (U) (V1.0) [!].gb\n\
    M\t30000000\t60000000\t0\tCard (U) (V1.1) [!].gb\n\
    M\t30000000\t90000000\t0\tCard (J) [T+Spa].gb\n\
    M\t30000000\t120000000\t0\tCard (U) [b1].gb\n\
    F\tpsx\t1\t1\troms/psx/Trip.7z\n\
    M\t100000000\t600000000\t0\tTrip (USA) (Disc 1).cue\n\
    M\t100000000\t600000000\t0\tTrip (USA) (Disc 2).cue\n\
    M\t100000000\t600000000\t0\tTrip (USA) (Disc 3).cue\n";

/// So that the times on the screen are those of the clock.
const GREENWICH: &str = "setting\tzone\tAtlantic/Reykjavik\n";

pub(super) struct TryOut {
    pub(super) menus: Menus,
    /// The disc that was asked for last.
    pub(super) task: Option<Task>,
    pub(super) requests: Vec<Request>,
}

fn unpacked_game(library: &Library, game: &str, discs: u8, size: u64) -> (GameId, Unpacked) {
    let id = GameId::new(game);
    let discs = (1..=discs).map(|disc| (disc, size * MB));
    // Not the best version there is.
    let version = library
        .game(&id)
        .unwrap()
        .version_named("Card (U) (V1.0) [!]");
    (id, Unpacked::new(version.unwrap_or(0), discs))
}

impl TryOut {
    /// Room for `limit` megabytes, with these games unpacked: discs and megabytes each.
    pub(super) fn new(limit: u64, unpacked: &[(&str, u8, u64)]) -> Self {
        Self::with_games(GAMES, limit, unpacked)
    }

    /// Only one game, for the Super Nintendo, in versions 1.1000, 1.1001 and so on.
    pub(super) fn with_versions(count: usize) -> Self {
        let mut games = "library 1\nF\tsnes\t1\t1\troms/snes/Many.7z\n".to_owned();
        for number in 1000..1000 + count {
            writeln!(games, "M\t1\t1\t0\tMany (U) (V1.{number}).sfc").unwrap();
        }
        Self::with_games(&games, 1000, &[])
    }

    /// A card without games.
    pub(super) fn empty() -> Self {
        Self::with_games("library 1\n", 1000, &[])
    }

    fn with_games(games: &str, limit: u64, unpacked: &[(&str, u8, u64)]) -> Self {
        let library = Arc::new(build(index::parse(games)));
        let unpacked = unpacked.iter();
        let unpacked =
            unpacked.map(|(game, discs, size)| unpacked_game(&library, game, *discs, *size));
        let storage = Storage {
            unpacked: unpacked.collect(),
            space: Space {
                limit: limit * MB,
                free: 99_000 * MB,
                share: 8,
            },
            ..Storage::default()
        };
        let mut menus = Menus::new(HashSet::new());
        menus.set_time(NOW);
        let contents = Contents {
            library,
            storage,
            saves: Saves::new(),
        };
        menus.handle(Event::Settings(Some(Settings::parse(GREENWICH))));
        menus.handle(Event::Library(Box::new(contents)));
        menus.handle(Event::LibraryIsComplete);
        Self {
            menus,
            task: None,
            requests: Vec::new(),
        }
    }

    /// Presses buttons, by their names with spaces between.
    pub(super) fn press(&mut self, keys: &str) -> &mut Self {
        for key in keys.split_whitespace() {
            self.menus.press(key.parse::<Key>().unwrap());
        }
        self.requests = self.menus.take_requests();
        for request in &self.requests {
            if let Request::Unpack(task) = request {
                self.task = Some(*task.clone());
            }
        }
        self
    }

    /// Opens the settings, and goes to one of them.
    pub(super) fn at_setting(&mut self, label: &str) -> &mut Self {
        self.press("Y");
        for _ in 0..30 {
            if self.screen().contains(&format!("> {label}")) {
                break;
            }
            self.press("DOWN");
        }
        self
    }

    fn job(&self) -> JobId {
        self.task.as_ref().unwrap().job
    }

    pub(super) fn progress(&mut self, megabytes: u64) -> &mut Self {
        let event = Event::Progressed(self.job(), megabytes * MB);
        self.menus.handle(event);
        self
    }

    /// Ends what is being unpacked.
    pub(super) fn end(&mut self, result: Result<(), Trouble>) -> &mut Self {
        let result = result.map(|()| Unpacking(0));
        self.menus.handle(Event::JobEnded(self.job(), result));
        self.press("")
    }

    /// Adds save states of a game, by the names of their files, newest first.
    pub(super) fn with_saves(&mut self, game: &str, version: &str, names: &[&str]) -> &mut Self {
        let state = |name: &&str| SaveState {
            name: read_name(name).unwrap(),
            version: version.to_owned(),
            path: name.into(),
        };
        let states = names.iter().map(state).collect();
        let saves = Saves::from([(GameId::new(game), states)]);
        self.menus.handle(Event::Saves(saves));
        self
    }

    /// What is asked of the rest of the program, apart from looking and writing settings.
    pub(super) fn asked(&self) -> Vec<String> {
        let requests = self.requests.iter();
        let texts = requests.filter_map(|request| {
            Some(match request {
                Request::Unpack(task) => {
                    format!("unpack {} {} disc {}", task.game, task.version, task.disc)
                }
                Request::Stop(_) => "stop".to_owned(),
                Request::Remove { game, disc: None } => format!("remove {game}"),
                Request::Remove {
                    game,
                    disc: Some(disc),
                } => format!("remove {game} disc {disc}"),
                Request::SetShare(share) => format!("share {share}"),
                Request::DeleteSave(path) => format!("delete {}", path.display()),
                Request::Play(order) => play_text(order),
                Request::SetClock(time) => format!("clock {time}"),
                Request::KeepClock => "keep clock".to_owned(),
                Request::SetLight(level) => format!("light {level}"),
                Request::LookAtStorage(_)
                | Request::LookAtHandheld
                | Request::SaveSettings(_)
                | Request::Wifi(..)
                | Request::Bluetooth(_)
                | Request::SetSeats(_)
                | Request::SetUpDrive(_)
                | Request::Off(_) => return None,
            })
        });
        texts.collect()
    }

    /// How the handheld is put away, if that was asked for.
    pub(super) fn off(&self) -> Option<Off> {
        let last = self.requests.last();
        last.and_then(|request| {
            if let Request::Off(off) = request {
                Some(*off)
            } else {
                None
            }
        })
    }

    /// The screen as text: what the buttons act on is marked with `>`.
    pub(super) fn screen(&self) -> String {
        let View {
            header,
            body,
            hints,
            ..
        } = self.menus.view();
        let mut text = format!("{} | {}\n", header.title, header.aside);
        write_body(&mut text, &body);
        let hints: Vec<_> = hints
            .iter()
            .map(|hint| format!("{} {}", hint.button, hint.effect))
            .collect();
        writeln!(text, "[{}]", hints.join(", ")).unwrap();
        text
    }

    #[track_caller]
    pub(super) fn shows(&mut self, texts: &[&str]) -> &mut Self {
        let screen = self.screen();
        for text in texts {
            assert!(
                screen.contains(text),
                "no “{text}” on this screen:\n{screen}"
            );
        }
        self
    }
}

fn play_text(order: &Order) -> String {
    let state = order.state.as_ref();
    let state = state.map_or(String::new(), |path| format!(" {}", path.display()));
    let emulator = order.emulator.id;
    let way = if order.movie.is_some() {
        "watch"
    } else {
        "play"
    };
    let paused = if order.begins_paused { " paused" } else { "" };
    format!(
        "{way} {} disc {} {emulator}{state}{paused}",
        order.game, order.disc
    )
}

fn write_facts(text: &mut String, groups: &[(&'static str, Vec<Row>)]) {
    for (heading, rows) in groups {
        writeln!(text, "{heading}:").unwrap();
        write_rows(text, rows.iter(), None);
    }
}

fn write_rows<'a>(text: &mut String, rows: impl Iterator<Item = &'a Row>, focus: Option<usize>) {
    for (place, row) in rows.enumerate() {
        let mark = if Some(place) == focus { ">" } else { " " };
        let value = if row.value.is_empty() { "" } else { " | " };
        writeln!(text, "{mark} {}{value}{}", row.label, row.value).unwrap();
    }
}

fn write_tiles(text: &mut String, name: &str, tiles: &[Tile], focus: Option<usize>) {
    write!(text, "{name}:").unwrap();
    for (place, tile) in tiles.iter().enumerate() {
        let mark = if Some(place) == focus { ">" } else { " " };
        write!(text, "{mark}{};", tile.title).unwrap();
    }
    text.push('\n');
}

fn write_body(text: &mut String, body: &Body) {
    match body {
        Body::Home(view) => write_home(text, view),
        Body::Console(view) => write_console(text, view),
        Body::Game(view) => write_game(text, view),
        Body::Versions(view) => {
            writeln!(text, "{} {}", view.tabs.join(" | "), view.tab).unwrap();
            let focus = view.focus.checked_sub(view.first);
            write_rows(text, view.rows.iter(), focus);
            writeln!(text, "{} {:?}", view.hidden, view.notes).unwrap();
        }
        Body::Ask(view) => write_ask(text, view),
        Body::Saves(view) => {
            write_rows(text, view.rows.iter(), Some(view.focus));
            writeln!(text, "{} {}", view.note, view.room).unwrap();
        }
        Body::Rows(view) => {
            writeln!(text, "{:?}", view.bar).unwrap();
            write_list(text, view);
            writeln!(text, "{}", view.note).unwrap();
        }
        Body::Search(view) => write_search(text, view),
        Body::Networks(view) => write_networks(text, view),
        Body::Typing(view) => write_typing(text, view),
        Body::Facts(groups) => write_facts(text, groups),
        Body::Text(words) => writeln!(text, "{words}").unwrap(),
        Body::Ways(view) => write_ways(text, view),
        Body::Cards(view) => write_cards(text, view),
        Body::Waiting(view) => writeln!(text, "{}\n{}%", view.text, view.percent).unwrap(),
    }
}

fn write_ask(text: &mut String, view: &AskView) {
    writeln!(text, "{}\n{}", view.title, view.text).unwrap();
    write_rows(text, view.rows.iter(), Some(view.focus));
}

fn write_ways(text: &mut String, view: &WaysView) {
    writeln!(text, "{}", view.text).unwrap();
    for (who, how) in &view.ways {
        writeln!(text, "{who}: {how}").unwrap();
    }
    writeln!(text, "{}", view.then).unwrap();
}

fn write_cards(text: &mut String, view: &CardsView) {
    write_rows(
        text,
        view.cards.iter().map(|(row, _)| row),
        Some(view.focus),
    );
    writeln!(text, "{}", view.note).unwrap();
}

fn write_list(text: &mut String, view: &RowsView) {
    let line = |place| match view.sides {
        Some(sides) if place == sides.before => "--- goes\n",
        _ => "",
    };
    let stays = view.sides.map(|sides| sides.before + sides.going);
    for (place, row) in view.rows.iter().enumerate() {
        text.push_str(line(place));
        if Some(place) == stays {
            text.push_str("--- stays\n");
        }
        let mark = (view.focus == place).then_some(0);
        write_rows(text, std::iter::once(&row.row), mark);
    }
}

fn write_game(text: &mut String, view: &GameView) {
    let copy = view.copy.map(|copy| format!(" | {}", copy.text()));
    let (title, copy) = (&view.tile.title, copy.unwrap_or_default());
    writeln!(text, "{title} | {}{copy}", view.version).unwrap();
    writeln!(text, "{:?} {:?} {}", view.problem, view.progress, view.room).unwrap();
    write_rows(text, view.rows.iter(), Some(view.focus));
}

fn write_home(text: &mut String, view: &HomeView) {
    let (recent, console) = match view.focus {
        HomeFocus::Recent(place) => (Some(place), None),
        HomeFocus::Console(place) => (None, Some(place)),
    };
    write_tiles(text, "recent", &view.recent, recent);
    let rows = view.consoles.iter();
    let rows: Vec<_> = rows.map(|card| Row::new(&card.name, &card.count)).collect();
    write_rows(text, rows.iter(), console);
}

fn write_console(text: &mut String, view: &ConsoleView) {
    let recent = view.recent.as_deref().unwrap_or_default();
    let (in_recent, in_letters, in_games) = match view.focus {
        ConsoleFocus::Nothing => (None, None, None),
        ConsoleFocus::Recent(place) => (Some(place), None, None),
        ConsoleFocus::Letter(place) => (None, Some(place), None),
        ConsoleFocus::Game(place) => (None, None, place.checked_sub(view.first)),
    };
    write_tiles(text, "recent", recent, in_recent);
    let letters: Vec<_> = view.letters.iter().map(|name| Row::new(name, "")).collect();
    write_rows(text, letters.iter(), in_letters);
    writeln!(text, "{} {}", view.count, view.note).unwrap();
    write_tiles(text, "games", &view.games, in_games);
}

fn write_search(text: &mut String, view: &SearchView) {
    let found = match view.focus {
        SearchFocus::Key(..) => None,
        SearchFocus::Found(place) => Some(place),
    };
    writeln!(text, "“{}” {:?} {}", view.query, view.focus, view.note).unwrap();
    write_rows(text, view.found.iter(), found);
}

fn write_networks(text: &mut String, view: &NetworksView) {
    let rows = view.rows.iter().map(|network| &network.row);
    write_rows(text, rows, Some(view.focus));
    writeln!(text, "{:?}", view.shown).unwrap();
}

fn write_typing(text: &mut String, view: &TypingView) {
    writeln!(text, "“{}” {}", view.text, view.note).unwrap();
    writeln!(text, "{:?} {}", view.focus, view.send).unwrap();
}
