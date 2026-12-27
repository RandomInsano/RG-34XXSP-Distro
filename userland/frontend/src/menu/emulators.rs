//! The emulators for a game, and whether a choice is for all games of the console.

use super::Screen;
use super::page::{Cursor, Page, Pressed, Step, ask, hints, plain};
use super::view::{AskView, Body, ListRow, RowsView};
use super::world::World;
use crate::consoles::Emulator;
use crate::key::Key;
use crate::library::{Game, GameId};
use crate::settings::Topic;

#[derive(Clone, Debug)]
pub(crate) struct EmulatorsPage {
    game: GameId,
    cursor: Cursor,
}

impl EmulatorsPage {
    pub(crate) fn new(game: &Game, world: &World) -> Self {
        let used = world.emulator_of(game);
        let mut emulators = world.emulators(game.console).into_iter();
        let place = emulators.position(|emulator| Some(emulator) == used);
        Self {
            game: game.id.clone(),
            cursor: Cursor(place.unwrap_or_default()),
        }
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let library = world.library.clone();
        let Some(game) = library.game(&self.game) else {
            return Step::Back;
        };
        let emulators = world.emulators(game.console);
        let place = match self.cursor.press(key, emulators.len()) {
            Pressed::Back => return Step::Back,
            Pressed::Moved | Pressed::Other(_) => return Step::Stay,
            Pressed::Chosen(place) => place,
        };
        let Some(emulator) = emulators.get(place).copied() else {
            return Step::Stay;
        };
        if Some(emulator) == world.emulator_of(game) {
            return Step::Back;
        }
        if Some(emulator) == world.usual_emulator(game.console) {
            world.settings.forget(Topic::Emulator, game.id.as_str());
            world.troubles.remove(&game.id);
            return Step::Back;
        }
        Step::open(Screen::EmulatorScope(ScopePage {
            game: game.id.clone(),
            emulator,
            cursor: Cursor::default(),
        }))
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let game = world.game(&self.game);
        let rows = game.map_or_else(Vec::new, |game| rows(world, game));
        Page {
            title: "Emulator".to_owned(),
            aside: Some(game.map_or_else(String::new, |game| game.title.clone())),
            body: Body::Rows(RowsView {
                focus: self.cursor.within(rows.len()),
                rows,
                note: "Save states only load in the emulator that made them.".to_owned(),
                ..RowsView::default()
            }),
            hints: hints("Select"),
        }
    }
}

fn rows(world: &World, game: &Game) -> Vec<ListRow> {
    let usual = world.usual_emulator(game.console);
    let used = world.emulator_of(game);
    let emulators = world.emulators(game.console);
    let first = emulators.first().copied();
    let value = |emulator| {
        if emulator == usual {
            format!("Default for {}", game.console.name)
        } else if emulator == used {
            "This game".to_owned()
        } else if emulator == first {
            "Recommended".to_owned()
        } else {
            String::new()
        }
    };
    let rows = emulators.iter();
    rows.map(|emulator| ListRow::new(emulator.name, value(Some(*emulator))))
        .collect()
}

/// For this game only, or for all of them?
#[derive(Clone, Debug)]
pub(crate) struct ScopePage {
    game: GameId,
    emulator: &'static Emulator,
    cursor: Cursor,
}

impl ScopePage {
    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let library = world.library.clone();
        let Some(game) = library.game(&self.game) else {
            return Step::Back;
        };
        let (id, emulator) = (game.id.as_str(), self.emulator.id);
        match self.cursor.press(key, 2) {
            Pressed::Back => return Step::Back,
            Pressed::Moved | Pressed::Other(_) => return Step::Stay,
            Pressed::Chosen(0) => world.settings.set(Topic::Emulator, id, emulator),
            Pressed::Chosen(_) => {
                world.settings.forget(Topic::Emulator, id);
                let console = game.console.id;
                world
                    .settings
                    .set(Topic::ConsoleEmulator, console, emulator);
            }
        }
        world.troubles.remove(&game.id);
        Step::ToGame(None)
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let game = world.game(&self.game);
        let console = game.map_or("", |game| game.console.name);
        let title = game.map_or("", |game| &game.title);
        let question = AskView {
            title: format!("Use {} for every {console} game?", self.emulator.name),
            text: "You can keep it to this game, or make it the default. Games with an emulator of their own keep it."
                .to_owned(),
            rows: vec![
                plain("Only this game"),
                plain(format!("Every {console} game")),
            ],
            focus: self.cursor.within(2),
        };
        ask(title, question)
    }
}

#[cfg(test)]
mod tests {
    use super::super::try_out::TryOut;

    #[test]
    fn a_choice_is_for_one_game_or_for_all() {
        let mut menus = TryOut::new(1000, &[("snes/Alpha", 1, 30)]);
        menus.press("DOWN A A DOWN A").shows(&[
            "Emulator | Alpha",
            "> Snes9x 2010 | Default for Super Nintendo",
            "  Snes9x\n",
        ]);
        menus.press("DOWN A").shows(&[
            "Use Snes9x for every Super Nintendo game?",
            "> Only this game",
        ]);
        menus.press("A").shows(&["> Play", "Emulator | Snes9x\n"]);
        menus.press("DOWN A").shows(&["> Snes9x | This game"]);
        // Back to the default needs no question.
        menus.press("UP A").shows(&["> Emulator | Snes9x 2010"]);
        menus
            .press("A DOWN A DOWN A B RIGHT A")
            .shows(&["Beta", "Emulator | Snes9x\n"]);
    }
}
