//! Everything unpacked in one list, in the order it would be cleared, with a line where enough is free: what is above it
//! goes, and what is below it stays. The user moves discs across, and the line finds its new place among the others.

use std::collections::HashMap;

use super::make_room::{Purpose, count_of, space_text, title_of};
use super::page::{Cursor, Page, Pressed, Step, hints};
use super::view::{Body, ListRow, RowsView, Sides};
use super::world::World;
use crate::key::Key;
use crate::library::GameId;
use crate::text;

/// Before the discs come the row to leave everything as it is, and the one to go on.
const ACTIONS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Unpacked,
    /// It is being unpacked, or waits for that. It only goes when the user says so.
    Job,
}

type DiscId = (GameId, u8);

/// A disc that can go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unit {
    disc: DiscId,
    pub(crate) size: u64,
    kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Goes,
    Stays,
}

/// Those that the user has put on a side.
type Pins = HashMap<DiscId, Side>;

/// Everything that can go, in the order it would. Of a game with several discs, the one in use is the last.
pub(crate) fn units(world: &World, purpose: &Purpose) -> Vec<Unit> {
    let mine = match purpose {
        Purpose::Unpack(want) => Some(want),
        Purpose::Share(_) => None,
    };
    let own = mine.filter(|want| world.replaced_by(want).is_none());
    let mut units = Vec::new();
    for id in world.clearing_order(purpose) {
        let used = world.game(&id).map_or(1, |game| world.disc_of(game).0);
        let mut discs = discs_of(world, &id);
        discs.sort_by_key(|unit| unit.disc.1 == used);
        units.append(&mut discs);
    }
    if let Some(want) = own {
        let discs = discs_of(world, &want.game).into_iter();
        units.extend(discs.filter(|unit| unit.disc.1 != want.disc));
    }
    let jobs = world.jobs.iter();
    let jobs = jobs.filter(|job| mine.is_none_or(|want| want.game != job.want.game));
    units.extend(jobs.map(|job| Unit {
        disc: (job.want.game.clone(), job.want.disc),
        size: job.size,
        kind: Kind::Job,
    }));
    units
}

fn discs_of(world: &World, id: &GameId) -> Vec<Unit> {
    let unpacked = world.storage.unpacked.get(id);
    let discs = unpacked.into_iter().flat_map(|unpacked| &unpacked.discs);
    let unit = |(disc, size): (&u8, &u64)| Unit {
        disc: (id.clone(), *disc),
        size: *size,
        kind: Kind::Unpacked,
    };
    discs.map(unit).collect()
}

fn sum<'a>(units: impl Iterator<Item = &'a Unit>) -> u64 {
    units.fold(0, |sum, unit| sum.saturating_add(unit.size))
}

/// The same units, those that go first. Says how many those are.
fn divide(units: Vec<Unit>, over: u64, pins: &Pins) -> (Vec<Unit>, usize) {
    let is_pinned = |unit: &Unit, side| pins.get(&unit.disc) == Some(&side);
    let pinned = units.iter().filter(|unit| is_pinned(unit, Side::Goes));
    let mut left = over.saturating_sub(sum(pinned));
    let (mut going, staying): (Vec<_>, Vec<_>) = units.into_iter().partition(|unit| {
        let is_next = left > 0 && unit.kind == Kind::Unpacked && !pins.contains_key(&unit.disc);
        if is_next {
            left = left.saturating_sub(unit.size);
        }
        is_next || is_pinned(unit, Side::Goes)
    });
    let count = going.len();
    going.extend(staying);
    (going, count)
}

/// What the buttons act on.
#[derive(Clone, Debug, PartialEq, Eq)]
enum At {
    Action(usize),
    Disc(DiscId),
}

/// Everything about the list now.
struct List {
    units: Vec<Unit>,
    /// The first of them go.
    going: usize,
    /// How much was needed in all.
    over: u64,
}

impl List {
    /// How much more has to be chosen.
    fn missing(&self) -> u64 {
        self.over.saturating_sub(self.freed())
    }

