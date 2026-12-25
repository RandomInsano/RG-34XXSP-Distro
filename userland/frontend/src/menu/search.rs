//! Search by name, over every console.

use super::Screen;
use super::game::GamePage;
use super::page::{Page, Step, hints};
use super::view::{Body, Row, SearchFocus, SearchView};
use super::world::World;
use crate::key::Key;
use crate::library::GameId;
use crate::text::{self, plain};

/// The keys to type with. Below them are Space and Delete, half as wide as a row each.
pub const KEYS: [&str; 6] = ["abcdef", "ghijkl", "mnopqr", "stuvwx", "yz1234", "567890"];
const LAST_COLUMN: usize = 5;
/// The row with Space and Delete.
const WIDE_ROW: usize = KEYS.len();
/// Keys above each of the two wide ones.
const WIDE: usize = 3;
const QUERY_MAX: usize = 40;
const FOUND_MAX: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    Keys,
    Found(usize),
}

#[derive(Clone, Debug)]
pub(crate) struct Search {
    query: String,
    at: At,
    /// The key to come back to: row and column.
    key: (usize, usize),
    found: Vec<GameId>,
    count: usize,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            query: String::new(),
            at: At::Keys,
            key: (2, 2),
            found: Vec::new(),
            count: 0,
        }
    }
}

impl Search {
    pub(crate) fn press(&mut self, key: Key, world: &World) -> Step {
        if key == Key::B {
            return Step::Back;
        } else if key == Key::X {
            self.rub(world);
        } else if key == Key::Y {
            self.type_letter(' ', world);
        } else if let At::Found(place) = self.at {
            return self.press_in_found(key, place);
        } else if key == Key::A {
            self.type_key(world);
        } else {
            self.move_over_keys(key);
        }
        Step::Stay
    }

    fn press_in_found(&mut self, key: Key, place: usize) -> Step {
        let last = self.found.len().saturating_sub(1);
        if key == Key::A {
            let game = self.found.get(place);
            return game.map_or(Step::Stay, |id| Step::open(Screen::Game(GamePage::new(id))));
        }
        if key == Key::Left {
            self.at = At::Keys;
        } else if key == Key::Up {
            self.at = At::Found(place.saturating_sub(1));
        } else if key == Key::Down {
            self.at = At::Found(place.saturating_add(1).min(last));
        }
        Step::Stay
    }

    fn move_over_keys(&mut self, key: Key) {
        let (row, column) = self.key;
        let last = if row == WIDE_ROW { 1 } else { LAST_COLUMN };
        if key == Key::Right && column == last {
            if !self.found.is_empty() {
                self.at = At::Found(0);
            }
        } else if key == Key::Right {
            self.key.1 = column.saturating_add(1);
        } else if key == Key::Left {
            self.key.1 = column.saturating_sub(1);
        } else if key == Key::Up {
            self.go_to_row(row.checked_sub(1).unwrap_or(WIDE_ROW));
        } else if key == Key::Down {
            self.go_to_row(if row == WIDE_ROW {
                0
            } else {
                row.saturating_add(1)
            });
        }
    }

    fn go_to_row(&mut self, next: usize) {
        let (row, column) = self.key;
        let column = if next == WIDE_ROW {
            column / WIDE
        } else if row == WIDE_ROW {
            column.saturating_mul(WIDE).saturating_add(1)
        } else {
            column
        };
        self.key = (next, column);
    }

    fn type_key(&mut self, world: &World) {
        match (self.key, KEYS.get(self.key.0)) {
            ((_, column), Some(row)) => {
                if let Some(letter) = row.chars().nth(column) {
                    self.type_letter(letter, world);
                }
            }
            ((_, 0), None) => self.type_letter(' ', world),
            (_, None) => self.rub(world),
        }
    }

    fn type_letter(&mut self, letter: char, world: &World) {
        let is_first_space = letter == ' ' && self.query.is_empty();
        if self.query.len() < QUERY_MAX && !is_first_space {
            self.query.push(letter);
            self.look(world);
        }
    }

    fn rub(&mut self, world: &World) {
        self.query.pop();
        self.look(world);
    }

