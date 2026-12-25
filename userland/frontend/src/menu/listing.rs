//! The games of a console in the user's languages, by letter. With thousands of games, finding them takes longer than a
//! button press may, and the answer is needed for every picture. So the last one is kept.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use crate::consoles::Console;
use crate::library::choice::languages_of;
use crate::library::{Game, GameId, Initial, Library};
use crate::names::language::Languages;
use crate::settings::preferences::Preferences;

/// Everything that decides which games are listed.
#[derive(Clone, Debug)]
pub(crate) struct Question {
    pub(crate) library: Arc<Library>,
    pub(crate) preferences: Preferences,
    pub(crate) console: &'static Console,
    /// Only games that start with this letter.
    pub(crate) letter: Option<Initial>,
}

impl Question {
    fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.library, &other.library)
            && self.preferences == other.preferences
            && self.console.id == other.console.id
            && self.letter == other.letter
    }
}

/// The games there are to choose from.
#[derive(Debug)]
pub(crate) struct Listing {
    question: Question,
    /// No letter, for all games, and then every letter that games start with.
    pub(crate) letters: Vec<Option<Initial>>,
    /// The letter they start with, if there are games with the one asked for.
    pub(crate) letter: Option<Initial>,
    /// How many there are with any letter.
    pub(crate) count: usize,
    /// Their places in the library, in order.
    places: Vec<usize>,
}

impl Listing {
    fn new(question: Question) -> Self {
        let Question {
            library,
            preferences,
            console,
            letter,
        } = &question;
        let wanted: Languages = preferences.languages.iter().copied().collect();
        // Without any language, every game will do.
        let is_readable =
            |game: &Game| wanted.is_empty() || languages_of(game, preferences).overlaps(wanted);
        let games = library.places_of(console).filter_map(|place| {
            let game = library.games().get(place)?;
            is_readable(game).then_some((place, game.initial))
        });
        let games: Vec<_> = games.collect();
        let letters: BTreeSet<_> = games.iter().map(|(_, initial)| *initial).collect();
        // The last game with a letter may have gone.
        let letter = letter.filter(|letter| letters.contains(letter));
        let is_listed = |initial: Initial| letter.is_none_or(|letter| initial == letter);
        let listed = games.iter().filter(|(_, initial)| is_listed(*initial));
        Self {
            letters: std::iter::once(None)
                .chain(letters.into_iter().map(Some))
                .collect(),
            letter,
            count: games.len(),
            places: listed.map(|(place, _)| *place).collect(),
            question,
        }
    }

    pub(crate) const fn len(&self) -> usize {
        self.places.len()
    }

    pub(crate) fn game(&self, place: usize) -> Option<&Game> {
        self.question.library.games().get(*self.places.get(place)?)
    }

    pub(crate) fn place(&self, id: &GameId) -> Option<usize> {
        let place = self.question.library.place(id)?;
        self.places.binary_search(&place).ok()
    }
}

/// The last listing, for as long as the question stays the same.
#[derive(Clone, Debug, Default)]
pub(crate) struct LastListing(RefCell<Option<Rc<Listing>>>);

impl LastListing {
    pub(crate) fn answer(&self, question: Question) -> Rc<Listing> {
        let mut last = self.0.borrow_mut();
        if let Some(last) = last
            .as_ref()
            .filter(|last| last.question.is_same(&question))
        {
            return last.clone();
        }
        let listing = Rc::new(Listing::new(question));
        *last = Some(listing.clone());
        listing
    }
}
