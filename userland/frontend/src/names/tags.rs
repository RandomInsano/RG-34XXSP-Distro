//! What the tags in game names stand for: `(U)`, `[b1]`, `(USA, Europe)`, `(Rev 1)` and so on.

use super::language::{Language, Languages};
use super::{Kind, Revision};

use Language::{
    Chinese, Danish, Dutch, English, Finnish, French, German, Greek, Italian, Japanese, Korean,
    Norwegian, Polish, Portuguese, Russian, Spanish, Swedish,
};

/// Letters or a name for a place, its name in full, and what games from there speak.
type Region = (&'static str, &'static str, Language);

/// Order matters: the first match counts.
const REGIONS: [Region; 67] = [
    ("U", "USA", English),
    ("E", "Europe", English),
    ("J", "Japan", Japanese),
    ("W", "World", English),
    ("JU", "Japan and USA", English),
    ("UE", "USA and Europe", English),
    ("JUE", "Japan, USA and Europe", English),
    ("UK", "United Kingdom", English),
    ("A", "Australia", English),
    ("As", "Asia", English),
    ("B", "Brazil", Portuguese),
    ("C", "Canada", English),
    ("Ch", "China", Chinese),
    ("D", "Netherlands", Dutch),
    ("NL", "Netherlands", Dutch),
    ("F", "France", French),
    ("FC", "French Canada", French),
    ("FN", "Finland", Finnish),
    ("G", "Germany", German),
    ("Gr", "Greece", Greek),
    ("HK", "Hong Kong", English),
    ("I", "Italy", Italian),
    ("K", "Korea", Korean),
    ("No", "Norway", Norwegian),
    ("R", "Russia", Russian),
    ("S", "Spain", Spanish),
    ("Sw", "Sweden", Swedish),
    ("Unk", "Unknown country", English),
    ("USA", "USA", English),
    ("Europe", "Europe", English),
    ("Japan", "Japan", Japanese),
    ("World", "World", English),
    ("France", "France", French),
    ("Germany", "Germany", German),
    ("Italy", "Italy", Italian),
    ("Spain", "Spain", Spanish),
    ("Russia", "Russia", Russian),
    ("Netherlands", "Netherlands", Dutch),
    ("Portugal", "Portugal", Portuguese),
    ("Sweden", "Sweden", Swedish),
    ("Denmark", "Denmark", Danish),
    ("Norway", "Norway", Norwegian),
    ("Finland", "Finland", Finnish),
    ("Scandinavia", "Scandinavia", English),
    ("Australia", "Australia", English),
    ("Asia", "Asia", English),
    ("Korea", "Korea", Korean),
    ("Taiwan", "Taiwan", Chinese),
    ("China", "China", Chinese),
    ("Canada", "Canada", English),
    ("Brazil", "Brazil", Portuguese),
    ("Poland", "Poland", Polish),
    ("Greece", "Greece", Greek),
    ("Czech", "Czech", English),
    ("Belgium", "Belgium", English),
    ("Austria", "Austria", German),
    ("Switzerland", "Switzerland", English),
    ("South Africa", "South Africa", English),
    ("India", "India", English),
    ("Hong Kong", "Hong Kong", English),
    ("Turkey", "Turkey", English),
    ("Croatia", "Croatia", English),
    ("Singapore", "Singapore", English),
    ("Israel", "Israel", English),
    ("Ireland", "Ireland", English),
    ("Latin America", "Latin America", English),
    ("United Kingdom", "United Kingdom", English),
];

/// A tag with a fixed meaning.
#[derive(Debug)]
pub(super) struct Flag {
    /// The tag, where `#` stands for any digits and `*` for anything up to the end.
    pattern: &'static str,
    /// What it means, in a sentence.
    pub(super) text: &'static str,
    /// What it makes of the version, if anything.
    pub(super) kind: Option<Kind>,
    /// What it adds to the label, or nothing.
    pub(super) word: &'static str,
}

const fn flag(
    pattern: &'static str,
    text: &'static str,
    kind: Option<Kind>,
    word: &'static str,
) -> Flag {
    Flag {
        pattern,
        text,
        kind,
        word,
    }
}

