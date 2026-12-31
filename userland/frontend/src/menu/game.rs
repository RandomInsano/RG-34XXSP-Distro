//! The page of a game.

use super::Screen;
use super::discs::DiscsPage;
use super::emulators::EmulatorsPage;
use super::make_room::{start, unpacking_time, why_no_room};
use super::page::{Cursor, Page, Pressed, Step, hint, hints, minutes};
use super::remove::RemovePage;
use super::request::Trouble;
use super::saves::SavesPage;
use super::unpacking::Job;
use super::versions::VersionsPage;
use super::view::{Body, GameView, Progress, Row};
use super::world::{Notice, Start, World};
use crate::key::Key;
use crate::library::{Game, GameId, Source};
use crate::text;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Play,
    Continue,
    Watch,
    Unpack,
    StartWhenReady,
    Disc,
    Version,
    Emulator,
    Remove,
    Cancel,
}

#[derive(Clone, Debug)]
pub(crate) struct GamePage {
    pub(crate) game: GameId,
    /// By name, as what can be done changes when unpacking ends. None: where it starts.
    focus: Option<Action>,
}

type Actions = Vec<(Action, Row)>;

impl GamePage {
    pub(crate) fn new(game: &GameId) -> Self {
        let (game, focus) = (game.clone(), None);
        Self { game, focus }
    }

    /// Starts again at what is most likely wanted now.
    pub(crate) fn land(&mut self) {
        self.focus = None;
    }

    /// Starting a new game is listed first, but the buttons begin on going on with the last one.
    fn place(&self, actions: &Actions) -> Cursor {
        let place = |action| actions.iter().position(|(other, _)| *other == action);
        let own = self.focus.and_then(place);
        let last = || place(Action::Continue);
        Cursor(own.or_else(last).unwrap_or_default())
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let library = world.library.clone();
        let Some(game) = library.game(&self.game) else {
            return Step::Back;
        };
        let actions = actions(world, game);
        let mut cursor = self.place(&actions);
        match cursor.press(key, actions.len()) {
            Pressed::Back => return Step::Back,
            Pressed::Other(_) => return Step::Stay,
            Pressed::Moved | Pressed::Chosen(_) => {}
        }
        self.focus = actions.get(cursor.0).map(|(action, _)| *action);
        match self.focus.filter(|_| key == Key::A) {
            Some(action) => self.run(action, game, world),
            None => Step::Stay,
        }
    }

    fn run(&mut self, action: Action, game: &Game, world: &mut World) -> Step {
        let id = &game.id;
        let (disc, _) = world.disc_of(game);
        match action {
            Action::Play => world.play(id, disc, None),
            Action::Watch => world.watch(id, disc),
            Action::Unpack => {
                self.focus = None;
                let want = world.want(game, disc);
                return want.map_or(Step::Stay, |want| start(world, want));
            }
            Action::StartWhenReady => start_other_way(world, id),
            Action::Cancel => {
                self.focus = None;
                world.stop(id);
            }
            Action::Continue => return Step::open(Screen::Saves(SavesPage::new(id, None))),
            Action::Disc => return Step::open(Screen::Discs(DiscsPage::new(id, disc))),
            Action::Version => {
                return Step::open(Screen::Versions(VersionsPage::new(id, world)));
            }
            Action::Emulator => {
                return Step::open(Screen::Emulators(EmulatorsPage::new(game, world)));
            }
            Action::Remove => return Step::open(Screen::Remove(RemovePage::new(id, None))),
        }
        Step::Stay
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let Some(game) = world.game(&self.game) else {
            return gone();
        };
        let actions = actions(world, game);
        let job = world.job(&game.id);
        let mut hints = hints("Select");
        if matches!(world.notice, Some(Notice::Failed(_))) {
            hints.push(hint("START", "See why"));
        }
        let mut tile = world.tile(game);
        tile.progress = None;
        Page {
            title: game.console.name.to_owned(),
            aside: job.is_some().then(String::new),
            body: Body::Game(GameView {
                tile,
                version: version_line(world, game),
                copy: world.copy_of(game),
                problem: problem(world, game),
                progress: job.map(|job| progress(world, game, job)),
                focus: self.place(&actions).0,
                rows: actions.into_iter().map(|(_, row)| row).collect(),
                room: room(world, game),
                is_ready: world.has_disc(game, world.disc_of(game).0),
            }),
            hints,
        }
    }
}

/// Said when a game's files are taken away while its page is open.
fn gone() -> Page {
    Page {
        title: "This game is gone".to_owned(),
        aside: None,
        body: Body::Text("Its file is no longer on the games drive.".to_owned()),
        hints: vec![hint("B", "Back")],
    }
}

