//! The part of a game's name before its tags, and the number of its disc.

use crate::limits::DISC_MAX_NUMBER;

/// What a game is called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Title {
    /// To show: `The Legend of Zelda`.
    pub shown: String,
    /// To sort by: `Legend of Zelda`.
    pub sorted_by: String,
}

/// Lists of games put these at the end, after a comma.
const ARTICLES: [&str; 22] = [
    "The", "A", "An", "Le", "La", "Les", "L'", "Die", "Der", "Das", "El", "Los", "Las", "Il", "Lo",
    "Gli", "I", "De", "Het", "Os", "As", "O",
];
const DISC_TAGS: [&str; 4] = ["(disc ", "(disk ", "(cd ", "(cd"];

/// Reads the title from a name without a disc number.
pub(super) fn title(name: &str) -> Title {
    let end = name.find(['(', '[']).filter(|&end| end > 0);
    let bare = end.and_then(|end| name.get(..end)).unwrap_or(name);
    let bare = bare.trim_end_matches(' ');
    // Most names have no comma, and then no article needs to be looked for.
    let articles: &[_] = if bare.contains(", ") { &ARTICLES } else { &[] };
    articles
        .iter()
        .find_map(|article| with_article_in_front(bare, article))
        .unwrap_or_else(|| Title {
            shown: bare.to_owned(),
            sorted_by: without_the(bare).to_owned(),
        })
}

/// `Legend of Zelda, The - Ocarina of Time` with `The` in front.
fn with_article_in_front(bare: &str, article: &str) -> Option<Title> {
    let (before, after) = bare.split_once(&format!(", {article}"))?;
    if !after.is_empty() && !after.starts_with(" - ") {
        return None;
    }
    let sorted_by = format!("{before}{after}");
    let space = if article.ends_with('\'') { "" } else { " " };
    Some(Title {
        shown: format!("{article}{space}{sorted_by}"),
        sorted_by,
    })
}

fn without_the(title: &str) -> &str {
    match title.split_at_checked(4) {
        Some((article, rest)) if article.eq_ignore_ascii_case("the ") && !rest.is_empty() => rest,
        _ => title,
    }
}

/// Takes a tag such as `(Disc 2)` out of a name, and gives its number.
pub(super) fn without_disc(name: &str) -> (String, Option<u8>) {
    let lower = name.to_ascii_lowercase();
    DISC_TAGS
        .iter()
        .find_map(|tag| {
            // Lowering ASCII letters keeps every place in the text.
            let (before, _) = name.split_at_checked(lower.find(tag)?)?;
            let (_, from_tag) = name.split_at_checked(before.len())?;
            let (body, after) = from_tag.split_once(')')?;
            let number = disc_number(body.get(tag.len()..)?)?;
            let before = before.strip_suffix(' ').unwrap_or(before);
            Some((format!("{before}{after}"), Some(number)))
        })
        .unwrap_or_else(|| (name.to_owned(), None))
}

/// `2`, `2 of 3` or `B`.
fn disc_number(text: &str) -> Option<u8> {
    let digits = text
        .split(|digit: char| !digit.is_ascii_digit())
        .next()
        .unwrap_or_default();
    let number = if digits.is_empty() {
        let mut letters = text.chars();
        let letter = letters.next()?.to_ascii_uppercase();
        let is_alone = !letters
            .next()
            .is_some_and(|next| next.is_ascii_alphabetic());
        let place = ('A'..='Z').position(|other| other == letter && is_alone)?;
        u8::try_from(place).ok()?.checked_add(1)?
    } else {
        digits.parse().ok()?
    };
    (1..=DISC_MAX_NUMBER).contains(&number).then_some(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn articles_move_to_the_front() {
        for (name, shown, sorted_by) in [
            ("Frog Hop, The (U)", "The Frog Hop", "Frog Hop"),
            ("The Frog Hop", "The Frog Hop", "Frog Hop"),
            ("Oeil, L' (F)", "L'Oeil", "Oeil"),
            (
                "This, That, These",
                "This, That, These",
                "This, That, These",
            ),
            ("The ", "The", "The"),
            ("(", "(", "("),
        ] {
            let title = title(name);
            assert_eq!((&*title.shown, &*title.sorted_by), (shown, sorted_by));
        }
    }

    #[test]
    fn disc_numbers_come_out_of_the_name() {
        for (name, without, number) in [
            ("A (USA) (Disc 2)", "A (USA)", Some(2)),
            ("A (disk B) (USA)", "A (USA)", Some(2)),
            ("A (CD3)", "A", Some(3)),
            ("A (Disc 1 of 4)", "A", Some(1)),
            ("A (Disc Station)", "A (Disc Station)", None),
            ("A (Disc 31)", "A (Disc 31)", None),
            ("A (Disc 1", "A (Disc 1", None),
            ("é (Disc 0)", "é (Disc 0)", None),
        ] {
            assert_eq!(without_disc(name), (without.to_owned(), number));
        }
    }
}