const MODIFIED: Option<Kind> = Some(Kind::Modified);
const PROBLEM: Option<Kind> = Some(Kind::Problem);
/// The tag of a copy known to be right.
pub(super) const VERIFIED: &str = "[!]";

/// Order matters: the first match counts.
#[rustfmt::skip]
const FLAGS: [Flag; 23] = [
    flag(VERIFIED, "Verified good dump", None, ""),
    flag("[!p]", "Closest known copy; a proper dump is still needed", None, ""),
    flag("[a#]", "Alternate copy of this release", None, "alternate"),
    flag("[b#]", "Bad dump. It may crash or not start", PROBLEM, "bad dump"),
    flag("[o#]", "Overdump. The file has extra, useless data", PROBLEM, "overdump"),
    flag("[x]", "Thought to have a bad checksum", PROBLEM, "bad checksum"),
    flag("[c]", "Checksum is wrong on the original too; good dump", None, ""),
    flag("[f*", "Fixed to run better on emulators or flash carts", MODIFIED, "fixed"),
    flag("[t#]", "Trainer. A cheat menu was added", MODIFIED, "cheat menu"),
    flag("[hIR*", "Hacked. The dumping group’s intro was removed", MODIFIED, "intro removed"),
    flag("[hI*", "Hacked. A dumping group’s intro was added", MODIFIED, "intro added"),
    flag("[h#C]", "Hacked. Internal cartridge details changed", MODIFIED, "hacked"),
    flag("[h*", "Hacked by someone after release", MODIFIED, "hacked"),
    flag("[p#]", "Pirate copy", MODIFIED, "pirate"),
    flag("(Hack)", "ROM hack", MODIFIED, "hack"),
    flag("(Pirate)", "Pirate copy", MODIFIED, "pirate"),
    flag("(GC)", "Taken from the GameCube re-release", None, "GameCube"),
    flag("(Unl)", "Unlicensed", None, "unlicensed"),
    flag("(PD)", "Public domain or freeware", None, ""),
    flag("(PC10)", "PlayChoice-10 arcade version", None, "PlayChoice-10"),
    flag("(BS)", "Satellaview broadcast version", None, "Satellaview"),
    flag("[C]", "Game Boy Color version", None, "Color"),
    flag("[S]", "Has Super Game Boy features", None, ""),
];

/// `GoodTools` says which game was changed: `(SMW1 Hack)`.
const HACK_OF: Flag = flag("", "ROM hack", MODIFIED, "hack");

const DEMO: &str = "Demo, not the full game";
/// How a tag for an unfinished game starts, what it adds to the label, and what it means if not the usual.
const EARLY: [(&str, &str, Option<&str>); 12] = [
    ("Alpha", "alpha", None),
    ("Beta", "beta", None),
    ("Proto", "prototype", None),
    ("Pre-Release", "pre-release", None),
    ("Kiosk Demo", "kiosk demo", Some(DEMO)),
    ("Debug Version", "debug version", None),
    ("Demo", "demo", Some(DEMO)),
    ("Taikenban", "demo", Some(DEMO)),
    ("Otameshi", "demo", Some(DEMO)),
    ("Sample", "sample", Some(DEMO)),
    ("Trade Demo", "demo", Some(DEMO)),
    ("Preview", "preview", Some(DEMO)),
];

