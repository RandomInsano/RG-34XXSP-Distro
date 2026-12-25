//! Storage: the games that are unpacked or being unpacked. Also for choosing what has to go for something.

use super::Screen;
use super::game::GamePage;
use super::make_room::Purpose;
use super::page::{Cursor, Page, Pressed, Step, hint, hints, space_used};
use super::remove::RemovePage;
use super::view::{Bar, Body, Hint, ListRow, RowsView};
use super::world::World;
use crate::key::Key;
use crate::library::GameId;
use crate::text;

/// Room to be made by hand.
#[derive(Clone, Debug)]
pub(crate) struct Goal {
    pub(crate) purpose: Purpose,
    /// The bytes that had to go at the start.
    need: u64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct StoragePage {
    goal: Option<Goal>,
    /// By name, as games come and go.
    at: Option<GameId>,
    /// Its place then, for when it has gone.
    cursor: Cursor,
}

impl StoragePage {
    pub(crate) fn to_make_room(purpose: Purpose, world: &World) -> Self {
        let need = purpose.plan(world).over;
        Self {
            goal: Some(Goal { purpose, need }),
            ..Self::default()
        }
    }

    /// Whether choosing by hand makes sense: there is a choice, and it can be enough.
    pub(crate) fn has_choice(purpose: &Purpose, world: &World) -> bool {
        let page = Self::to_make_room(purpose.clone(), world);
        let need = purpose.plan(world).over;
        let games = page.games(world);
        let parts = games.iter().map(|id| match world.job(id) {
            Some(_) => 1,
            None => world.unpacked_discs(id).len(),
        });
        let all = games
            .iter()
            .fold(0_u64, |sum, id| sum.saturating_add(gives(world, id)));
        need > 0
            && parts.fold(0, usize::saturating_add) > 1
            && games.iter().any(|id| world.job(id).is_none())
            && all >= need
    }

    /// The latest first; to make room, in the order they would go.
    fn games(&self, world: &World) -> Vec<GameId> {
        let jobs = world.jobs.iter().map(|job| job.want.game.clone());
        let Some(goal) = &self.goal else {
            let stored = world.stored().into_iter().map(|game| game.id.clone());
            return jobs.chain(stored).collect();
        };
        let (mine, keeps_own) = match &goal.purpose {
            Purpose::Unpack(want) => (Some(&want.game), world.replaced_by(want).is_none()),
            Purpose::Shrink(_) => (None, false),
        };
        let order = world.storage.plays.in_order(&world.storage.unpacked);
        let (own, others): (Vec<_>, Vec<_>) = order
            .into_iter()
            .filter(|id| world.job(id).is_none())
            .partition(|id| Some(id) == mine);
        let own = own.into_iter().filter(|_| keeps_own);
        let jobs = jobs.filter(|id| Some(id) != mine);
        others.into_iter().chain(own).chain(jobs).collect()
    }

    fn place(&self, games: &[GameId]) -> usize {
        let place = games.iter().position(|id| Some(id) == self.at.as_ref());
        place.unwrap_or_else(|| self.cursor.within(games.len()))
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let games = self.games(world);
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
            Pressed::Chosen(_) if self.goal.is_some() => self.clear(&id, world),
            Pressed::Chosen(_) => Step::open(Screen::Game(GamePage::new(&id))),
            Pressed::Other(Key::X) if self.goal.is_none() => remove(&id, world),
            Pressed::Moved | Pressed::Other(_) => Step::Stay,
        }
    }

    fn clear(&self, id: &GameId, world: &mut World) -> Step {
        let Some(goal) = &self.goal else {
            return Step::Stay;
        };
        let is_enough = goal.purpose.plan(world).over == 0;
        if !is_enough && world.job(id).is_none() {
            let page = RemovePage::new(id, None, self.goal.clone());
            return Step::open(Screen::Remove(page));
        }
        if !is_enough {
            world.stop(id);
        }
        if goal.purpose.plan(world).over == 0 {
            return goal.purpose.clone().fulfil(world);
        }
        Step::Stay
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let games = self.games(world);
        let place = self.place(&games);
        let at = games.get(place);
        let over = self.goal.as_ref().map(|goal| goal.purpose.plan(world).over);
        let (title, aside) = match (&self.goal, over) {
            (Some(goal), Some(over)) => (goal_title(world, goal), to_clear(over)),
            _ => ("Storage".to_owned(), space_used(world)),
        };
        let note = if games.is_empty() {
            "Nothing is unpacked yet."
        } else {
            ""
        };
        Page {
            title,
            aside: Some(aside),
            body: Body::Rows(RowsView {
                bar: at.map(|id| self.bar(world, id, over)),
                rows: games.iter().map(|id| row(world, id)).collect(),
                focus: place,
                note: note.to_owned(),
            }),
            hints: self.hints(world, at, over),
        }
    }

