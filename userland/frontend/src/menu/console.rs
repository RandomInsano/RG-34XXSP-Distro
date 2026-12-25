//! The games of a console: its recent ones, and all of them, by letter.

use std::rc::Rc;

use super::Screen;
use super::game::GamePage;
use super::languages::LanguagesPage;
use super::listing::Listing;
use super::page::{Page, Step, hint};
use super::view::{Body, ConsoleFocus, ConsoleView, Hint, Tile};
use super::world::{Notice, World};
use crate::consoles::{Console, console};
use crate::key::Key;
use crate::library::{Game, GameId, Initial};
use crate::names::language::Language;
use crate::text;

const RECENT_MAX: usize = 20;
/// Games next to each other.
pub const ACROSS: usize = 5;
/// Rows of games given to be drawn, above the one with the focus and in all.
const ROWS_ABOVE: usize = 3;
const ROWS: usize = 9;

#[derive(Clone, Debug, PartialEq, Eq)]
enum At {
    /// The first game there is.
    Start,
    Recent(GameId),
    Letter(Option<Initial>),
    Game(GameId),
}

#[derive(Clone, Debug)]
pub(crate) struct ConsolePage {
    console: &'static Console,
    letter: Option<Initial>,
    at: At,
    /// The column to come back to after passing through a shorter row.
    column: usize,
    /// The recent game the buttons acted on last.
    recent: Option<GameId>,
}

/// The games there are to choose from now.
struct Choices<'a> {
    recent: Vec<&'a Game>,
    games: Rc<Listing>,
    has_recent: bool,
}

impl ConsolePage {
    pub(crate) fn new(console: &'static Console) -> Self {
        Self {
            console,
            letter: None,
            at: At::Start,
            column: 0,
            recent: None,
        }
    }

    /// What it takes to come back to the same place: the console, the letter or `*`, and the game.
    pub(crate) fn kept(&self) -> String {
        let letter = self.letter.map_or('*', Initial::letter);
        let start = format!("console {} {letter}", self.console.id);
        match &self.at {
            At::Start | At::Letter(_) => start,
            At::Recent(game) => format!("{start} recent {game}"),
            At::Game(game) => format!("{start} game {game}"),
        }
    }

    pub(crate) fn from_kept(text: &str) -> Option<Self> {
        let mut words = text.splitn(4, ' ');
        let mut page = Self::new(console(words.next()?)?);
        page.letter = words.next()?.chars().next().and_then(Initial::from_letter);
        let (kind, game) = (words.next(), words.next().map(GameId::new));
        page.at = match (kind, game) {
            (Some("recent"), Some(game)) => At::Recent(game),
            (Some("game"), Some(game)) => At::Game(game),
            _ => At::Start,
        };
        Some(page)
    }

    /// Names what is listed: the console and the letter.
    pub(crate) fn place(&self) -> String {
        format!("{} {:?}", self.console.id, self.letter)
    }