/// What a tag says about a version of a game.
#[derive(Debug)]
pub(super) enum Meaning {
    /// Where it was released, and what games from there speak.
    Region(String, Language),
    /// Fans have translated it.
    Translation(Translation),
    /// This many languages, without saying which.
    LanguageCount(u32),
    /// The languages it has.
    Speaks(Languages, String),
    /// A later or earlier release.
    Revision(Revision, String),
    /// A fixed meaning.
    Flag(&'static Flag),
    /// Not finished, or not the full game: what to add to the label, and what it means.
    Early(&'static str, String),
    /// The name of this edition.
    Edition(String),
    /// Anything else.
    Unknown,
}

/// A translation by fans.
#[derive(Debug)]
pub(super) struct Translation {
    /// Into which language, if it is one we know.
    pub(super) language: Option<Language>,
    /// The language's name, or the letters in the tag.
    pub(super) into: String,
    /// Whether there is a newer one.
    pub(super) is_outdated: bool,
    /// Its version, and who made it.
    details: String,
}

/// Reads one tag of `name`, with its brackets.
pub(super) fn meaning(name: &str, tag: &str) -> Meaning {
    let square = strip(tag, '[', ']').and_then(translation);
    let round = strip(tag, '(', ')');
    square
        .or_else(|| round.and_then(release))
        .or_else(|| {
            let found = FLAGS.iter().find(|flag| matches(flag.pattern, tag));
            found.map(Meaning::Flag)
        })
        .or_else(|| {
            let is_hack = round.is_some_and(|body| body.ends_with(" Hack"));
            is_hack.then_some(Meaning::Flag(&HACK_OF))
        })
        .or_else(|| round.and_then(|body| early(body).or_else(|| regions(body))))
        .or_else(|| round.and_then(languages))
        .or_else(|| round.and_then(|body| edition(name, body)))
        .unwrap_or(Meaning::Unknown)
}

fn strip(tag: &str, open: char, close: char) -> Option<&str> {
    tag.strip_prefix(open)?.strip_suffix(close)
}

fn release(body: &str) -> Option<Meaning> {
    region(body)
        .map(|(_, name, language)| Meaning::Region((*name).to_owned(), *language))
        .or_else(|| language_count(body))
        .or_else(|| revision(body))
}

/// `GoodTools` uses square brackets and has a fixed set of tags. Elsewhere an unknown one names an edition.
fn edition(name: &str, body: &str) -> Option<Meaning> {
    (!name.contains('[')).then(|| Meaning::Edition(body.to_owned()))
}

fn region(name: &str) -> Option<&'static Region> {
    REGIONS.iter().find(|region| region.0 == name)
}

/// `T+Eng1.3_Tomato`: a newest (`+`) or older (`-`) translation, its language, version and maker.
fn translation(body: &str) -> Option<Meaning> {
    let rest = body.strip_prefix('T')?;
    let is_outdated = rest.starts_with('-');
    let rest = rest.strip_prefix(['+', '-'])?;
    let (code, details) = match rest.char_indices().nth(3) {
        Some((end, _)) => rest.split_at_checked(end)?,
        None => (rest, ""),
    };
    if code.chars().count() < 3 {
        return None;
    }
    let language = Language::from_three_letters(code);
    Some(Meaning::Translation(Translation {
        language,
        into: language.map_or_else(|| code.to_owned(), |known| known.name().to_owned()),
        is_outdated,
        details: match details.split_once('_') {
            Some(("", maker)) => format!(" by {maker}"),
            Some((version, maker)) => format!(", {version} by {maker}"),
            None if details.is_empty() => String::new(),
            None => format!(", {details}"),
        },
    }))
}

/// `M5`: five languages.
fn language_count(body: &str) -> Option<Meaning> {
    let count = body.strip_prefix('M')?.parse().ok()?;
    Some(Meaning::LanguageCount(count))
}

/// `V1.2`, `v1.2`, `REV1`, `REVA`, `PRG1`, `Rev 1` or `Rev A`.
fn revision(body: &str) -> Option<Meaning> {
    if let Some(version) = body.strip_prefix(['V', 'v']) {
        let revision = Revision::from_digits(version)?;
        return Some(Meaning::Revision(revision, format!("version {version}")));
    }
    let numbered = ["REV", "PRG", "Rev "]
        .iter()
        .find_map(|start| body.strip_prefix(start))?;
    if let Some(revision) = Revision::from_digits(numbered) {
        return Some(Meaning::Revision(revision, format!("revision {revision}")));
    }
    let alone = body.strip_prefix("REV").filter(|rest| rest.len() == 1);
    let letter = body.strip_prefix("Rev ").or(alone)?.chars().next()?;
    let revision = Revision::from_letter(letter)?;
    Some(Meaning::Revision(revision, format!("revision {numbered}")))
}

fn early(body: &str) -> Option<Meaning> {
    let (_, word, text) = EARLY
        .iter()
        .find(|(start, _, _)| starts_with_ignoring_case(body, start))?;
    let text = text.map_or_else(
        || format!("{}, not the final release", capitalized(word)),
        ToOwned::to_owned,
    );
    Some(Meaning::Early(word, text))
}

fn starts_with_ignoring_case(text: &str, start: &str) -> bool {
    text.get(..start.len())
        .is_some_and(|found| found.eq_ignore_ascii_case(start))
}

pub(super) fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(chars).collect()
}

