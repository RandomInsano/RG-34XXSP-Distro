//! The save states of a game that can be continued, and deleting one.

use std::path::PathBuf;

use super::Screen;
use super::make_room::{start, why_no_room};
use super::page::{Cursor, Page, Pressed, Step, ask, hint, hints, plain, time_in_words};
use super::request::Request;
use super::unpacking::{Stage, Want};
use super::view::{AskView, Body, Row, SavesView};
use super::world::{Start, World};
use crate::key::Key;
use crate::library::{Game, GameId};
use crate::saves::SaveState;

/// A game was left to go on from this save, on another disc: at once if that is there.
pub(crate) fn go_on_or_ask(world: &mut World, id: &GameId, save: &SaveState) -> Step {
    let library = world.library.clone();
    let has_disc = library
        .game(id)
        .is_some_and(|game| world.has_disc(game, save.name.disc));
    if has_disc {
        world.play(id, save.name.disc, Some(save));
        return Step::Stay;
    }
    let page = SavesPage::new(id, Some(save));
    Step::ToGame(Some(Box::new(Screen::Saves(page))))
}

#[derive(Clone, Debug)]
pub(crate) struct SavesPage {
    game: GameId,
    /// The save's file: others come and go.
    at: Option<PathBuf>,
    /// Its place then, for when it has gone.
    cursor: Cursor,
}

/// What it takes to go on from a save.
enum Way {
    /// Nothing.
    Ready,
    /// Its disc is on its way.
    Underway(Stage),
    /// Its disc has to be unpacked.
    Unpack(Want),
    /// The same, and there is no room for it.
    NoRoom(Want),
}

fn way(world: &World, game: &Game, save: &SaveState) -> Option<Way> {
    let disc = save.name.disc;
    if world.has_disc(game, disc) {
        return Some(Way::Ready);
    }
    if let Some(job) = world.job(&game.id).filter(|job| job.want.disc == disc) {
        return Some(Way::Underway(world.stage(job)));
    }
    let want = Want {
        save: Some((save.clone(), Start::WhenReady)),
        ..world.want(game, disc)?
    };
    Some(if world.plan(&want).fits {
        Way::Unpack(want)
    } else {
        Way::NoRoom(want)
    })
}

impl SavesPage {
    /// The list with this save chosen, or else the newest.
    pub(crate) fn new(game: &GameId, save: Option<&SaveState>) -> Self {
        Self {
            game: game.clone(),
            at: save.map(|save| save.path.clone()),
            cursor: Cursor::default(),
        }
    }

    fn place(&self, saves: &[&SaveState]) -> usize {
        let at = self.at.as_ref();
        let place = saves.iter().position(|save| Some(&save.path) == at);
        place.unwrap_or_else(|| self.cursor.within(saves.len()))
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let library = world.library.clone();
        let Some(game) = library.game(&self.game) else {
            return Step::Back;
        };
        let saves: Vec<_> = world.saves_of(game).collect();
        self.cursor = Cursor(self.place(&saves));
        let pressed = self.cursor.press(key, saves.len());
        let save = saves.get(self.cursor.within(saves.len()));
        let Some(save) = save.copied().cloned() else {
            return Step::Back;
        };
        self.at = Some(save.path.clone());
        match pressed {
            Pressed::Back => Step::Back,
            Pressed::Chosen(_) => go_on(world, game, &save),
            Pressed::Other(Key::X) => Step::open(Screen::DeleteSave(DeletePage {
                game: game.id.clone(),
                save,
                cursor: Cursor::default(),
            })),
            Pressed::Moved | Pressed::Other(_) => Step::Stay,
        }
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let game = world.game(&self.game);
        let view = game.map(|game| self.view(world, game));
        let mut hints = hints(view.as_ref().map_or("", |(effect, _)| effect));
        hints.push(hint("X", "Delete"));
        Page {
            title: "Continue".to_owned(),
            aside: Some(game.map_or_else(String::new, |game| game.title.clone())),
            body: view.map_or_else(|| Body::Text(String::new()), |(_, view)| Body::Saves(view)),
            hints,
        }
    }