    fn freed(&self) -> u64 {
        sum(self.units.iter().take(self.going))
    }

    fn count(&self) -> usize {
        ACTIONS.saturating_add(self.units.len())
    }

    fn unit(&self, place: usize) -> Option<(&Unit, Side)> {
        let place = place.checked_sub(ACTIONS)?;
        let side = if place < self.going {
            Side::Goes
        } else {
            Side::Stays
        };
        Some((self.units.get(place)?, side))
    }

    fn at(&self, place: usize) -> At {
        let unit = self.unit(place);
        unit.map_or(At::Action(place), |(unit, _)| At::Disc(unit.disc.clone()))
    }
}

/// The list, and what the user has moved.
#[derive(Clone, Debug)]
pub(crate) struct RoomPage {
    purpose: Purpose,
    pins: Pins,
    /// By name, as rows move.
    at: At,
    /// Its place then, for when it has gone.
    cursor: Cursor,
}

impl RoomPage {
    pub(crate) fn new(purpose: Purpose) -> Self {
        Self {
            purpose,
            pins: Pins::new(),
            at: At::Action(0),
            cursor: Cursor::default(),
        }
    }

    fn list(&self, world: &World) -> List {
        self.list_with(world, &self.pins)
    }

    fn list_with(&self, world: &World, pins: &Pins) -> List {
        let over = self.purpose.plan(world).over;
        let (units, going) = divide(units(world, &self.purpose), over, pins);
        List { units, going, over }
    }

    fn place(&self, list: &List) -> usize {
        match &self.at {
            At::Action(place) => *place,
            At::Disc(disc) => {
                let place = list.units.iter().position(|unit| unit.disc == *disc);
                let place = place.map(|place| place.saturating_add(ACTIONS));
                place.unwrap_or_else(|| self.cursor.within(list.count()))
            }
        }
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let list = self.list(world);
        self.cursor = Cursor(self.place(&list));
        let pressed = self.cursor.press(key, list.count());
        self.at = list.at(self.cursor.0);
        match pressed {
            Pressed::Back | Pressed::Chosen(0) => return Step::Back,
            Pressed::Moved | Pressed::Other(_) => {}
            Pressed::Chosen(1) => return self.go_on(&list, world),
            Pressed::Chosen(place) => {
                if let Some((unit, side)) = list.unit(place) {
                    self.cross(&unit.disc, side, world);
                }
            }
        }
        Step::Stay
    }

    /// Moves a disc to the other side. If it is there without being told to, it may move by itself later.
    fn cross(&mut self, disc: &DiscId, from: Side, world: &World) {
        self.pins.remove(disc);
        let list = self.list(world);
        let place = list.units.iter().position(|unit| unit.disc == *disc);
        let is_going = place.is_some_and(|place| place < list.going);
        match from {
            Side::Goes if is_going => self.pins.insert(disc.clone(), Side::Stays),
            Side::Stays if !is_going => self.pins.insert(disc.clone(), Side::Goes),
            Side::Goes | Side::Stays => None,
        };
    }

    fn go_on(&mut self, list: &List, world: &mut World) -> Step {
        if list.missing() > 0 {
            let first = ACTIONS.saturating_add(list.going);
            if list.unit(first).is_some() {
                self.at = list.at(first);
            }
            return Step::Stay;
        }
        for Unit { disc, kind, .. } in list.units.iter().take(list.going) {
            match kind {
                Kind::Unpacked => world.remove(&disc.0, Some(disc.1)),
                Kind::Job => world.stop(&disc.0),
            }
        }
        self.pins.clear();
        // If the drive has turned out fuller than it was, nothing more goes without another yes.
        if self.purpose.plan(world).over > 0 {
            return Step::Stay;
        }
        self.purpose.clone().go_on(world)
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let list = self.list(world);
        let place = self.place(&list);
        let actions = self.actions(world, &list);
        let discs = (ACTIONS..list.count()).filter_map(|place| list.unit(place));
        let discs = discs.map(|(unit, side)| row(world, unit, side));
        let effect = match list.unit(place) {
            None => "Select",
            Some((_, Side::Goes)) => "Keep",
            Some((unit, Side::Stays)) if unit.kind == Kind::Job => "Stop unpacking",
            Some((_, Side::Stays)) => "Remove",
        };
        Page {
            title: self.title(world),
            aside: Some(format!("{} needed", text::size(list.over))),
            body: Body::Rows(RowsView {
                rows: actions.into_iter().chain(discs).collect(),
                focus: place,
                sides: Some(Sides {
                    before: ACTIONS,
                    going: list.going,
                }),
                ..RowsView::default()
            }),
            hints: hints(effect),
        }
    }