/// `USA, Europe`: No-Intro and Redump name each region in full.
fn regions(body: &str) -> Option<Meaning> {
    let found: Vec<_> = body.split(", ").map(region).collect::<Option<_>>()?;
    let ((_, last, _), others) = found.split_last()?;
    let first = found.first()?.2;
    let names: Vec<_> = others.iter().map(|region| region.1).collect();
    let text = if names.is_empty() {
        (*last).to_owned()
    } else {
        format!("{} and {last}", names.join(", "))
    };
    Some(Meaning::Region(text, first))
}

/// `En,Fr,Pt-BR`: one unknown language among them does no harm, as long as it looks like one.
fn languages(body: &str) -> Option<Meaning> {
    let mut speaks = Languages::default();
    let mut names = Vec::new();
    for code in body.split([',', '+']) {
        let short = code.split_once('-').map_or(code, |(short, _)| short);
        let mut letters = short.chars();
        let is_code = letters
            .next()
            .is_some_and(|first| first.is_ascii_uppercase())
            && letters.next().is_some_and(|next| next.is_ascii_lowercase())
            && letters.next().is_none();
        if !is_code {
            return None;
        }
        let language = Language::from_two_letters(short);
        speaks.insert_all(language.into_iter().collect());
        names.push(language.map_or("other", Language::name));
    }
    let names = names.join(", ");
    let text = match speaks.count() {
        0 => return None,
        1 => names,
        count => format!("{count} languages: {names}"),
    };
    Some(Meaning::Speaks(speaks, text))
}

fn matches(pattern: &str, tag: &str) -> bool {
    let mut rest = tag;
    for expected in pattern.chars() {
        match expected {
            '*' => return true,
            '#' => rest = rest.trim_start_matches(|digit: char| digit.is_ascii_digit()),
            _ => match rest.strip_prefix(expected) {
                Some(after) => rest = after,
                None => return false,
            },
        }
    }
    rest.is_empty()
}

impl Meaning {
    /// The tag explained in a sentence.
    pub(super) fn text(&self) -> String {
        match self {
            Self::Region(name, _) => format!("Released in {name}"),
            Self::Translation(translation) => {
                let age = if translation.is_outdated {
                    "Older"
                } else {
                    "Newest"
                };
                let Translation { into, details, .. } = translation;
                format!("{age} {into} fan translation{details}")
            }
            Self::LanguageCount(count) => format!("{count} languages, chosen in the game"),
            Self::Speaks(_, text) | Self::Early(_, text) => text.clone(),
            Self::Revision(_, text) => capitalized(text),
            Self::Flag(flag) => flag.text.to_owned(),
            Self::Edition(_) => "Name of this edition".to_owned(),
            Self::Unknown => "Not a tag this app knows".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tag_is_explained() {
        for (tag, text) in [
            ("(U)", "Released in USA"),
            ("(USA, Europe)", "Released in USA and Europe"),
            ("(USA, Europe, Korea)", "Released in USA, Europe and Korea"),
            ("(M3)", "3 languages, chosen in the game"),
            ("(Es,Pt-BR)", "2 languages: Spanish, Portuguese"),
            ("(Fr)", "French"),
            ("(V1.0)", "Version 1.0"),
            ("(Rev B)", "Revision B"),
            ("(REVA)", "Revision A"),
            ("(Beta 2)", "Beta, not the final release"),
            ("(Kiosk Demo)", "Demo, not the full game"),
            ("(SMW1 Hack)", "ROM hack"),
            ("[b12]", "Bad dump. It may crash or not start"),
            (
                "[f1_PAL]",
                "Fixed to run better on emulators or flash carts",
            ),
            (
                "[T+Eng1.3_Tomato]",
                "Newest English fan translation, 1.3 by Tomato",
            ),
            ("[T-Xyz_Someone]", "Older Xyz fan translation by Someone"),
            ("[T+Eng]", "Newest English fan translation"),
            ("[T+é]", "Not a tag this app knows"),
            ("(Limited Edition)", "Not a tag this app knows"),
        ] {
            assert_eq!(meaning("Game [!]", tag).text(), text, "{tag}");
        }
    }
}