fn version_line(world: &World, game: &Game) -> String {
    let label = world.used_version(game);
    let mut line = label.map_or_else(String::new, |version| version.traits.label.clone());
    if let (_, count @ 2..) = world.disc_of(game) {
        line += &format!(", {count} discs");
    }
    let count = game.versions.len();
    let is_ours = !world.is_version_chosen(game) && !world.storage.unpacked.contains_key(&game.id);
    if count > 1 && is_ours && world.copy_of(game).is_none() {
        line += &format!(", best of {count} versions");
    }
    line
}

fn progress(world: &World, game: &Game, job: &Job) -> Progress {
    let disc = match world.disc_of(game) {
        (_, 1) => String::new(),
        _ => format!(" disc {}", job.want.disc),
    };
    Progress {
        what: world.stage_text(job, &disc),
        left: match world.seconds_left(job) {
            0..60 => "Under a minute".to_owned(),
            seconds => minutes(seconds, ""),
        },
        percent: job.percent(),
    }
}

/// Said before unpacking if there is no way that it fits.
fn room(world: &World, game: &Game) -> String {
    let (disc, _) = world.disc_of(game);
    let is_coming = world.has_disc(game, disc) || world.is_unpacking(&game.id, disc);
    let want = world.want(game, disc).filter(|_| !is_coming);
    let want = want.filter(|want| !world.plan(want).fits);
    want.map_or_else(String::new, |want| {
        format!("There isn’t enough room yet. {}", why_no_room(world, &want))
    })
}

fn actions(world: &World, game: &Game) -> Actions {
    let (disc, _) = world.disc_of(game);
    let mut actions = if world.has_disc(game, disc) {
        let has_movie = |source: &Source| source.movie.is_some();
        let has_movie = world.source(game, disc).is_some_and(has_movie);
        let watch = (Action::Watch, Row::new("Watch speedrun", ""));
        let mut actions = to_play(world, game);
        actions.extend(has_movie.then_some(watch));
        actions
    } else if world.is_unpacking(&game.id, disc) {
        let start = match world.job(&game.id).and_then(|job| job.want.save.as_ref()) {
            Some((_, start)) => Row::new("Continue when ready", start.text()),
            None => Row::new("Start when ready", world.start.text()),
        };
        vec![(Action::StartWhenReady, start)]
    } else {
        to_unpack(world, game)
    };
    actions.extend(choices(world, game));
    if world.is_unpacking(&game.id, disc) {
        actions.push((Action::Cancel, Row::new("Cancel unpacking", "")));
    } else if world.has_disc(game, disc)
        && let Some(unpacked) = world.storage.unpacked.get(&game.id)
    {
        let size = text::size(unpacked.size());
        actions.push((Action::Remove, Row::new("Remove from storage", size)));
    }
    actions
}

fn to_play(world: &World, game: &Game) -> Actions {
    let (disc, count) = world.disc_of(game);
    let disc = |start: &str| {
        if count > 1 {
            format!("{start}{disc}")
        } else {
            String::new()
        }
    };
    if let Some(row) = last_save(world, game) {
        let new = Row::new("Start new game", disc("Disc "));
        return vec![(Action::Play, new), (Action::Continue, row)];
    }
    let label = format!("Play{}", disc(" disc "));
    vec![(Action::Play, Row::new(label, ""))]
}

fn to_unpack(world: &World, game: &Game) -> Actions {
    let (disc, _) = world.disc_of(game);
    let label = match (unpacking_failed(world, &game.id), world.start) {
        (true, _) => "Try again",
        (false, Start::WhenReady) => "Unpack and play",
        (false, Start::ByHand) => "Unpack",
    };
    let time = world.want(game, disc);
    let time = time.map_or_else(String::new, |want| unpacking_time(world, &want));
    let mut actions = vec![(Action::Unpack, Row::new(label, time))];
    actions.extend(last_save(world, game).map(|row| (Action::Continue, row)));
    actions
}

fn last_save(world: &World, game: &Game) -> Option<Row> {
    let save = world.saves_of(game).next()?;
    let when = world.when(save);
    let value = match world.disc_of(game) {
        (_, 1) => when,
        _ => format!("Disc {}, {when}", save.name.disc),
    };
    Some(Row::new("Continue", value))
}