    /// How full the space is, or how much of what is needed has gone. What the buttons act on is lit.
    fn bar(&self, world: &World, at: &GameId, over: Option<u64>) -> Bar {
        let lit = gives(world, at);
        let (whole, done, lit) = match (&self.goal, over) {
            (Some(goal), Some(over)) => (goal.need, goal.need.saturating_sub(over), lit),
            _ => {
                let unpacked = world.storage.unpacked.values();
                let used = unpacked.fold(0_u64, |sum, game| sum.saturating_add(game.size()));
                let lit = if world.job(at).is_some() { 0 } else { lit };
                (world.storage.space.limit, used.saturating_sub(lit), lit)
            }
        };
        let share = |bytes: u64| {
            let share = bytes.saturating_mul(1000).checked_div(whole);
            u32::try_from(share.unwrap_or_default().min(1000)).unwrap_or(1000)
        };
        let done = share(done);
        let lit = if lit == 0 { 0 } else { share(lit).max(10) };
        Bar {
            done,
            lit: lit.min(1000_u32.saturating_sub(done)),
        }
    }

    fn hints(&self, world: &World, at: Option<&GameId>, over: Option<u64>) -> Vec<Hint> {
        let Some(id) = at else {
            return vec![hint("B", "Back")];
        };
        let is_busy = world.job(id).is_some();
        match (over, is_busy) {
            (Some(0), _) => hints("Continue"),
            (Some(_), true) => hints("Stop unpacking"),
            (Some(_), false) => hints("Remove"),
            (None, _) => {
                let mut hints = hints("Open");
                hints.push(hint("X", if is_busy { "Cancel" } else { "Remove" }));
                hints
            }
        }
    }
}

fn remove(id: &GameId, world: &mut World) -> Step {
    if world.job(id).is_some() {
        world.stop(id);
        return Step::Stay;
    }
    Step::open(Screen::Remove(RemovePage::new(id, None, None)))
}

/// What removing a game, or stopping it, gives back.
fn gives(world: &World, id: &GameId) -> u64 {
    let unpacked = world.storage.unpacked.get(id);
    let unpacked = unpacked.map_or(0, crate::library::unpacked::Unpacked::size);
    world.job(id).map_or(unpacked, |job| job.size)
}

fn goal_title(world: &World, goal: &Goal) -> String {
    let what = goal.purpose.what(world);
    match goal.purpose {
        Purpose::Unpack(_) => format!("Make room for {what}"),
        Purpose::Shrink(_) => format!("Fit into {what}"),
    }
}

fn to_clear(over: u64) -> String {
    if over == 0 {
        "Enough room now".to_owned()
    } else {
        format!("{} to clear", text::size(over))
    }
}

fn row(world: &World, id: &GameId) -> ListRow {
    let game = world.game(id);
    let title = game.map_or_else(|| id.to_string(), |game| game.title.clone());
    if let Some(job) = world.job(id) {
        let disc = match game.map_or((1, 1), |game| world.disc_of(game)) {
            (_, 1) => String::new(),
            _ => format!(" disc {}", job.want.disc),
        };
        return ListRow::new(title, format!("Unpacking{disc}, {}%", job.percent()));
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

    #[test]
    fn it_lists_what_is_unpacked_and_removes_it() {
        let mut menus = TryOut::new(1000, &[("snes/Beta", 1, 40), ("psx/Trip", 2, 100)]);
        menus.press("X").shows(&[
            "Storage | 240 MB of 1.0 GB used",
            "> Beta | 40 MB",
            "  Trip | 2 discs, 200 MB",
            "done: 200, lit: 40",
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
    fn something_on_its_way_can_be_stopped() {
        let mut menus = TryOut::new(1000, &[("snes/Beta", 1, 40)]);
        menus.press("DOWN A A A B B X");
        menus.shows(&["> Alpha | Unpacking, 0%", "X Cancel"]);
        menus.press("X").shows(&["> Beta"]);
        assert_eq!(menus.asked(), ["stop"]);
    }
}
