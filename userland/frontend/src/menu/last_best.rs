//! The best version of the game that was asked about last. A page asks for it many times, and finding it among
//! thousands takes a quarter of a frame.

use std::cell::RefCell;
use std::sync::Arc;

use crate::library::choice::best_version;
use crate::library::{Game, GameId, Library};
use crate::settings::preferences::Preferences;

#[derive(Debug)]
struct Best {
    library: Arc<Library>,
    preferences: Preferences,
    game: GameId,
    place: usize,
}

/// The last answer, for as long as the question stays the same.
#[derive(Debug, Default)]
pub(crate) struct LastBest(RefCell<Option<Best>>);

impl LastBest {
    /// For a game of this library.
    pub(crate) fn answer(
        &self,
        library: &Arc<Library>,
        preferences: &Preferences,
        game: &Game,
    ) -> usize {
        let mut last = self.0.borrow_mut();
        let same = last.as_ref().filter(|last| {
            Arc::ptr_eq(&last.library, library)
                && last.game == game.id
                && last.preferences == *preferences
        });
        if let Some(last) = same {
            return last.place;
        }
        let place = best_version(game, preferences);
        *last = Some(Best {
            library: library.clone(),
            preferences: preferences.clone(),
            game: game.id.clone(),
            place,
        });
        place
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::build::build;
    use crate::library::index;
    use crate::settings::preferences::Region;

    fn library(names: &[&str]) -> Arc<Library> {
        let members = names.iter().map(|name| format!("M\t1\t1\t0\t{name}.gb\n"));
        let head = "library 1\nF\tgb\t1\t1\troms/gb/G.7z\n".to_owned();
        let text = std::iter::once(head).chain(members).collect::<String>();
        Arc::new(build(index::parse(&text)))
    }

    #[test]
    fn the_answer_follows_the_preferences_and_the_library() {
        let last = LastBest::default();
        let mut preferences = Preferences::default();
        let name = |library: &Arc<Library>, preferences: &Preferences| {
            let game = &library.games()[0];
            game.versions[last.answer(library, preferences, game)]
                .name
                .clone()
        };
        let old = library(&["G (E)", "G (U)"]);
        assert_eq!(name(&old, &preferences), "G (U)");
        assert_eq!(name(&old, &preferences), "G (U)");
        preferences.region = Region::Europe;
        assert_eq!(name(&old, &preferences), "G (E)");
        let new = library(&["G (A)", "G (E)", "G (E) [!]"]);
        assert_eq!(name(&new, &preferences), "G (E) [!]");
    }
}
