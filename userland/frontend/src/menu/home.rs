//! The home screen: a row of recent games, and the consoles in two rows below.

use super::Screen;
use super::console::ConsolePage;
use super::game::GamePage;
use super::page::{Page, Step, hint};
use super::search::Search;
use super::settings::SettingsPage;
use super::storage::StoragePage;
use super::view::{Body, ConsoleCard, Hint, HomeFocus, HomeView};
use super::world::{Knowledge, Notice, World};
use crate::consoles::{Console, console};
use crate::key::Key;
use crate::library::GameId;
use crate::text;

const RECENT_MAX: usize = 10;
/// The consoles stand in columns of this many.
const COLUMN: usize = 2;
/// Columns of consoles and tiles that fit next to each other.
const ACROSS: usize = 4;

/// What the buttons act on, by name: the recent games change while this screen is open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum At {
    /// The first recent game, or else the first console.
    #[default]
    Start,
    Recent(GameId),
    Console(&'static str),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Home {
    at: At,
    /// The console the buttons acted on last, to come back to.
    console: Option<&'static str>,
}

struct Choices {
    recent: Vec<GameId>,
    consoles: Vec<&'static Console>,
}

impl Choices {
    fn of(world: &World) -> Self {
        let recent = world.recent().into_iter().take(RECENT_MAX);
        let consoles = world.consoles().into_iter();
        Self {
            recent: recent.map(|game| game.id.clone()).collect(),
            consoles: consoles.map(|(console, _)| console).collect(),
        }
    }

    fn console(&self, id: &str) -> Option<usize> {
        self.consoles.iter().position(|console| console.id == id)
    }
}

impl Home {
    /// What it takes to come back to the same place.
    pub(crate) fn kept(&self) -> String {
        match &self.at {
            At::Start => "home".to_owned(),
            At::Recent(game) => format!("home recent {game}"),
            At::Console(console) => format!("home console {console}"),
        }
    }

    pub(crate) fn from_kept(text: &str) -> Self {
        let at = match text.split_once(' ') {
            Some(("recent", game)) => At::Recent(GameId::new(game)),
            Some(("console", id)) => console(id).map_or(At::Start, |known| At::Console(known.id)),
            _ => At::Start,
        };
        Self { at, console: None }
    }

    fn focus(&self, choices: &Choices) -> HomeFocus {
        let found = match &self.at {
            At::Start => None,
            At::Recent(id) => {
                let place = choices.recent.iter().position(|game| game == id);
                place.map(HomeFocus::Recent)
            }
            At::Console(id) => choices.console(id).map(HomeFocus::Console),
        };
        found.unwrap_or(if choices.recent.is_empty() {
            HomeFocus::Console(0)
        } else {
            HomeFocus::Recent(0)
        })
    }

    fn go(&mut self, focus: HomeFocus, choices: &Choices) {
        match focus {
            HomeFocus::Recent(place) => {
                if let Some(id) = choices.recent.get(place) {
                    self.at = At::Recent(id.clone());
                }
            }
            HomeFocus::Console(place) => {
                if let Some(console) = choices.consoles.get(place) {
                    self.at = At::Console(console.id);
                    self.console = Some(console.id);
                }
            }
        }
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        if key == Key::Y {
            return Step::open(Screen::Settings(SettingsPage::new(world)));
        }
        let choices = Choices::of(world);
        if choices.consoles.is_empty() {
            return Step::Stay;
        }
        let focus = self.focus(&choices);
        if key == Key::X {
            Step::open(Screen::Storage(StoragePage::default()))
        } else if key == Key::Select {
            Step::open(Screen::Search(Search::default()))
        } else if key == Key::A {
            self.go(focus, &choices);
            open(focus, &choices)
        } else {
            self.go(self.moved(key, focus, &choices), &choices);
            Step::Stay
        }
    }

