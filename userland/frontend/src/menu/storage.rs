//! Storage: the games that are unpacked or being unpacked.

use super::Screen;
use super::game::GamePage;
use super::page::{Cursor, Page, Pressed, Step, hint, hints, space_used};
use super::remove::RemovePage;
use super::view::{Bar, Body, Hint, ListRow, RowsView};
use super::world::World;
use crate::key::Key;
use crate::library::GameId;
use crate::library::unpacked::Unpacked;
use crate::text;

#[derive(Clone, Debug, Default)]
pub(crate) struct StoragePage {
    /// By name, as games come and go.
    at: Option<GameId>,
    /// Its place then, for when it has gone.
    cursor: Cursor,
}

impl StoragePage {
    /// The latest first.
    fn games(world: &World) -> Vec<GameId> {
        let jobs = world.jobs.iter().map(|job| job.want.game.clone());
        let stored = world.stored().into_iter().map(|game| game.id.clone());
        jobs.chain(stored).collect()
    }

    fn place(&self, games: &[GameId]) -> usize {
        let place = games.iter().position(|id| Some(id) == self.at.as_ref());
        place.unwrap_or_else(|| self.cursor.within(games.len()))
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let games = Self::games(world);
        self.cursor = Cursor(self.place(&games));
        let pressed = self.cursor.press(key, games.len());
        self.at = games.get(self.cursor.0).cloned();
        let Some(id) = self.at.clone() else {
            return match pressed {
                Pressed::Back => Step::Back,
                Pressed::Chosen(_) | Pressed::Moved | Pressed::Other(_) => Step::Stay,
            };
        };
        match pressed {
            Pressed::Back => Step::Back,
            Pressed::Chosen(_) => Step::open(Screen::Game(GamePage::new(&id))),
            Pressed::Other(Key::X) => remove(&id, world),
            Pressed::Moved | Pressed::Other(_) => Step::Stay,
        }
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let games = Self::games(world);
        let place = self.place(&games);
        let at = games.get(place);
        let note = if games.is_empty() {
            "Nothing is unpacked yet."
        } else {
            ""
        };
        Page {
            title: "Storage".to_owned(),
            aside: Some(space_used(world)),
            body: Body::Rows(RowsView {
                bar: at.map(|id| bar(world, &games, id)),
                rows: games.iter().map(|id| row(world, id)).collect(),
                focus: place,
                note: note.to_owned(),
                ..RowsView::default()
            }),
            hints: hints_for(world, at),
        }
    }
}

/// How full the space is, with the games in the order of the list. What the buttons act on is lit.
fn bar(world: &World, games: &[GameId], at: &GameId) -> Bar {
    let unpacked = |id: &GameId| world.storage.unpacked.get(id).map_or(0, Unpacked::size);
    let sum = |ids: &[GameId]| ids.iter().map(unpacked).fold(0, u64::saturating_add);
    let share = |bytes: u64| {
        let share = bytes.saturating_mul(1000);
        let share = share.checked_div(world.storage.space.limit);
        u32::try_from(share.unwrap_or_default().min(1000)).unwrap_or(1000)
    };
    let before = games.split(|id| id == at).next().unwrap_or_default();
    let used = share(sum(games));
    let from = share(sum(before));
    let lit = match unpacked(at) {
        0 => 0,
        // A small game can be seen too.
        size => share(size).max(10),
    };
    Bar { used, from, lit }
}

fn hints_for(world: &World, at: Option<&GameId>) -> Vec<Hint> {
    let Some(id) = at else {
        return vec![hint("B", "Back")];
    };
    let is_busy = world.job(id).is_some();
    let mut hints = hints("Open");
    hints.push(hint("X", if is_busy { "Cancel" } else { "Remove" }));
    hints
}

fn remove(id: &GameId, world: &mut World) -> Step {
    if world.job(id).is_some() {
        world.stop(id);
        return Step::Stay;
    }
    Step::open(Screen::Remove(RemovePage::new(id, None)))
}