    fn title(&self, world: &World) -> String {
        match &self.purpose {
            Purpose::Unpack(want) if count_of(world, want) > 1 => {
                format!("Make room for disc {}", want.disc)
            }
            Purpose::Unpack(want) => format!("Make room for {}", title_of(world, want)),
            Purpose::Share(share) => format!("Fit into {}", space_text(world, *share)),
        }
    }

    fn actions(&self, world: &World, list: &List) -> [ListRow; ACTIONS] {
        let (no, yes) = match &self.purpose {
            Purpose::Unpack(_) => ("Not now".to_owned(), "Make room and unpack".to_owned()),
            Purpose::Share(share) => {
                let now = space_text(world, world.storage.space.share);
                let new = space_text(world, *share);
                (format!("Keep {now}"), format!("Change to {new}"))
            }
        };
        let no = ListRow::new(no, "");
        if list.missing() > 0 {
            let more = format!("Choose {} more", text::size(list.missing()));
            return [no, ListRow::new(more, "")];
        }
        let frees = match list.going {
            0 => String::new(),
            _ => format!("Frees {}", text::size(list.freed())),
        };
        [no, ListRow::new(yes, frees)]
    }
}

fn row(world: &World, unit: &Unit, side: Side) -> ListRow {
    let (id, disc) = &unit.disc;
    let game = world.game(id);
    let mut label = game.map_or_else(|| id.to_string(), |game| game.title.clone());
    if game.is_some_and(|game| world.disc_of(game).1 > 1) {
        label = format!("{label}, disc {disc}");
    }
    let value = match (unit.kind, side) {
        (Kind::Unpacked, _) => text::size(unit.size),
        (Kind::Job, Side::Goes) => "Stops unpacking".to_owned(),
        (Kind::Job, Side::Stays) => world
            .job(id)
            .map_or_else(String::new, |job| world.stage_text(job, "")),
    };
    ListRow::new(label, value)
}

#[cfg(test)]
mod tests {
    use super::super::try_out::TryOut;

    const TO_ALPHA: &str = "DOWN A A";
    const TO_TRIP: &str = "DOWN RIGHT A A";

    #[test]
    fn nothing_goes_without_a_yes() {
        let mut menus = TryOut::new(100, &[("snes/Beta", 1, 90)]);
        menus.press(TO_ALPHA).press("A").shows(&[
            "Make room for Alpha | 24 MB needed",
            "> Not now",
            "  Make room and unpack | Frees 90 MB",
            "--- goes\n  Beta | 90 MB",
        ]);
        assert!(menus.asked().is_empty());
        menus.press("A").shows(&["> Unpack"]);
        menus.press("A DOWN A").shows(&["Unpacking, 0%"]);
        assert_eq!(
            menus.asked(),
            ["remove snes/Beta", "unpack snes/Alpha Alpha (U) [!] disc 1"]
        );
        assert!(menus.task.as_ref().unwrap().keep.is_empty());
    }