    fn choices<'a>(&self, world: &'a World) -> Choices<'a> {
        let games = world.listing(self.console, self.letter);
        let letter = games.letter;
        let is_listed = |game: &&Game| letter.is_none_or(|letter| game.initial == letter);
        let recent = world.recent().into_iter();
        let recent = recent.filter(|game| game.console == self.console);
        let recent: Vec<_> = recent.collect();
        let has_recent = !recent.is_empty();
        let recent = recent.into_iter().filter(is_listed).take(RECENT_MAX);
        Choices {
            recent: recent.collect(),
            games,
            has_recent,
        }
    }

    pub(crate) fn press(&mut self, key: Key, world: &World) -> Step {
        let choices = self.choices(world);
        let focus = choices.focus(&self.at);
        if key == Key::B {
            return Step::Back;
        } else if key == Key::Y {
            return Step::open(Screen::Languages(LanguagesPage::new(world)));
        } else if key == Key::L1 || key == Key::R1 {
            self.next_console(key, world);
        } else if key == Key::A {
            return self.choose(focus, &choices);
        } else {
            let next = self.moved(key, focus, &choices);
            self.go(next, &choices);
        }
        Step::Stay
    }

    fn next_console(&mut self, key: Key, world: &World) {
        let consoles = world.consoles();
        let here = consoles
            .iter()
            .position(|(other, _)| *other == self.console);
        let here = here.unwrap_or_default();
        let next = if key == Key::R1 {
            here.saturating_add(1)
        } else {
            here.checked_sub(1)
                .unwrap_or(consoles.len().saturating_sub(1))
        };
        if let Some((console, _)) = consoles.get(next).or_else(|| consoles.first()) {
            *self = Self::new(console);
        }
    }

    fn choose(&mut self, focus: ConsoleFocus, choices: &Choices<'_>) -> Step {
        self.go(focus, choices);
        let game = match focus {
            ConsoleFocus::Nothing => None,
            ConsoleFocus::Recent(place) => choices.recent.get(place).copied(),
            ConsoleFocus::Game(place) => choices.games.game(place),
            ConsoleFocus::Letter(place) => {
                let letter = choices.games.letters.get(place).copied().flatten();
                let is_chosen = letter == choices.games.letter;
                self.letter = letter.filter(|_| !is_chosen);
                self.column = 0;
                None
            }
        };
        game.map_or(Step::Stay, |game| {
            Step::open(Screen::Game(GamePage::new(&game.id)))
        })
    }

    fn go(&mut self, focus: ConsoleFocus, choices: &Choices<'_>) {
        let at = match focus {
            ConsoleFocus::Nothing => None,
            ConsoleFocus::Recent(place) => {
                let game = choices.recent.get(place).map(|game| game.id.clone());
                if game.is_some() {
                    self.recent.clone_from(&game);
                    self.column = place.min(ACROSS.saturating_sub(1));
                }
                game.map(At::Recent)
            }
            ConsoleFocus::Letter(place) => {
                let letter = choices.games.letters.get(place);
                letter.copied().map(At::Letter)
            }
            ConsoleFocus::Game(place) => {
                let game = choices.games.game(place);
                game.map(|game| At::Game(game.id.clone()))
            }
        };
        if let Some(at) = at {
            self.at = at;
        }
    }

    fn moved(&mut self, key: Key, focus: ConsoleFocus, choices: &Choices<'_>) -> ConsoleFocus {
        match focus {
            ConsoleFocus::Nothing => focus,
            ConsoleFocus::Recent(_) if key == Key::Down => choices.chosen_letter(),
            ConsoleFocus::Recent(place) => ConsoleFocus::Recent(sideways(key, place)),
            ConsoleFocus::Letter(_) if key == Key::Up && !choices.recent.is_empty() => {
                let last = choices.recent.iter();
                let last = last
                    .clone()
                    .position(|game| Some(&game.id) == self.recent.as_ref());
                ConsoleFocus::Recent(last.unwrap_or(self.column))
            }
            ConsoleFocus::Letter(_) if key == Key::Down => {
                let last = choices.games.len().saturating_sub(1);
                ConsoleFocus::Game(self.column.min(last))
            }
            ConsoleFocus::Letter(place) => ConsoleFocus::Letter(sideways(key, place)),
            ConsoleFocus::Game(place) => self.moved_in_games(key, place, choices),
        }
    }

    fn moved_in_games(&mut self, key: Key, place: usize, choices: &Choices<'_>) -> ConsoleFocus {
        let row = place / ACROSS;
        let start = row.saturating_mul(ACROSS);
        let own_column = place.saturating_sub(start);
        let last = choices.games.len().saturating_sub(1);
        if key == Key::Left || key == Key::Right {
            let next = sideways(key, own_column).min(ACROSS.saturating_sub(1));
            let next = start.saturating_add(next).min(last);
            self.column = next.saturating_sub(start);
            return ConsoleFocus::Game(next);
        }
        // A shorter row pulls the focus left; the column to come back to stays.
        if start.saturating_add(self.column).min(last) != place {
            self.column = own_column;
        }
        let next = if key == Key::Down {
            start.saturating_add(ACROSS)
        } else if key != Key::Up {
            start
        } else if let Some(above) = start.checked_sub(ACROSS) {
            above
        } else {
            return choices.chosen_letter();
        };
        if next > last {
            return ConsoleFocus::Game(place);
        }
        ConsoleFocus::Game(next.saturating_add(self.column).min(last))
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let choices = self.choices(world);
        let focus = choices.focus(&self.at);
        let row = match focus {
            ConsoleFocus::Game(place) => place / ACROSS,
            ConsoleFocus::Nothing | ConsoleFocus::Recent(_) | ConsoleFocus::Letter(_) => 0,
        };
        let first = row.saturating_sub(ROWS_ABOVE).saturating_mul(ACROSS);
        let end = first.saturating_add(ROWS.saturating_mul(ACROSS));
        let seen = (first..end).filter_map(|place| choices.games.game(place));
        let letters = &choices.games.letters;
        let is_chosen = |letter: &Option<Initial>| *letter == choices.games.letter;
        let view = ConsoleView {
            recent: choices
                .has_recent
                .then(|| tiles(world, choices.recent.iter().copied())),
            count: self.count(world, &choices),
            letters: letters.iter().map(letter_name).collect(),
            letter: letters.iter().position(is_chosen).unwrap_or(0),
            total: choices.games.len(),
            first,
            games: tiles(world, seen),
            note: self.note(world, &choices),
            focus,
        };
        Page {
            title: self.console.name.to_owned(),
            aside: None,
            body: Body::Console(view),
            hints: hints(focus, &choices, world),
        }
    }

    fn count(&self, world: &World, choices: &Choices<'_>) -> String {
        let total = world.library.of_console(self.console).len();
        if world.preferences.languages.is_empty() {
            return text::games(total);
        }
        let languages = language_names(&world.preferences.languages, " or ");
        let count = text::count(choices.games.count);
        format!("{languages}, {count} of {}", text::count(total))
    }

    fn note(&self, world: &World, choices: &Choices<'_>) -> String {
        if choices.games.count > 0 {
            return String::new();
        }
        let languages = language_names(&world.preferences.languages, " or ");
        format!("None of these games are in {languages}. Press Y to change languages.")
    }
}

