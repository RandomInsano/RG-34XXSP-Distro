//! Which version of a game to use, and whether the user can read it.

use std::cmp::Reverse;

use super::{Game, Version};
use crate::names::language::{Language, Languages};
use crate::names::{Kind, Revision, Traits};
use crate::settings::preferences::{Preferences, PreferredRevision, Region};

/// Whether the settings hide this version.
#[must_use]
pub const fn is_hidden(traits: &Traits, preferences: &Preferences) -> bool {
    let shows = &preferences.shows;
    match traits.kind {
        Kind::Problem => !shows.problems,
        _ if traits.is_outdated && !shows.problems => true,
        Kind::Release => false,
        Kind::Translation => !shows.translations,
        Kind::Modified => !shows.modified,
    }
}

/// How well a version suits the user. The lowest is the best.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    is_hidden: bool,
    class: Class,
    is_from_elsewhere: bool,
    /// Place of the first language it shares with the user's.
    language: usize,
    is_unverified: bool,
    remarks: usize,
    newest: Reverse<Revision>,
    oldest: Revision,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
    Release,
    Translation,
    ForeignRelease,
    ForeignTranslation,
    Changed,
    Bad,
}

/// Countries whose own releases suit Europe.
const EUROPEAN: [&str; 19] = [
    "Austria",
    "Belgium",
    "Croatia",
    "Czech",
    "Denmark",
    "Finland",
    "France",
    "Germany",
    "Greece",
    "Ireland",
    "Italy",
    "Netherlands",
    "Norway",
    "Poland",
    "Portugal",
    "Spain",
    "Sweden",
    "Switzerland",
    "United Kingdom",
];

/// Whether it was made for the user's region, as those for the whole world are.
fn is_from(traits: &Traits, preferences: &Preferences) -> bool {
    let is_for = |region: &&str| traits.region.contains(*region);
    [preferences.region.name(), "World"].iter().any(is_for)
        || preferences.region == Region::Europe && EUROPEAN.iter().any(is_for)
}

fn rank(version: &Version, preferences: &Preferences) -> Rank {
    let traits = &version.traits;
    let language = if preferences.languages.is_empty() {
        traits.speaks.contains(Language::English).then_some(0)
    } else {
        let mut languages = preferences.languages.iter();
        languages.position(|language| traits.speaks.contains(*language))
    };
    let (newest, oldest) = match preferences.revision {
        PreferredRevision::Newest => (traits.revision, Revision::default()),
        PreferredRevision::Original => (Revision::default(), traits.revision),
    };
    Rank {
        is_hidden: is_hidden(traits, preferences),
        class: class(traits, language.is_some()),
        is_from_elsewhere: !is_from(traits, preferences),
        language: language.unwrap_or(usize::MAX),
        is_unverified: !traits.is_verified,
        remarks: traits.remarks,
        newest: Reverse(newest),
        oldest,
    }
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "a private step of `rank`, called once"
)]
const fn class(traits: &Traits, is_readable: bool) -> Class {
    match (traits.kind, is_readable) {
        (Kind::Problem, _) => Class::Bad,
        _ if traits.is_outdated => Class::Bad,
        (Kind::Modified, _) => Class::Changed,
        _ if traits.is_early => Class::Changed,
        (Kind::Translation, true) => Class::Translation,
        (Kind::Translation, false) => Class::ForeignTranslation,
        (Kind::Release, true) => Class::Release,
        (Kind::Release, false) => Class::ForeignRelease,
    }
}

/// The place of the version to use unless the user picks another: an official release in any language of theirs, then a
/// translation, then any other release. Among those, one from their region comes first, then the language that they
/// chose first, then the revision.
#[must_use]
pub fn best_version(game: &Game, preferences: &Preferences) -> usize {
    let versions = game.versions.iter().enumerate();
    versions
        .min_by_key(|(_, version)| rank(version, preferences))
        .map_or(0, |(place, _)| place)
}

