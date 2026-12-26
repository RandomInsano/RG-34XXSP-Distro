//! Reads the names of game files, as `GoodTools`, No-Intro and Redump write them: a title, then tags.

use std::fmt;

pub mod language;
mod tags;
mod title;

use crate::limits::NAME_TAG_MAX_LENGTH;
use language::{Language, Languages};
use tags::{Meaning, Translation};
pub use title::Title;

/// What sort of version this is, from most to least wanted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// As it was sold.
    #[default]
    Release,
    /// Translated by fans.
    Translation,
    /// Changed by someone after its release.
    Modified,
    /// Known to be a bad copy.
    Problem,
}

impl Kind {
    /// Every kind, in the order the menus show them.
    pub const ALL: [Self; 4] = [
        Self::Release,
        Self::Translation,
        Self::Modified,
        Self::Problem,
    ];
}

/// The number of a revision: 1.10 comes after 1.9. The first release has none, which is 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Revision {
    major: u32,
    minor: u32,
}

impl Revision {
    /// `1.2`, `1` or `1.2b`.
    fn from_digits(text: &str) -> Option<Self> {
        let (major, rest) = leading_number(text)?;
        let minor = rest.strip_prefix('.').and_then(leading_number);
        Some(Self {
            major,
            minor: minor.map_or(0, |(minor, _)| minor),
        })
    }

    /// `A` is the first.
    fn from_letter(letter: char) -> Option<Self> {
        let place = ('A'..='Z').position(|other| other == letter.to_ascii_uppercase())?;
        let major = u32::try_from(place).ok()?.checked_add(1)?;
        Some(Self { major, minor: 0 })
    }
}

fn leading_number(text: &str) -> Option<(u32, &str)> {
    let rest = text.trim_start_matches(|digit: char| digit.is_ascii_digit());
    let digits = text.strip_suffix(rest)?;
    Some((digits.parse().ok()?, rest))
}

impl fmt::Display for Revision {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.major)?;
        if self.minor > 0 {
            write!(formatter, ".{}", self.minor)?;
        }
        Ok(())
    }
}

/// What the tags in a name say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Traits {
    /// What sort of version it is.
    pub kind: Kind,
    /// The languages it speaks.
    pub speaks: Languages,
    /// Where it was released, or nothing.
    pub region: String,
    /// What sets it apart from other versions, to show.
    pub label: String,
    /// Which revision it is.
    pub revision: Revision,
    /// How many remarks the label has. The plainest version has none.
    pub remarks: usize,
    /// Whether the copy is known to be right.
    pub is_verified: bool,
    /// Whether it is a demo or was not finished.
    pub is_early: bool,
    /// Whether it is a translation with a newer one.
    pub is_outdated: bool,
}

/// A tag and what it means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// The tag with its brackets.
    pub tag: String,
    /// What it means, in a sentence.
    pub text: String,
}

/// Everything in a name.
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    /// The game's title.
    pub title: Title,
    /// Which disc this is, for a game that has several.
    pub disc: Option<u8>,
    /// The name without the number of the disc: the same for all of a game's discs.
    pub without_disc: String,
    /// What the tags say.
    pub traits: Traits,
}

/// Reads the name of a file, without its ending.
#[must_use]
pub fn read(name: &str) -> Name {
    let (without_disc, disc) = title::without_disc(name);
    Name {
        title: title::title(&without_disc),
        disc,
        traits: read_traits(&without_disc),
        without_disc,
    }
}

/// Reads only the title.
#[must_use]
pub fn read_title(name: &str) -> Title {
    title::title(&without_disc(name).0)
}

/// Takes the number of a disc out of a name.
#[must_use]
pub fn without_disc(name: &str) -> (String, Option<u8>) {
    title::without_disc(name)
}

/// Reads the tags of a name without a disc number.
#[must_use]
pub fn read_traits(name: &str) -> Traits {
    read_version(name, None)
}

/// Reads the tags of a version of a game. A version has its own title if it is not called like the game, as most hacks
/// are; its label starts with it.
#[must_use]
pub fn read_version(name: &str, own_title: Option<String>) -> Traits {
    let mut collected = Collected {
        own_title,
        ..Collected::default()
    };
    for tag in tags(name) {
        collected.add(tag, tags::meaning(name, tag));
    }
    collected.finish()
}

/// Explains each tag of a name.
#[must_use]
pub fn read_notes(name: &str) -> Vec<Note> {
    let explained = |tag| Note {
        tag: String::from(tag),
        text: tags::meaning(name, tag).text(),
    };
    tags(name).map(explained).collect()
}

/// Every tag with its brackets. Very long ones are not tags.
fn tags(name: &str) -> impl Iterator<Item = &str> {
    let mut rest = name;
    std::iter::from_fn(move || {
        let (_, from_tag) = rest.split_at_checked(rest.find(['(', '['])?)?;
        let close = if from_tag.starts_with('(') { ')' } else { ']' };
        let (tag, after) = from_tag.split_at_checked(from_tag.find(close)?.checked_add(1)?)?;
        rest = after;
        Some(tag)
    })
    .filter(|tag| tag.len() <= NAME_TAG_MAX_LENGTH)
}

/// What the tags so far have said.
#[derive(Default)]
struct Collected {
    traits: Traits,
    own_title: Option<String>,
    spoken_there: Option<Language>,
    revision: Option<String>,
    translation: Option<Translation>,
    languages: Languages,
    has_many_languages: bool,
    remarks: Vec<String>,
}