    /// Whole words come first, so Mario before Marionette; then names that start with what was typed.
    pub(crate) fn look(&mut self, world: &World) {
        let wanted = Wanted::new(&self.query);
        let games = wanted.iter().flat_map(|wanted| {
            let games = world.library.searchable();
            games.filter_map(|(game, title)| Some((wanted.rank(title)?, &game.id)))
        });
        let mut found: Vec<_> = games.collect();
        // The library is in order, and that stays so among equals.
        found.sort_by_key(|(rank, _)| *rank);
        self.count = found.len();
        let found = found.into_iter().take(FOUND_MAX);
        self.found = found.map(|(_, id)| id.clone()).collect();
        if self.found.is_empty() {
            self.at = At::Keys;
        } else if let At::Found(place) = &mut self.at {
            *place = (*place).min(self.found.len().saturating_sub(1));
        }
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let games = self.found.iter().filter_map(|id| world.game(id));
        let is_searching = !plain(&self.query).trim().is_empty();
        let effect = match self.at {
            At::Keys => "Type",
            At::Found(_) => "Open",
        };
        Page {
            title: "Search".to_owned(),
            aside: Some(match self.count {
                0 => String::new(),
                count => text::games(count),
            }),
            body: Body::Search(SearchView {
                query: self.query.clone(),
                focus: match self.at {
                    At::Keys => SearchFocus::Key(self.key.0, self.key.1),
                    At::Found(place) => SearchFocus::Found(place),
                },
                found: games
                    .map(|game| Row::new(game.title.clone(), game.console.name))
                    .collect(),
                note: if is_searching && self.found.is_empty() {
                    "No game has that in its name"
                } else {
                    ""
                },
            }),
            hints: hints(effect),
        }
    }
}

/// What to look for in titles, in [`plain`] letters. Prepared once, as there may be thousands of titles.
struct Wanted {
    /// Each with the space before it.
    words: Vec<String>,
    /// How the title starts if it starts with all that was typed.
    starts: [String; 2],
}

impl Wanted {
    /// `None` if nothing was typed.
    fn new(query: &str) -> Option<Self> {
        let query = plain(query);
        let query = query.trim();
        if query.is_empty() {
            return None;
        }
        let words = query.split(' ').map(|word| format!(" {word}"));
        Some(Self {
            words: words.collect(),
            starts: [format!(" {query}"), format!(" the {query}")],
        })
    }

    /// How well a title answers the search, the best lowest, if it has every word.
    fn rank(&self, title: &str) -> Option<u8> {
        let mut is_whole = true;
        for word in &self.words {
            let mut ends = title.match_indices(word.as_str());
            let mut ends = ends
                .by_ref()
                .map(|(place, _)| place.saturating_add(word.len()));
            let is_word = |end: usize| title.as_bytes().get(end) == Some(&b' ');
            let first = ends.next()?;
            is_whole &= is_word(first) || ends.any(is_word);
        }
        let is_start = self.starts.iter().any(|start| title.starts_with(start));
        Some(match (is_whole, is_start) {
            (true, true) => 0,
            (true, false) => 1,
            (false, true) => 2,
            (false, false) => 3,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::try_out::TryOut;
    use super::*;

    #[test]
    fn typing_finds_games_of_every_console() {
        let mut menus = TryOut::new(1000, &[]);
        menus
            .press("SELECT")
            .shows(&["Search | \n", "“” Key(2, 2)", "[A Type, B Back]"]);
        // From O: up to I, C.
        menus.press("UP UP A").shows(&[
            "Search | 2 games",
            "“c”",
            "  Card | Game Boy",
            "  Contra | NES",
        ]);
        menus.press("DOWN DOWN A").shows(&["“co”", "1 game"]);
        menus
            .press("RIGHT RIGHT RIGHT RIGHT")
            .shows(&["> Contra", "[A Open"]);
        menus.press("A").shows(&["NES |", "Contra"]);
        menus.press("B LEFT X X X").shows(&["Search | \n", "“”"]);
        menus.press("Y").shows(&["“”"]);
    }

    #[test]
    fn the_wide_keys_are_below_the_middle_of_three() {
        let mut menus = TryOut::new(1000, &[]);
        menus
            .press("SELECT DOWN DOWN DOWN DOWN")
            .shows(&["Key(6, 0)"]);
        menus.press("RIGHT DOWN").shows(&["Key(0, 4)"]);
        menus.press("A A UP A").shows(&["“e”"]);
    }

    #[test]
    fn whole_words_come_first() {
        let rank = |name: &str, query: &str| {
            let title = format!(" {} ", plain(name));
            Wanted::new(query).and_then(|wanted| wanted.rank(&title))
        };
        assert_eq!(rank("Mario Kart 64", "mario"), Some(0));
        assert_eq!(rank("Super Mario 64", "mario"), Some(1));
        assert_eq!(rank("Marionette", "mario"), Some(2));
        assert_eq!(rank("The Legend of Zelda", "legend"), Some(0));
        assert_eq!(rank("Super Marionette", "sup mario"), Some(3));
        assert_eq!(rank("Zelda", "elda"), None);
        assert_eq!(rank("Zelda", " "), None);
    }

    #[test]
    fn accents_and_signs_do_not_matter() {
        assert_eq!(plain("Pokémon: Link’s  Red!"), "pokemon links red ");
    }
}