/// What removing a game, or stopping it, gives back.
fn gives(world: &World, id: &GameId) -> u64 {
    let unpacked = world.storage.unpacked.get(id);
    let unpacked = unpacked.map_or(0, Unpacked::size);
    world.job(id).map_or(unpacked, |job| job.size)
}

fn row(world: &World, id: &GameId) -> ListRow {
    let game = world.game(id);
    let title = game.map_or_else(|| id.to_string(), |game| game.title.clone());
    if let Some(job) = world.job(id) {
        let disc = match game.map_or((1, 1), |game| world.disc_of(game)) {
            (_, 1) => String::new(),
            _ => format!(" disc {}", job.want.disc),
        };
        return ListRow::new(title, world.stage_text(job, &disc));
    }
    let size = text::size(gives(world, id));
    let value = match world.unpacked_discs(id).len() {
        0 | 1 => size,
        count => format!("{count} discs, {size}"),
    };
    ListRow::new(title, value)
}

#[cfg(test)]
mod tests {
    use super::super::try_out::TryOut;
    use crate::idle::RestJob;

    #[test]
    fn it_lists_what_is_unpacked_and_removes_it() {
        let mut menus = TryOut::new(1000, &[("snes/Beta", 1, 40), ("psx/Trip", 2, 100)]);
        menus.press("X").shows(&[
            "Storage | 240 MB of 1.0 GB used",
            "> Beta | 40 MB",
            "  Trip | 2 discs, 200 MB",
            "used: 240, from: 0, lit: 40",
        ]);
        menus.press("DOWN X").shows(&[
            "Remove which discs from storage?",
            "> Keep them",
            "  Remove disc 1 | 100 MB",
            "  Remove both discs | 200 MB",
        ]);
        menus.press("UP DOWN DOWN DOWN DOWN A").shows(&["> Beta"]);
        assert_eq!(menus.asked(), ["remove psx/Trip"]);
        menus
            .press("X DOWN A")
            .shows(&["Nothing is unpacked yet.", "[B Back]"]);
    }

    #[test]
    fn games_are_unpacked_in_the_order_they_were_asked_for() {
        let mut menus = TryOut::new(1000, &[]);
        // Alpha takes 5 seconds; Trip comes after it and takes 100.
        menus.press("DOWN A A A B B");
        let first = menus.task.clone();
        menus.press("RIGHT A A").shows(&["> Unpack | About 2 min"]);
        menus.press("A").shows(&[
            "Waiting to unpack disc 1",
            "> Start when ready",
            "Cancel unpacking",
        ]);
        menus.press("B B UP X").shows(&[
            "> Alpha | Unpacking, 0%",
            "  Trip | Waiting to unpack disc 1",
        ]);
        menus.press("B DOWN").shows(&["| Unpacking 0%, 1 waiting"]);
        let job = RestJob::Underway("Unpacking 2 games".to_owned(), 0);
        assert_eq!(menus.menus.rest_job(), Some(job));
        menus.task = first;
        menus.end(Ok(())).press("X");
        menus.shows(&["> Trip | Unpacking disc 1, 0%", "  Alpha | 30 MB"]);
        let job = RestJob::Underway("Unpacking Trip, disc 1".to_owned(), 0);
        assert_eq!(menus.menus.rest_job(), Some(job));
        menus.press("X");
        let job = RestJob::Ready("Alpha is ready".to_owned());
        assert_eq!(menus.menus.rest_job(), Some(job));
    }

    #[test]
    fn something_on_its_way_can_be_stopped() {
        let mut menus = TryOut::new(1000, &[("snes/Beta", 1, 40)]);
        menus.press("DOWN A A A B B X");
        menus.shows(&["> Alpha | Unpacking, 0%", "X Cancel"]);
        menus.press("X").shows(&["> Beta"]);
        assert_eq!(menus.asked(), ["stop"]);
    }
}