impl Collected {
    fn add(&mut self, tag: &str, meaning: Meaning) {
        match meaning {
            Meaning::Region(name, language) => {
                self.traits.region = name;
                self.spoken_there = Some(language);
            }
            Meaning::Translation(translation) => {
                self.traits.kind = match self.traits.kind {
                    Kind::Problem => Kind::Problem,
                    Kind::Release | Kind::Translation | Kind::Modified => Kind::Translation,
                };
                self.traits.is_outdated = translation.is_outdated;
                self.translation = Some(translation);
            }
            Meaning::LanguageCount(_) => self.has_many_languages = true,
            Meaning::Speaks(languages, _) => self.languages = languages,
            Meaning::Revision(revision, text) => {
                self.traits.revision = revision;
                self.revision = Some(text);
            }
            Meaning::Flag(flag) => self.add_flag(tag, flag),
            Meaning::Early(word, _) => {
                self.traits.is_early = true;
                self.remarks.push(word.to_owned());
            }
            Meaning::Edition(edition) => self.remarks.push(edition),
            Meaning::Unknown => {}
        }
    }

    fn add_flag(&mut self, tag: &str, flag: &tags::Flag) {
        self.traits.is_verified |= tag == tags::VERIFIED;
        if !flag.word.is_empty() {
            self.remarks.push(flag.word.to_owned());
        }
        if let Some(kind) = flag.kind
            && (kind == Kind::Problem || self.traits.kind == Kind::Release)
        {
            self.traits.kind = kind;
        }
    }

    fn finish(mut self) -> Traits {
        self.traits.speaks = self.speaks();
        self.traits.remarks = self.remarks.len();
        let has_title = self.own_title.is_some();
        let mut parts: Vec<_> = self.own_title.into_iter().collect();
        if let Some(translation) = self.translation {
            parts.push(format!("{} translation", translation.into));
            parts.extend(translation.is_outdated.then(|| "older".to_owned()));
        } else {
            let region = &self.traits.region;
            if !region.is_empty() {
                parts.push(region.clone());
            } else if !has_title {
                parts.push("Unknown region".to_owned());
            }
            parts.extend(self.revision);
        }
        parts.append(&mut self.remarks);
        self.traits.label = parts.join(", ");
        self.traits
    }

    fn speaks(&self) -> Languages {
        if let Some(translation) = &self.translation {
            return translation.language.into_iter().collect();
        }
        if !self.languages.is_empty() {
            return self.languages;
        }
        if self.has_many_languages && self.traits.region == "Europe" {
            let usual = [Language::English, Language::French, Language::German];
            return usual.into_iter().collect();
        }
        let spoken = self.spoken_there.unwrap_or(Language::English);
        std::iter::once(spoken).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_say_what_sets_a_version_apart() {
        for (name, label, kind) in [
            ("Zelda (U) (V1.2) [!]", "USA, version 1.2", Kind::Release),
            (
                "Mother (J) [T-Eng1.2]",
                "English translation, older",
                Kind::Translation,
            ),
            (
                "Game (Japan, USA) (Rev A)",
                "Japan and USA, revision A",
                Kind::Release,
            ),
            ("Game (U) [h1C]", "USA, hacked", Kind::Modified),
            (
                "Game (U) [t1][b2]",
                "USA, cheat menu, bad dump",
                Kind::Problem,
            ),
            (
                "Game (USA) (Limited Edition)",
                "USA, Limited Edition",
                Kind::Release,
            ),
            ("Game (U) (Something) [!]", "USA", Kind::Release),
            ("Game", "Unknown region", Kind::Release),
        ] {
            let traits = read(name).traits;
            assert_eq!((&*traits.label, traits.kind), (label, kind), "{name}");
        }
    }

    #[test]
    fn hacks_are_modified_whatever_game_they_are_made_of() {
        for (name, label, kind) in [
            ("G (Hack)", "Unknown region, hack", Kind::Modified),
            ("G (U) (G2 Hack)", "USA, hack", Kind::Modified),
            (
                "G (G2 Hack) [b1]",
                "Unknown region, hack, bad dump",
                Kind::Problem,
            ),
        ] {
            let traits = read(name).traits;
            assert_eq!((&*traits.label, traits.kind), (label, kind), "{name}");
        }
    }

    #[test]
    fn languages_come_from_the_clearest_tag() {
        let speaks = |name| read(name).traits.speaks.bits();
        assert_eq!(speaks("A (J)"), 1 << 7);
        assert_eq!(speaks("A (E) (M3)"), 0b1101);
        assert_eq!(speaks("A (J) [T+Fre]"), 1 << 2);
        assert_eq!(speaks("A (Europe) (Es,It)"), 0b10010);
        assert_eq!(speaks("A (J) [T+Xyz]"), 0);
    }

    #[test]
    fn revision_ten_comes_after_nine() {
        let revision = |name| read(name).traits.revision;
        assert!(revision("A (V1.10)") > revision("A (V1.9)"));
        assert!(revision("A (Rev B)") > revision("A (Rev 1)"));
        assert!(revision("A (REV0)") >= revision("A"));
    }

    #[test]
    fn a_very_long_tag_is_left_out() {
        let name = format!("Game (U) ({})", "x".repeat(NAME_TAG_MAX_LENGTH));
        assert_eq!(read_notes(&name).len(), 1);
    }
}
