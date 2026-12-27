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

/// `1 save` or `12 saves`.
#[must_use]
pub fn saves(number: usize) -> String {
    let word = if number == 1 { "save" } else { "saves" };
    format!("{} {word}", count(number))
}

/// Bytes from hexadecimal numbers of two digits each.
#[must_use]
pub fn bytes_from_hex(text: &str) -> Option<Vec<u8>> {
    let (pairs, rest) = text.as_bytes().as_chunks::<2>();
    let digit = |digit: u8| char::from(digit).to_digit(16);
    let bytes = pairs.iter().map(|[high, low]| {
        let value = digit(*high)?.checked_mul(16)?.checked_add(digit(*low)?)?;
        u8::try_from(value).ok()
    });
    bytes.collect::<Option<_>>().filter(|_| rest.is_empty())
}

/// What can be shown of a text from outside.
#[must_use]
pub fn printable(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace(char::is_control, "\u{fffd}")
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

/// Small letters and numbers without accents, with one space between words: what a search compares.
#[must_use]
pub fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for letter in text.chars().flat_map(char::to_lowercase) {
        let letter = without_accent(letter);
        if letter.is_alphanumeric() {
            plain.push(letter);
        } else if !matches!(letter, '\'' | '’') && !plain.ends_with(' ') && !plain.is_empty() {
            plain.push(' ');
        }
    }
    plain
}

const fn without_accent(letter: char) -> char {
    match letter {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è'..='ë' | 'ē' | 'ę' | 'ě' => 'e',
        'ì'..='ï' | 'ī' => 'i',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ś' | 'š' | 'ş' => 's',
        'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        letter => letter,
    }
}

/// Sorts names as people do: 2 before 10, and without regard to capitals or signs in front.
///
/// Bytes that sort like that by themselves, because comparing them is quick: a card may have 100,000 names.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NaturalKey(Vec<u8>);

/// Before a sign. Spaces and other signs come first, so that a name comes before longer ones that start with it.
const SIGN: u8 = 1;
/// Before a number of eight bytes. Letters have no mark: they are all higher than these two.
const NUMBER: u8 = 2;

impl NaturalKey {
    /// The key for a name.
    #[must_use]
    pub fn new(name: &str) -> Self {
        let is_sign = |letter: char| letter.is_ascii() && !letter.is_ascii_alphanumeric();
        let name = name.trim_start_matches(is_sign);
        let mut key = Vec::with_capacity(name.len().saturating_mul(2));
        let mut number = None;
        for letter in name.chars() {
            if let Some(digit) = letter.to_digit(10) {
                let before: u64 = number.unwrap_or_default();
                number = Some(before.saturating_mul(10).saturating_add(digit.into()));
                continue;
            }
            add_number(&mut key, number.take());
            if is_sign(letter) {
                key.push(SIGN);
            }
            let letter = letter.to_ascii_lowercase();
            key.extend_from_slice(letter.encode_utf8(&mut [0; 4]).as_bytes());
        }
        add_number(&mut key, number);
        Self(key)
    }
}

fn add_number(key: &mut Vec<u8>, number: Option<u64>) {
    if let Some(number) = number {
        key.push(NUMBER);
        key.extend(number.to_be_bytes());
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
            "Mega Man - Again",
            "Mega Man 2",
            "Mega Man 2 - Again",
            "mega man 10",
            "Mega Man 300",
            "Mega Man X",
            "Mega Mania",
            "Pokémon",
        ];
        let mut names = sorted;
        names.reverse();
        names.sort_by_key(|name| NaturalKey::new(name));
        assert_eq!(names, sorted);
    }
}