    fn view(&self, world: &World, game: &Game) -> (&'static str, SavesView) {
        let saves: Vec<_> = world.saves_of(game).collect();
        let focus = self.place(&saves);
        let (_, count) = world.disc_of(game);
        let save = saves.get(focus);
        let (effect, note, room) = save.map_or_else(Default::default, |save| {
            let what = if count > 1 {
                format!("Disc {}", save.name.disc)
            } else {
                "This game".to_owned()
            };
            about(world, way(world, game, save), &what)
        });
        let view = SavesView {
            rows: saves.iter().map(|save| row(world, save, count)).collect(),
            focus,
            picture: save.map(|save| save.picture()),
            shape: game.console.shape_in_thousandths(),
            note,
            room,
        };
        (effect, view)
    }
}

/// What A does, and what has to happen before.
fn about(world: &World, way: Option<Way>, what: &str) -> (&'static str, String, String) {
    match way {
        None | Some(Way::Ready) => ("Continue", String::new(), String::new()),
        Some(Way::Underway(stage)) => {
            let note = match stage {
                Stage::Waiting => format!("{what} is waiting to unpack."),
                Stage::Underway(percent) => format!("{what} is unpacking, {percent}%."),
            };
            ("Continue when ready", note, String::new())
        }
        Some(Way::Unpack(want)) => {
            let time = time_in_words(world.seconds_for(&want));
            let note = format!("{what} needs unpacking first, {time}.");
            ("Unpack and continue", note, String::new())
        }
        Some(Way::NoRoom(want)) => {
            let what = what.replace("Disc", "disc").replace("This", "this");
            let note = format!("There isn’t enough room for {what}.");
            ("Make room", note, why_no_room(world, &want))
        }
    }
}

fn row(world: &World, save: &SaveState, discs: u8) -> Row {
    Row::new(world.when(save), save.name.details(discs))
}

fn go_on(world: &mut World, game: &Game, save: &SaveState) -> Step {
    let id = &game.id;
    match way(world, game, save) {
        None => Step::Stay,
        Some(Way::Ready) => {
            world.play(id, save.name.disc, Some(save));
            Step::ToGame(None)
        }
        Some(Way::Underway(_)) => {
            let mut jobs = world.jobs.iter_mut();
            if let Some(job) = jobs.find(|job| job.want.game == *id) {
                job.want.save = Some((save.clone(), Start::WhenReady));
            }
            world.set_disc(id, save.name.disc);
            Step::ToGame(None)
        }
        Some(Way::Unpack(want) | Way::NoRoom(want)) => start(world, want),
    }
}

/// Delete this save?
#[derive(Clone, Debug)]
pub(crate) struct DeletePage {
    game: GameId,
    save: SaveState,
    cursor: Cursor,
}

impl DeletePage {
    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        match self.cursor.press(key, 2) {
            Pressed::Back | Pressed::Chosen(0) => Step::Back,
            Pressed::Moved | Pressed::Other(_) => Step::Stay,
            Pressed::Chosen(_) => {
                let path = self.save.path.clone();
                if let Some(saves) = world.saves.get_mut(&self.game) {
                    saves.retain(|save| save.path != path);
                }
                world.requests.push(Request::DeleteSave(path));
                let library = world.library.clone();
                let game = library.game(&self.game);
                match game.and_then(|game| world.saves_of(game).next()) {
                    Some(_) => Step::Back,
                    None => Step::ToGame(None),
                }
            }
        }
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let game = world.game(&self.game);
        let when = world.when(&self.save);
        let discs = game.map_or(1, |game| world.disc_of(game).1);
        let question = AskView {
            title: "Delete this save?".to_owned(),
            text: self.save.name.warning(&when, discs),
            rows: vec![plain("Keep it"), plain("Delete it")],
            focus: self.cursor.within(2),
        };
        ask(game.map_or("", |game| &game.title), question)
    }
}

#[cfg(test)]
mod tests {
    use super::super::try_out::TryOut;
    use super::*;
    use crate::files::remove_folder;
    use crate::saves::choose;
    use crate::test_folder::test_folder;

    const VERSION: &str = "Trip (USA)";
    const NAMES: [&str; 3] = [
        "0003-d2-1798122000-pcsx_rearmed.auto.state",
        "0002-d1-1798110000-pcsx_rearmed.state",
        "0001-d1-1798110000-other.state",
    ];
    const TO_TRIP: &str = "DOWN RIGHT A A";