    #[test]
    fn what_goes_can_be_chosen_and_the_line_finds_its_place() {
        let unpacked = [("snes/Beta", 1, 40), ("gb/Card", 1, 50)];
        let mut menus = TryOut::new(100, &unpacked);
        menus
            .press(TO_ALPHA)
            .press("A")
            .shows(&["--- goes\n  Card | 50 MB\n--- stays\n  Beta | 40 MB"]);
        menus.press("DOWN DOWN").shows(&["> Card", "A Keep"]);
        // Kept, so the other one has to go.
        menus.press("A").shows(&[
            "--- goes\n  Beta | 40 MB\n--- stays\n> Card | 50 MB",
            "A Remove",
        ]);
        // Now nothing is left to go by itself.
        menus.press("UP A").shows(&[
            "Choose 24 MB more",
            "--- goes\n--- stays\n  Card | 50 MB\n> Beta | 40 MB",
        ]);
        menus.press("UP UP A").shows(&["> Card"]);
        menus.press("DOWN A").shows(&["Frees 40 MB"]);
        menus.press("UP A").shows(&["Alpha", "Unpacking, 0%"]);
        assert_eq!(
            menus.asked(),
            ["remove snes/Beta", "unpack snes/Alpha Alpha (U) [!] disc 1"]
        );
        assert_eq!(menus.task.as_ref().unwrap().keep.len(), 1);
    }

    #[test]
    fn the_games_own_discs_go_last() {
        let mut menus = TryOut::new(210, &[("psx/Trip", 2, 100)]);
        menus.press(TO_TRIP).press("DOWN A DOWN DOWN A");
        menus.shows(&[
            "Make room for disc 3",
            "--- goes\n  Trip, disc 1 | 100 MB\n--- stays\n  Trip, disc 2 | 100 MB",
        ]);
        menus.press("DOWN A");
        assert_eq!(
            menus.asked(),
            [
                "remove psx/Trip disc 1",
                "unpack psx/Trip Trip (USA) disc 3"
            ]
        );
    }

    #[test]
    fn a_game_on_its_way_goes_only_when_it_is_told_to() {
        let mut menus = TryOut::new(110, &[]);
        menus.press(TO_ALPHA).press("A B B RIGHT A A A");
        menus
            .press("DOWN DOWN DOWN A")
            .shows(&["Choose 24 MB more", "--- stays\n  Alpha | Unpacking, 0%"]);
        menus
            .press("DOWN A")
            .shows(&["> Alpha", "A Stop unpacking"]);
        menus
            .press("A")
            .shows(&["> Alpha | Stops unpacking", "A Keep"]);
        menus.press("UP A");
        assert_eq!(menus.asked(), ["stop", "unpack psx/Trip Trip (USA) disc 1"]);
    }

    #[test]
    fn less_space_is_asked_if_games_have_to_go() {
        let mut menus = TryOut::new(100, &[("snes/Beta", 1, 80)]);
        menus.at_setting("Space for unpacked games");
        menus.shows(&["> Space for unpacked games | 100 MB, 1/8 of the card"]);
        assert!(menus.press("LEFT").asked().is_empty());
        menus.press("A").shows(&[
            "Space for unpacked games | 80 MB used",
            "  50 MB | 1/16 of the card\n> 100 MB | 1/8 of the card",
            "This is the size now.",
        ]);
        menus
            .press("DOWN")
            .shows(&["> 200 MB", "Nothing needs to be cleared."]);
        menus.press("UP UP").shows(&[
            "> 50 MB",
            "30 MB needs to be cleared. You choose which games go.",
        ]);
        menus.press("A B").shows(&["> 50 MB"]);
        menus.press("A").shows(&[
            "Fit into 50 MB | 30 MB needed",
            "> Keep 100 MB",
            "  Change to 50 MB | Frees 80 MB",
        ]);
        menus
            .press("DOWN A")
            .shows(&["> Space for unpacked games | 50 MB, 1/16 of the card"]);
        assert_eq!(menus.asked(), ["remove snes/Beta", "share 16"]);
        menus
            .press("A DOWN A")
            .shows(&["> Space for unpacked games | 100 MB, 1/8"]);
        assert_eq!(menus.asked(), ["share 8"]);
    }
}