    fn moved(&self, key: Key, focus: HomeFocus, choices: &Choices) -> HomeFocus {
        match focus {
            HomeFocus::Recent(place) if key == Key::Left => {
                HomeFocus::Recent(place.saturating_sub(1))
            }
            HomeFocus::Recent(place) if key == Key::Right => {
                HomeFocus::Recent(place.saturating_add(1))
            }
            HomeFocus::Recent(place) if key == Key::Down => {
                let last = self.console.and_then(|id| choices.console(id));
                let below = place.min(ACROSS.saturating_sub(1)).saturating_mul(COLUMN);
                HomeFocus::Console(last.unwrap_or(below))
            }
            HomeFocus::Recent(_) => focus,
            HomeFocus::Console(place) => moved_in_consoles(key, place, choices),
        }
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let choices = Choices::of(world);
        if choices.consoles.is_empty() {
            return without_games(world);
        }
        let recent = choices.recent.iter().filter_map(|id| world.game(id));
        let consoles = world.consoles().into_iter();
        let title = if choices.recent.is_empty() {
            "Consoles"
        } else {
            "Recent"
        };
        Page {
            title: title.to_owned(),
            aside: None,
            body: Body::Home(HomeView {
                recent: recent.map(|game| world.tile(game)).collect(),
                consoles: consoles
                    .map(|(console, count)| ConsoleCard {
                        id: console.id,
                        name: console.name.to_owned(),
                        count: text::games(count),
                    })
                    .collect(),
                focus: self.focus(&choices),
            }),
            hints: hints(world),
        }
    }
}

fn hints(world: &World) -> Vec<Hint> {
    let mut hints = vec![
        hint("A", "Open"),
        hint("X", "Storage"),
        hint("Y", "Settings"),
        hint("SELECT", "Search"),
    ];
    if matches!(world.notice, Some(Notice::Failed(_))) {
        hints.push(hint("START", "Why?"));
    }
    hints
}

fn moved_in_consoles(key: Key, place: usize, choices: &Choices) -> HomeFocus {
    let row = place.checked_rem(COLUMN).unwrap_or_default();
    let next = if key == Key::Left {
        place.checked_sub(COLUMN)
    } else if key == Key::Right {
        place.checked_add(COLUMN)
    } else if key == Key::Down && row == 0 {
        place.checked_add(1)
    } else if key == Key::Up && row > 0 {
        place.checked_sub(1)
    } else if key == Key::Up && !choices.recent.is_empty() {
        return HomeFocus::Recent(0);
    } else {
        None
    };
    HomeFocus::Console(next.unwrap_or(place))
}

fn open(focus: HomeFocus, choices: &Choices) -> Step {
    let screen = match focus {
        HomeFocus::Recent(place) => {
            let game = choices.recent.get(place);
            game.map(|id| Screen::Game(GamePage::new(id)))
        }
        HomeFocus::Console(place) => {
            let console = choices.consoles.get(place);
            console.map(|console| Screen::Console(ConsolePage::new(console)))
        }
    };
    screen.map_or(Step::Stay, Step::open)
}

fn without_games(world: &World) -> Page {
    let connect = if world.preferences.shares_over_usb {
        "Connect"
    } else {
        "Turn on “Share games over USB” in Settings. Then connect"
    };
    let (title, text) = match world.knowledge {
        Knowledge::Partial => (
            "Looking for games",
            "This takes longer the first time.".to_owned(),
        ),
        Knowledge::Complete => (
            "No games yet",
            format!(
                "{connect} the handheld to a computer. A drive named RG34GAMES appears there, with a folder for each \
                 console. Copy your games into those, zipped or not, then eject the drive."
            ),
        ),
    };
    Page {
        title: title.to_owned(),
        aside: Some(String::new()),
        body: Body::Text(text),
        hints: vec![hint("Y", "Settings")],
    }
}

#[cfg(test)]
mod tests {
    use super::super::try_out::TryOut;

    #[test]
    fn it_starts_on_the_last_game_and_the_consoles_are_below() {
        let mut menus = TryOut::new(1000, &[]);
        menus.shows(&["Consoles |", "> NES | 1 game", "  Super Nintendo | 3 games"]);
        // Played last, it is the first tile from then on.
        menus.press("A").shows(&["NES |", "games:>Contra;"]);
        menus.press("A A").shows(&["Contra"]);
        assert_eq!(menus.asked(), ["play nes/Contra disc 1 fceumm"]);
        menus.press("B B").shows(&["Recent |", "> NES"]);
        menus.press("UP").shows(&["recent:>Contra;"]);
    }

    #[test]
    fn the_consoles_stand_in_columns_of_two() {
        let mut menus = TryOut::new(1000, &[]);
        menus.press("DOWN").shows(&["> Super Nintendo"]);
        menus.press("RIGHT").shows(&["> PlayStation"]);
        menus.press("RIGHT DOWN").shows(&["> PlayStation"]);
        menus.press("UP LEFT UP").shows(&["> NES"]);
    }
}