    #[test]
    fn a_save_brings_back_the_disc_it_needs() {
        let mut menus = TryOut::new(1000, &[]);
        menus.with_saves("psx/Trip", VERSION, &NAMES);
        menus
            .press(TO_TRIP)
            .shows(&["> Continue | Disc 2, 10 min ago", "Unpack |"]);
        menus.press("A").shows(&[
            "> 10 min ago | Disc 2, saved when you quit",
            "  Today, 11:00 AM | Disc 1",
            "Disc 2 needs unpacking first, about 2 min.",
            "A Unpack and continue",
        ]);
        menus
            .press("A")
            .shows(&["> Continue when ready | On", "Disc | 2 of 3"]);
        assert_eq!(menus.asked(), ["unpack psx/Trip Trip (USA) disc 2"]);
        menus.end(Ok(()));
        let play = format!("play psx/Trip disc 2 pcsx_rearmed {}", NAMES[0]);
        assert_eq!(menus.asked(), [play]);
    }

    #[test]
    fn a_save_that_is_ready_starts_at_once() {
        let mut menus = TryOut::new(1000, &[("psx/Trip", 1, 100)]);
        menus.with_saves("psx/Trip", VERSION, &NAMES);
        menus
            .press(TO_TRIP)
            .shows(&["  Start new game | Disc 1", "> Continue"]);
        menus.press("A DOWN").shows(&["A Continue,"]);
        menus.press("A").shows(&["PlayStation"]);
        assert_eq!(
            menus.asked(),
            ["play psx/Trip disc 1 pcsx_rearmed 0002-d1-1798110000-pcsx_rearmed.state"]
        );
    }

    #[test]
    fn the_settings_are_kept_before_a_game_starts() {
        let mut menus = TryOut::new(1000, &[("psx/Trip", 1, 100)]);
        menus.with_saves("psx/Trip", VERSION, &NAMES).press(TO_TRIP);
        menus.press("A DOWN A");
        let [.., before, last] = &*menus.requests else {
            panic!("too few requests")
        };
        assert!(matches!(before, Request::SaveSettings(_)), "{before:?}");
        assert!(matches!(last, Request::Play(_)), "{last:?}");
    }

    /// Leaves the game to go on from the second save.
    fn go_on_from_second(menus: &mut TryOut) {
        let folder = test_folder("go-on");
        let id = GameId::new("psx/Trip");
        let saves = menus.menus.world.saves.get(&id).cloned().unwrap();
        choose(&folder, &saves[1]).unwrap();
        menus.menus.go_on_from_chosen(&id, &folder);
        menus.press("");
        remove_folder(&folder).unwrap();
    }

    #[test]
    fn a_save_chosen_while_playing_starts_or_waits_for_its_disc() {
        let mut menus = TryOut::new(1000, &[("psx/Trip", 1, 100)]);
        menus.with_saves("psx/Trip", VERSION, &NAMES).press(TO_TRIP);
        go_on_from_second(&mut menus);
        let play = format!("play psx/Trip disc 1 pcsx_rearmed {}", NAMES[1]);
        assert_eq!(menus.asked(), [play]);
        let mut menus = TryOut::new(1000, &[]);
        menus.with_saves("psx/Trip", VERSION, &NAMES).press(TO_TRIP);
        go_on_from_second(&mut menus);
        menus.shows(&[
            "Continue | Trip",
            "> Today, 11:00 AM",
            "A Unpack and continue",
        ]);
        // The place that was saved on leaving comes first, and the chosen one stays chosen.
        let newest = "0004-d2-1798122500-pcsx_rearmed.auto.state";
        menus.with_saves("psx/Trip", VERSION, &[newest, NAMES[1]]);
        menus.shows(&["> Today, 11:00 AM"]);
    }

    #[test]
    fn deleting_is_asked_and_the_last_one_leads_back_to_the_game() {
        let mut menus = TryOut::new(1000, &[("psx/Trip", 1, 100)]);
        menus.with_saves("psx/Trip", VERSION, &NAMES[..2]);
        menus.press(TO_TRIP).press("A X").shows(&[
            "Delete this save?",
            "10 min ago, disc 2. It can’t be brought back.",
            "> Keep it",
        ]);
        menus
            .press("DOWN A")
            .shows(&["Continue | Trip", "> Today, 11:00 AM"]);
        assert_eq!(menus.asked(), [format!("delete {}", NAMES[0])]);
        menus.press("X DOWN A").shows(&["> Play disc 1"]);
    }
}
