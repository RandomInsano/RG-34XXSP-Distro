//! The save states of a game that can be continued, and deleting one.

use super::Screen;
use super::make_room::{start, why_no_room};
use super::page::{Cursor, Page, Pressed, Step, ask, hint, hints, plain, time_in_words};
use super::request::Request;
use super::unpacking::{Stage, Want};
use super::view::{AskView, Body, Row, SavesView};
use super::world::{Start, World};
use crate::key::Key;
use crate::library::{Game, GameId};
use crate::saves::{SaveReason, SaveState};

#[derive(Clone, Debug)]
pub(crate) struct SavesPage {
    game: GameId,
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
    pub(crate) fn new(game: &GameId) -> Self {
        let (game, cursor) = (game.clone(), Cursor::default());
        Self { game, cursor }
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let library = world.library.clone();
        let Some(game) = library.game(&self.game) else {
            return Step::Back;
        };
        let count = world.saves_of(game).count();
        let pressed = self.cursor.press(key, count);
        let save = world.saves_of(game).nth(self.cursor.within(count)).cloned();
        let Some(save) = save else {
            return Step::Back;
        };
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
        let focus = self.cursor.within(saves.len());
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
    let disc = format!("Disc {}", save.name.disc);
    let more = match (discs, save.name.reason) {
        (1, SaveReason::Asked) => String::new(),
        (1, SaveReason::Left) => "Saved when you quit".to_owned(),
        (_, SaveReason::Asked) => disc,
        (_, SaveReason::Left) => format!("{disc}, saved when you quit"),
    };
    Row::new(world.when(save), more)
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
        let disc = match game.map(|game| world.disc_of(game)) {
            None | Some((_, 1)) => String::new(),
            Some(_) => format!(", disc {}", self.save.name.disc),
        };
        let question = AskView {
            title: "Delete this save?".to_owned(),
            text: format!("{when}{disc}. It can’t be brought back."),
            rows: vec![plain("Keep it"), plain("Delete it")],
            focus: self.cursor.within(2),
        };
        ask(game.map_or("", |game| &game.title), question)
    }
}

#[cfg(test)]
mod tests {
    use super::super::try_out::TryOut;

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
