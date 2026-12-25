//! Numbers and sizes as people read them, and the order of names in a list.

/// A number with commas: `12,345`.
#[must_use]
pub fn count(number: usize) -> String {
    let digits = number.to_string();
    let groups = digits.as_bytes().rchunks(3).rev();
    let groups: Vec<_> = groups.map(String::from_utf8_lossy).collect();
    groups.join(",")
}

/// `1 game` or `12 games`.
#[must_use]
pub fn games(number: usize) -> String {
    let word = if number == 1 { "game" } else { "games" };
    format!("{} {word}", count(number))
}

const KILOBYTE: u64 = 1000;
const MEGABYTE: u64 = 1000 * KILOBYTE;
const GIGABYTE: u64 = 1000 * MEGABYTE;

/// A number of bytes: `500 KB`, `34 MB`, `1.5 GB`.
#[must_use]
pub fn size(bytes: u64) -> String {
    let rounded = |unit: u64| bytes.saturating_add(unit / 2).checked_div(unit);
    let rounded = |unit| rounded(unit).unwrap_or_default();
    if bytes == 0 {
        "0 KB".to_owned()
    } else if bytes < MEGABYTE {
        format!("{} KB", (bytes / KILOBYTE).saturating_add(1))
    } else if bytes < GIGABYTE {
        format!("{} MB", rounded(MEGABYTE))
    } else if bytes < 10 * GIGABYTE {
        let tenths = rounded(GIGABYTE / 10);
        format!("{}.{} GB", tenths / 10, tenths % 10)
    } else {
        format!("{} GB", rounded(GIGABYTE))
    }
}

/// Sorts names as people do: 2 before 10, and without regard to capitals or signs in front.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NaturalKey(Vec<Part>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    /// Spaces and other signs come first, so that a name comes before longer ones that start with it.
    Sign(char),
    Number(u64),
    Letter(char),
}

impl NaturalKey {
    /// The key for a name.
    #[must_use]
    pub fn new(name: &str) -> Self {
        let is_sign = |letter: char| letter.is_ascii() && !letter.is_ascii_alphanumeric();
        let mut parts = Vec::new();
        for letter in name.trim_start_matches(is_sign).chars() {
            match (letter.to_digit(10), parts.last_mut()) {
                (Some(digit), Some(Part::Number(number))) => {
                    *number = number.saturating_mul(10).saturating_add(digit.into());
                }
                (Some(digit), _) => parts.push(Part::Number(digit.into())),
                (None, _) if is_sign(letter) => parts.push(Part::Sign(letter)),
                (None, _) => parts.push(Part::Letter(letter.to_ascii_lowercase())),
            }
        }
        Self(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_sizes_are_short() {
        assert_eq!(count(999), "999");
        assert_eq!(count(1_234_567), "1,234,567");
        assert_eq!((games(1), games(0)), ("1 game".into(), "0 games".into()));
        for (bytes, text) in [
            (0, "0 KB"),
            (1, "1 KB"),
            (999_999, "1000 KB"),
            (1_600_000, "2 MB"),
            (1_550_000_000, "1.6 GB"),
            (31_900_000_000, "32 GB"),
        ] {
            assert_eq!(size(bytes), text);
        }
    }

    #[test]
    fn names_sort_as_people_do() {
        let sorted = [
            "'99 Cup",
            "Mega Man",
            "Mega Man 2",
            "mega man 10",
            "Mega Man X",
            "Pokémon",
        ];
        let mut names = sorted;
        names.reverse();
        names.sort_by_key(|name| NaturalKey::new(name));
        assert_eq!(names, sorted);
    }
}