impl Choices<'_> {
    fn focus(&self, at: &At) -> ConsoleFocus {
        let found = match at {
            At::Start => None,
            At::Recent(id) => {
                let place = self.recent.iter().position(|game| game.id == *id);
                place.map(ConsoleFocus::Recent)
            }
            At::Letter(letter) if self.games.count > 0 => {
                let mut letters = self.games.letters.iter();
                let place = letters.position(|other| other == letter);
                place.map(ConsoleFocus::Letter)
            }
            At::Letter(_) => None,
            At::Game(id) => self.games.place(id).map(ConsoleFocus::Game),
        };
        found.unwrap_or(match (self.recent.is_empty(), self.games.len() == 0) {
            (false, _) => ConsoleFocus::Recent(0),
            (true, false) => ConsoleFocus::Game(0),
            (true, true) => ConsoleFocus::Nothing,
        })
    }

    /// The letter that is chosen, or the first game when there is no letter to choose.
    fn chosen_letter(&self) -> ConsoleFocus {
        if self.games.count == 0 {
            return self.focus(&At::Start);
        }
        let mut letters = self.games.letters.iter();
        let place = letters.position(|letter| *letter == self.games.letter);
        ConsoleFocus::Letter(place.unwrap_or_default())
    }
}

fn tiles<'a>(world: &World, games: impl Iterator<Item = &'a Game>) -> Vec<Tile> {
    games.map(|game| world.tile(game)).collect()
}

fn hints(focus: ConsoleFocus, choices: &Choices<'_>, world: &World) -> Vec<Hint> {
    let letters = &choices.games.letters;
    let letter = |place: usize| letters.get(place).copied().flatten();
    let effect = match focus {
        ConsoleFocus::Nothing => None,
        ConsoleFocus::Recent(_) | ConsoleFocus::Game(_) => Some("Open"),
        ConsoleFocus::Letter(place) if letter(place).is_none() => Some("Show all"),
        ConsoleFocus::Letter(place) if letter(place) == choices.games.letter => Some("Clear"),
        ConsoleFocus::Letter(_) => Some("Select"),
    };
    let mut hints: Vec<_> = effect.map(|effect| hint("A", effect)).into_iter().collect();
    hints.extend([hint("B", "Back"), hint("Y", "Languages")]);
    if matches!(world.notice, Some(Notice::Failed(_))) {
        hints.push(hint("START", "See why"));
    }
    hints
}

fn sideways(key: Key, place: usize) -> usize {
    if key == Key::Left {
        place.saturating_sub(1)
    } else if key == Key::Right {
        place.saturating_add(1)
    } else {
        place
    }
}

fn letter_name(letter: &Option<Initial>) -> String {
    match letter {
        None => "All".to_owned(),
        Some(initial) => initial.letter().to_string(),
    }
}

/// The languages by name, or how many if there are more than two.
pub(crate) fn language_names(languages: &[Language], between: &str) -> String {
    match languages.len() {
        0 => "All languages".to_owned(),
        1 | 2 => {
            let names = languages.iter().map(|language| language.name());
            names.collect::<Vec<_>>().join(between)
        }
        count => format!("{count} languages"),
    }
}

#[cfg(test)]
mod tests {
    use super::super::try_out::TryOut;

    #[test]
    fn letters_filter_the_games_and_the_languages_do_too() {
        let mut menus = TryOut::new(1000, &[]);
        menus
            .press("DOWN A")
            .shows(&["English, 2 of 3", "games:>Alpha; Beta;"]);
        menus.press("UP").shows(&["> All", "[A Show all, B Back"]);
        menus
            .press("RIGHT RIGHT A")
            .shows(&["> B", "games: Beta;", "[A Clear"]);
        menus.press("A").shows(&["games: Alpha; Beta;"]);
        // Every language: the choice stays, and so does the place.
        menus
            .press("Y")
            .shows(&["Languages I read | For every console", "> English"]);
        menus.press("X B").shows(&["> B", "3 games", "Nihongo"]);
    }

    #[test]
    fn a_column_is_kept_when_passing_through() {
        let mut menus = TryOut::new(1000, &[]);
        menus
            .press("DOWN A RIGHT UP DOWN")
            .shows(&["games: Alpha;>Beta;"]);
        menus.press("R1").shows(&["Game Boy |"]);
        menus.press("L1 L1 L1").shows(&["PlayStation |"]);
    }

    #[test]
    fn without_games_in_the_language_it_says_why() {
        let mut menus = TryOut::new(1000, &[]);
        menus
            .press("DOWN DOWN RIGHT A Y A")
            .shows(&["> English | "]);
        menus
            .press("DOWN A B")
            .shows(&["None of these games are in"]);
        menus.press("DOWN UP A B").shows(&["Consoles"]);
    }
}