/// The disc, the version and the emulator, where there is a choice.
fn choices(world: &World, game: &Game) -> Actions {
    let mut choices = Vec::new();
    if let (disc, count @ 2..) = world.disc_of(game) {
        choices.push((Action::Disc, Row::new("Disc", format!("{disc} of {count}"))));
    }
    if let count @ 2.. = game.versions.len() {
        let is_decided =
            world.storage.unpacked.contains_key(&game.id) || world.job(&game.id).is_some();
        let label = if is_decided {
            "Change version"
        } else {
            "Choose version"
        };
        let row = Row::new(label, format!("{count} available"));
        choices.push((Action::Version, row));
    }
    if world.emulators(game.console).len() > 1
        && let Some(emulator) = world.emulator_of(game)
    {
        choices.push((Action::Emulator, Row::new("Emulator", emulator.name)));
    }
    choices
}

fn start_other_way(world: &mut World, id: &GameId) {
    let mut jobs = world.jobs.iter_mut();
    let job = jobs.find(|job| job.want.game == *id);
    if let Some((_, start)) = job.and_then(|job| job.want.save.as_mut()) {
        *start = start.other();
    } else {
        world.start = world.start.other();
    }
}

fn unpacking_failed(world: &World, game: &GameId) -> bool {
    match world.troubles.get(game) {
        Some(Trouble::Damaged | Trouble::NoRoom | Trouble::CannotWrite) => true,
        Some(
            Trouble::Cancelled
            | Trouble::NeedsBios
            | Trouble::NotAccepted
            | Trouble::SaveUnreadable
            | Trouble::MovieRefused
            | Trouble::MovieForOther
            | Trouble::NoEmulator
            | Trouble::Crashed
            | Trouble::Frozen,
        )
        | None => false,
    }
}

/// What went wrong, and what to do about it.
fn problem(world: &World, game: &Game) -> Option<(String, String)> {
    let trouble = world.troubles.get(&game.id)?;
    let what = what_happened(*trouble);
    let mut help = what_to_do(*trouble).replace("FILE", game.console.bios.unwrap_or_default());
    let has_others = world.emulators(game.console).len() > 1;
    let is_about_game = !matches!(
        trouble,
        Trouble::SaveUnreadable | Trouble::MovieRefused | Trouble::MovieForOther
    );
    if has_others && is_about_game && !unpacking_failed(world, &game.id) {
        help += " Another emulator may do better with it.";
    }
    Some((what.to_owned(), help))
}

const fn what_happened(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::Damaged => "This archive can’t be unpacked.",
        Trouble::NoRoom => "There isn’t enough room to unpack this.",
        Trouble::CannotWrite => "The games drive didn’t take it.",
        Trouble::NeedsBios => "This game needs a file to run.",
        Trouble::NotAccepted => "The emulator can’t open this game.",
        Trouble::SaveUnreadable => "This save can’t be loaded.",
        Trouble::MovieRefused => "This speedrun can’t be played.",
        Trouble::MovieForOther => "This speedrun is for another version.",
        Trouble::NoEmulator => "The emulator doesn’t start.",
        Trouble::Crashed => "The game stopped by itself.",
        Trouble::Frozen => "The game froze and was closed.",
        Trouble::Cancelled => "Unpacking was stopped.",
    }
}

