//! What the user likes: languages, region, and which versions of games to show.

use super::{Settings, Topic};
use crate::names::language::Language;

/// Where games are from by preference.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Region {
    /// The United States.
    #[default]
    Usa,
    /// Europe.
    Europe,
    /// Japan.
    Japan,
}

impl Region {
    /// Every choice, in the order of the numbers in the settings.
    pub const ALL: [Self; 3] = [Self::Usa, Self::Europe, Self::Japan];

    /// Its name, as in the labels of versions.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Usa => "USA",
            Self::Europe => "Europe",
            Self::Japan => "Japan",
        }
    }
}

/// Which revision of a game is preferred.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreferredRevision {
    /// The first one sold.
    Original,
    /// The last one, with the most mistakes fixed.
    #[default]
    Newest,
}

/// Which versions of games are shown besides releases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shows {
    /// Translations by fans.
    pub translations: bool,
    /// Hacks, cheats and fixes.
    pub modified: bool,
    /// Bad copies and outdated translations.
    pub problems: bool,
}

/// What the user likes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    /// The languages they read, the preferred one first. None: any language will do.
    pub languages: Vec<Language>,
    /// The region.
    pub region: Region,
    /// The revision.
    pub revision: PreferredRevision,
    /// Whether to offer other versions while the best one is being unpacked.
    pub asks_for_version: bool,
    /// Which versions to show.
    pub shows: Shows,
    /// Whether box art may be downloaded.
    pub downloads_covers: bool,
    /// The address of a cache of box art to use instead of the internet. Only set by hand, in the file.
    pub cover_cache: Option<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            languages: vec![Language::English],
            region: Region::default(),
            revision: PreferredRevision::default(),
            asks_for_version: true,
            shows: Shows {
                translations: true,
                modified: true,
                problems: false,
            },
            downloads_covers: true,
            cover_cache: None,
        }
    }
}

const LANGUAGES: &str = "languages";
const REGION: &str = "region";
const REVISION: &str = "newest";
const ASKS: &str = "ask";
const TRANSLATIONS: &str = "translations";
const MODIFIED: &str = "modified";
const PROBLEMS: &str = "problems";
const COVERS: &str = "covers";
const COVER_CACHE: &str = "cover-cache";

impl Preferences {
    /// Reads the preferences from the settings.
    #[must_use]
    pub fn from_settings(settings: &Settings) -> Self {
        let usual = Self::default();
        let text = |name| settings.get(Topic::Setting, name);
        let is_on = |name, usual| text(name).map_or(usual, |value| value != "0");
        let region = text(REGION).and_then(|number| number.parse::<usize>().ok());
        Self {
            languages: text(LANGUAGES).map_or(usual.languages, languages),
            region: region
                .and_then(|number| Region::ALL.get(number).copied())
                .unwrap_or_default(),
            revision: if is_on(REVISION, true) {
                PreferredRevision::Newest
            } else {
                PreferredRevision::Original
            },
            asks_for_version: is_on(ASKS, usual.asks_for_version),
            shows: Shows {
                translations: is_on(TRANSLATIONS, usual.shows.translations),
                modified: is_on(MODIFIED, usual.shows.modified),
                problems: is_on(PROBLEMS, usual.shows.problems),
            },
            downloads_covers: is_on(COVERS, usual.downloads_covers),
            cover_cache: text(COVER_CACHE).and_then(web_address),
        }
    }

    /// Puts the preferences in the settings.
    pub fn store(&self, settings: &mut Settings) {
        let numbers: Vec<_> = self
            .languages
            .iter()
            .map(|language| language.number().to_string())
            .collect();
        settings.set(Topic::Setting, LANGUAGES, &numbers.join(" "));
        let region = Region::ALL.iter().position(|region| *region == self.region);
        let region = region.unwrap_or_default().to_string();
        settings.set(Topic::Setting, REGION, &region);
        for (name, is_on) in [
            (REVISION, self.revision == PreferredRevision::Newest),
            (ASKS, self.asks_for_version),
            (TRANSLATIONS, self.shows.translations),
            (MODIFIED, self.shows.modified),
            (PROBLEMS, self.shows.problems),
            (COVERS, self.downloads_covers),
        ] {
            settings.set(Topic::Setting, name, if is_on { "1" } else { "0" });
        }
    }
}

/// The start of a web address, without the slash at its end. Encrypted ones say `https`, but nobody checks who answers.
fn web_address(text: &str) -> Option<String> {
    let address = text.trim().trim_end_matches('/');
    let is_web = address.starts_with("http://") || address.starts_with("https://");
    let is_plain = address.bytes().all(|byte| byte.is_ascii_graphic());
    (is_web && is_plain).then(|| address.to_owned())
}

/// Numbers with spaces between, each language once.
fn languages(text: &str) -> Vec<Language> {
    let mut languages = Vec::new();
    let known = text.split(' ').filter_map(|number| number.parse().ok());
    for language in known.filter_map(Language::from_number) {
        if !languages.contains(&language) {
            languages.push(language);
        }
    }
    languages
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_survive_the_settings() {
        let preferences = Preferences {
            languages: vec![Language::Japanese, Language::English],
            region: Region::Japan,
            revision: PreferredRevision::Original,
            asks_for_version: false,
            shows: Shows {
                translations: false,
                modified: true,
                problems: true,
            },
            downloads_covers: false,
            cover_cache: None,
        };
        let mut settings = Settings::default();
        assert_eq!(
            Preferences::from_settings(&settings),
            Preferences::default()
        );
        preferences.store(&mut settings);
        assert_eq!(Preferences::from_settings(&settings), preferences);
    }

    #[test]
    fn a_cache_for_box_art_is_set_by_hand_and_stays() {
        let mut settings = Settings::parse("setting\tcover-cache\thttp://10.0.0.2:8034/\n");
        let preferences = Preferences::from_settings(&settings);
        let address = Some("http://10.0.0.2:8034".to_owned());
        assert_eq!(preferences.cover_cache, address);
        preferences.store(&mut settings);
        assert_eq!(Preferences::from_settings(&settings).cover_cache, address);
        for wrong in ["", "-O/etc/passwd", "10.0.0.2", "http://a b"] {
            assert_eq!(web_address(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn no_languages_means_all_of_them() {
        let mut settings = Settings::parse("setting\tlanguages\t\n");
        assert_eq!(Preferences::from_settings(&settings).languages, []);
        settings.set(Topic::Setting, "languages", "7 99 x 7 -1");
        let preferences = Preferences::from_settings(&settings);
        assert_eq!(preferences.languages, [Language::Japanese]);
    }
}