/// The languages of the versions that settings show. Demos count only for games that are nothing but demos.
#[must_use]
pub fn languages_of(game: &Game, preferences: &Preferences) -> Languages {
    let shown = || {
        let traits = game.versions.iter().map(|version| &version.traits);
        traits.filter(|traits| !is_hidden(traits, preferences))
    };
    let has_full = shown().any(|traits| !traits.is_early);
    let mut languages = Languages::default();
    for traits in shown().filter(|traits| !(has_full && traits.is_early)) {
        languages.insert_all(traits.speaks);
    }
    languages
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::build::build;
    use crate::library::index;

    fn game(names: &[&str]) -> Game {
        let members = names.iter().map(|name| format!("M\t1\t1\t0\t{name}.gb\n"));
        let head = "library 1\nF\tgb\t1\t1\troms/gb/Game.7z\n".to_owned();
        let text = std::iter::once(head).chain(members).collect::<String>();
        build(index::parse(&text)).games()[0].clone()
    }

    fn best<'a>(game: &'a Game, preferences: &Preferences) -> &'a str {
        &game.versions[best_version(game, preferences)].name
    }

    #[test]
    fn the_best_version_is_a_good_release_the_user_can_read() {
        let game = game(&[
            "G (J) [!]",
            "G (J) [T+Eng]",
            "G (J) [T-Eng]",
            "G (E) [!]",
            "G (U) [b1]",
            "G (U) (V1.1)",
            "G (U) (V1.0) [!]",
            "G (U) (V1.1) [!]",
            "G (U) (Beta)",
        ]);
        let mut preferences = Preferences::default();
        assert_eq!(best(&game, &preferences), "G (U) (V1.1) [!]");
        preferences.revision = PreferredRevision::Original;
        assert_eq!(best(&game, &preferences), "G (U) (V1.0) [!]");
        preferences.region = Region::Europe;
        assert_eq!(best(&game, &preferences), "G (E) [!]");
        preferences.languages = vec![Language::Japanese];
        assert_eq!(best(&game, &preferences), "G (J) [!]");
    }

    #[test]
    fn a_release_for_the_world_suits_every_region() {
        let game = game(&["G (E) (REVA) [!]", "G (J) [!]", "G (W) [!]"]);
        let mut preferences = Preferences::default();
        assert_eq!(best(&game, &preferences), "G (W) [!]");
        preferences.region = Region::Europe;
        assert_eq!(best(&game, &preferences), "G (E) (REVA) [!]");
    }

    #[test]
    fn the_region_decides_between_languages_that_the_user_reads() {
        let game = game(&["G (E) (M3) [!]", "G (F) [!]", "G (J) [!]", "G (U) [!]"]);
        let mut preferences = Preferences {
            languages: vec![Language::French, Language::English],
            ..Preferences::default()
        };
        assert_eq!(best(&game, &preferences), "G (U) [!]");
        preferences.languages = vec![Language::French];
        assert_ne!(best(&game, &preferences), "G (U) [!]");
        preferences.region = Region::Europe;
        preferences.languages = vec![Language::French, Language::English];
        assert_ne!(best(&game, &preferences), "G (U) [!]");
    }

    #[test]
    fn a_translation_beats_a_foreign_release() {
        let game = game(&["G (J)", "G (J) [T+Eng]", "G (J) [T+Spa]"]);
        let mut preferences = Preferences::default();
        assert_eq!(best(&game, &preferences), "G (J) [T+Eng]");
        preferences.shows.translations = false;
        assert_eq!(best(&game, &preferences), "G (J)");
        assert!(!languages_of(&game, &preferences).contains(Language::English));
    }

    #[test]
    fn a_demo_does_not_make_a_game_readable() {
        let preferences = Preferences::default();
        let speaks_english =
            |names: &[&str]| languages_of(&game(names), &preferences).contains(Language::English);
        assert!(!speaks_english(&["G (J)", "G (U) (Demo)"]));
        assert!(speaks_english(&["G (U) (Demo)"]));
    }
}