/// FILE stands for the file that the console needs.
const fn what_to_do(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::Damaged => {
            "It’s damaged, or a kind the handheld can’t read. Copy it to the games drive again."
        }
        Trouble::NoRoom => "Give unpacked games more space in Settings, or free some on the card.",
        Trouble::CannotWrite => "Check on a computer whether the drive is full or damaged.",
        Trouble::NeedsBios => "Copy FILE to the bios folder on the games drive.",
        Trouble::NotAccepted => "Its file may be damaged.",
        Trouble::SaveUnreadable => "Choose another save, or start the game from the beginning.",
        Trouble::MovieRefused => {
            "It has to be an SMV file for one player, recorded from switching the console on."
        }
        Trouble::MovieForOther => "Choose the version of the game that it was recorded with.",
        Trouble::NoEmulator => "The system may need to be written to the card again.",
        Trouble::Crashed | Trouble::Frozen => "Your saves are kept.",
        Trouble::Cancelled => "",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::super::request::{Event, Trouble};
    use super::super::try_out::TryOut;
    use crate::copies::Finding;
    use crate::library::GameId;

    const TO_ALPHA: &str = "DOWN A A";

    #[test]
    fn a_game_is_unpacked_and_then_played() {
        let mut menus = TryOut::new(1000, &[]);
        menus.press(TO_ALPHA).shows(&[
            "Alpha | USA",
            "> Unpack | Ready in seconds",
            "Emulator | Snes9x 2010",
        ]);
        menus
            .press("A")
            .shows(&["Unpacking, 0%", "> Start when ready | Off"]);
        assert_eq!(menus.asked(), ["unpack snes/Alpha Alpha (U) [!] disc 1"]);
        menus
            .progress(15)
            .shows(&["Unpacking, 50%", "Under a minute"]);
        menus.end(Ok(())).shows(&[
            "Super Nintendo |",
            "> Play\n",
            "Remove from storage | 30 MB",
        ]);
        menus.press("A");
        assert_eq!(menus.asked(), ["play snes/Alpha disc 1 snes9x2010"]);
    }

    #[test]
    fn it_can_start_when_it_is_ready_but_only_if_its_page_is_open() {
        let mut menus = TryOut::new(1000, &[]);
        menus.press(TO_ALPHA).press("A A").end(Ok(()));
        assert_eq!(menus.asked(), ["play snes/Alpha disc 1 snes9x2010"]);
        let mut menus = TryOut::new(1000, &[]);
        menus.press(TO_ALPHA).press("A A B").end(Ok(()));
        assert!(menus.asked().is_empty());
        menus.shows(&["Super Nintendo | Alpha is ready"]);
        menus.press("A B").shows(&["Super Nintendo |"]);
    }

    #[test]
    fn a_failure_is_told_and_explained() {
        let mut menus = TryOut::new(1000, &[]);
        menus
            .press(TO_ALPHA)
            .press("A B")
            .end(Err(Trouble::Damaged));
        menus.shows(&["Couldn’t unpack Alpha", "START See why"]);
        menus
            .press("START")
            .shows(&["This archive can’t be unpacked.", "> Try again"]);
        menus.press("A").shows(&["Unpacking, 0%", "None"]);
        menus
            .end(Err(Trouble::NoRoom))
            .shows(&["There isn’t enough room to unpack this."]);
        menus.press("B").shows(&["Super Nintendo |", "Alpha;"]);
    }

    #[test]
    fn a_game_that_is_there_is_looked_up_once_for_each_version() {
        let mut menus = TryOut::new(1000, &[("snes/Alpha", 1, 30)]);
        menus.menus.set_lists(HashSet::from(["snes".to_owned()]));
        assert_eq!(menus.menus.check(), None);
        menus
            .press(TO_ALPHA)
            .shows(&["Alpha | USA | Checking locally… 0%"]);
        let check = menus.menus.check().unwrap();
        menus.menus.handle(Event::Checking(check.clone(), 42));
        menus.shows(&["Alpha | USA | Checking locally… 42%"]);
        assert_eq!(check.version, "Alpha (U) [!]");
        menus.press("POWER");
        assert_eq!(menus.menus.check(), None);
        menus.press("B");
        let found = Event::Checked(check.clone(), Some(Finding::Verified));
        menus.menus.handle(found);
        menus.shows(&["Alpha | USA | Verified copy"]);
        // It is read again at every visit, so that it is in memory.
        assert_eq!(menus.menus.check(), Some(check));
        menus.press("B");
        assert_eq!(menus.menus.check(), None);
    }

    #[test]
    fn what_cannot_be_looked_up_is_not_talked_about() {
        let mut menus = TryOut::new(1000, &[("snes/Alpha", 1, 30)]);
        menus.menus.set_lists(HashSet::from(["snes".to_owned()]));
        menus.press(TO_ALPHA);
        let check = menus.menus.check().unwrap();
        menus.menus.handle(Event::Checked(check, None));
        menus.shows(&["Alpha | USA\n"]);
        menus.menus.set_lists(HashSet::new());
        assert_eq!(menus.menus.check(), None);
    }

    #[test]
    fn a_speedrun_beside_the_game_can_be_watched() {
        let mut menus = TryOut::new(1000, &[("snes/Beta", 1, 30)]);
        menus
            .press("DOWN A RIGHT A")
            .shows(&["Beta | USA", "> Play\n", "Watch speedrun\n"]);
        menus.press("DOWN A");
        assert_eq!(menus.asked(), ["watch snes/Beta disc 1 snes9x2010"]);
        let trouble = Event::GameEnded(GameId::new("snes/Beta"), Err(Trouble::MovieForOther));
        menus.menus.handle(trouble);
        menus.shows(&["This speedrun is for another version.", "Watch speedrun"]);
    }

    #[test]
    fn stopping_leaves_nothing_behind() {
        let mut menus = TryOut::new(1000, &[]);
        menus.press(TO_ALPHA).press("A UP DOWN DOWN");
        menus.shows(&["> Cancel unpacking"]);
        menus.press("A").shows(&["> Unpack |"]);
        assert_eq!(menus.asked(), ["stop"]);
        // What a stopped job still says does not matter.
        menus.end(Ok(())).shows(&["> Unpack |"]);
    }
}
