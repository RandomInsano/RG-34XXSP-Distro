//! The discs of a game.

use super::Screen;
use super::make_room::{start, unpacking_time, why_no_room};
use super::page::{Cursor, Page, Pressed, Step, hint, hints};
use super::remove::RemovePage;
use super::view::{Body, ListRow, RowsView};
use super::world::World;
use crate::key::Key;
use crate::library::{Game, GameId};

#[derive(Clone, Debug)]
pub(crate) struct DiscsPage {
    game: GameId,
    cursor: Cursor,
}

impl DiscsPage {
    pub(crate) fn new(game: &GameId, disc: u8) -> Self {
        Self {
            game: game.clone(),
            cursor: Cursor(usize::from(disc).saturating_sub(1)),
        }
    }

    /// The number of the disc the buttons act on.
    fn disc(&self, count: u8) -> u8 {
        let place = self.cursor.within(usize::from(count));
        u8::try_from(place).unwrap_or_default().saturating_add(1)
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let library = world.library.clone();
        let Some(game) = library.game(&self.game) else {
            return Step::Back;
        };
        let (_, count) = world.disc_of(game);
        match self.cursor.press(key, usize::from(count)) {
            Pressed::Back => Step::Back,
            Pressed::Moved => Step::Stay,
            Pressed::Chosen(_) => pick(game, self.disc(count), world),
            Pressed::Other(key) => {
                let disc = self.disc(count);
                if key == Key::X && world.unpacked_discs(&game.id).contains(&disc) {
                    let page = RemovePage::new(&game.id, Some(disc), None);
                    return Step::open(Screen::Remove(page));
                }
                Step::Stay
            }
        }
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let game = world.game(&self.game);
        let (_, count) = game.map_or((1, 1), |game| world.disc_of(game));
        let disc = self.disc(count);
        let row = |disc| {
            let state = game.map_or_else(String::new, |game| state(world, game, disc));
            ListRow::new(format!("Disc {disc}"), state)
        };
        let mut hints = hints("Select");
        if world.unpacked_discs(&self.game).contains(&disc) {
            hints.push(hint("X", "Remove"));
        }
        Page {
            title: "Choose a disc".to_owned(),
            aside: Some(game.map_or_else(String::new, |game| game.title.clone())),
            body: Body::Rows(RowsView {
                rows: (1..=count).map(row).collect(),
                focus: usize::from(disc).saturating_sub(1),
                note: game.map_or_else(String::new, |game| note(world, game, disc)),
                bar: None,
            }),
            hints,
        }
    }
}

/// Before anything is unpacked, this only says where to start.
fn pick(game: &Game, disc: u8, world: &mut World) -> Step {
    let id = &game.id;
    let is_started = world.storage.unpacked.contains_key(id) || world.job(id).is_some();
    let want = world.want(game, disc);
    match want.filter(|_| is_started && !is_there(world, game, disc)) {
        Some(want) => start(world, want),
        None => {
            world.set_disc(id, disc);
            Step::ToGame(None)
        }
    }
}

fn is_there(world: &World, game: &Game, disc: u8) -> bool {
    world.has_disc(game, disc) || world.is_unpacking(&game.id, disc)
}

fn state(world: &World, game: &Game, disc: u8) -> String {
    if world.unpacked_discs(&game.id).contains(&disc) {
        return "Unpacked".to_owned();
    }
    if world.has_disc(game, disc) {
        return String::new();
    }
    if let Some(job) = world.job(&game.id).filter(|job| job.want.disc == disc) {
        return format!("Unpacking, {}%", job.percent());
    }
    let want = world.want(game, disc);
    let time = want.map_or_else(String::new, |want| unpacking_time(world, &want));
    if time.starts_with("About") {
        time + " to unpack"
    } else {
        time
    }
}

fn note(world: &World, game: &Game, disc: u8) -> String {
    if world.plays_as_it_is(game) {
        return String::new();
    }
    let want = world.want(game, disc);
    match want.filter(|want| !is_there(world, game, disc) && !world.plan(want).fits) {
        Some(want) => format!("There isn’t enough room yet. {}", why_no_room(world, &want)),
        None => "Discs you have unpacked stay, so you can go back to them.".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::try_out::TryOut;

    const TO_TRIP: &str = "DOWN RIGHT A A";

    #[test]
    fn discs_are_unpacked_one_at_a_time_and_stay() {
        let mut menus = TryOut::new(1000, &[("psx/Trip", 1, 100)]);
        menus
            .press(TO_TRIP)
            .shows(&["USA, 3 discs", "> Play disc 1", "Disc | 1 of 3"]);
        menus.press("DOWN A").shows(&[
            "> Disc 1 | Unpacked",
            "Disc 2 | About 2 min to unpack",
            "X Remove",
        ]);
        menus
            .press("DOWN A")
            .shows(&["Unpacking disc 2, 0%", "Disc | 2 of 3"]);
        assert_eq!(menus.asked(), ["unpack psx/Trip Trip (USA) disc 2"]);
        menus
            .end(Ok(()))
            .shows(&["> Play disc 2", "Remove from storage | 200 MB"]);
        menus
            .press("DOWN A")
            .shows(&["Disc 1 | Unpacked", "> Disc 2 | Unpacked"]);
    }

    #[test]
    fn a_missing_disc_starts_nothing_before_the_game_is_there() {
        let mut menus = TryOut::new(1000, &[]);
        menus
            .press(TO_TRIP)
            .press("DOWN A DOWN A")
            .shows(&["> Unpack", "Disc | 2 of 3"]);
        assert!(menus.asked().is_empty());
    }

    #[test]
    fn one_disc_can_go() {
        let mut menus = TryOut::new(1000, &[("psx/Trip", 2, 100)]);
        menus.press(TO_TRIP).press("DOWN A X").shows(&[
            "Remove disc 1 from storage?",
            "This frees 100 MB.",
            "> Keep it",
        ]);
        menus
            .press("DOWN A")
            .shows(&["Choose a disc", "> Disc 1 | About"]);
        assert_eq!(menus.asked(), ["remove psx/Trip disc 1"]);
        // The disc that is still there takes its place.
        menus.press("B").shows(&["Play disc 2"]);
    }
}
