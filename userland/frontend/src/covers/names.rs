//! The names of the pictures in a collection on github.com/libretro-thumbnails, and which one belongs to a game.

use crate::library::Game;
use crate::limits::COVER_NAME_MAX_LENGTH;
use crate::names;

const ENDING: &str = ".png";

/// The pictures of one console.
#[derive(Clone, Debug, Default)]
pub struct CoverNames {
    /// What to find each by, and the name of its file. Sorted.
    names: Vec<(String, String)>,
}

/// Reads GitHub's answer to what is in a folder: `"path": "Name (USA).png"` for each picture, among other things.
#[must_use]
pub fn parse_names(answer: &str) -> CoverNames {
    let paths = answer.split("\"path\":").skip(1);
    let names = paths.filter_map(|text| json_text(text.split_once('"')?.1));
    let is_picture = |name: &String| {
        name.len() <= COVER_NAME_MAX_LENGTH && name.ends_with(ENDING) && !name.contains('/')
    };
    let mut names: Vec<_> = names
        .filter(is_picture)
        .map(|name| (key(name.strip_suffix(ENDING).unwrap_or(&name)), name))
        .collect();
    names.sort();
    CoverNames { names }
}

/// The text up to the closing quotes.
fn json_text(text: &str) -> Option<String> {
    let mut result = String::new();
    let mut letters = text.chars();
    loop {
        match letters.next()? {
            '"' => return Some(result),
            '\\' => match letters.next()? {
                'u' => {
                    let digits: String = letters.by_ref().take(4).collect();
                    result.push(char::from_u32(u32::from_str_radix(&digits, 16).ok()?)?);
                }
                letter => result.push(letter),
            },
            letter => result.push(letter),
        }
    }
}

/// Letters and digits only: `Legend of Zelda, The - X` and `The Legend of Zelda: X` become the same,
/// and so do `Red` and `Red Version`.
fn key(name: &str) -> String {
    let title = names::read(name).title.sorted_by.to_lowercase();
    let title = title.replace(" and ", " ").replace(" version", "");
    title
        .chars()
        .filter(|sign| sign.is_alphanumeric())
        .collect()
}

impl CoverNames {
    /// Whether there are none, so that this was probably no answer at all.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// The file of the picture that fits a game best. `region` is where the version that is played was sold.
    #[must_use]
    pub fn best(&self, game: &Game, region: &str) -> Option<&str> {
        let key = key(&game.title);
        if key.is_empty() {
            return None;
        }
        let start = self.names.partition_point(|(other, _)| *other < key);
        let same = self.names.get(start..)?.iter();
        let same = same.take_while(|(other, _)| *other == key);
        // Of equals the first, which has the fewest tags.
        let mut best: Option<(u8, &str)> = None;
        for (_, name) in same {
            let score = score(name, region);
            if best.is_none_or(|(other, _)| score > other) {
                best = Some((score, name));
            }
        }
        best.map(|(_, name)| name)
    }
}

fn score(name: &str, region: &str) -> u8 {
    let lower = name.to_lowercase();
    let points = [
        (4, !region.is_empty() && name.contains(region)),
        (2, name.contains("USA")),
        (1, !lower.contains("(beta")),
        (1, !lower.contains("(demo")),
    ];
    let given = points.into_iter().filter(|(_, is_given)| *is_given);
    given.fold(0, |sum, (points, _)| sum.saturating_add(points))
}

/// Some files only hold the name of another one, which has the same picture.
#[must_use]
pub fn other_name(file: &[u8]) -> Option<&str> {
    let name = str::from_utf8(file).ok()?.trim();
    let fits = name.len() <= COVER_NAME_MAX_LENGTH;
    (fits && name.ends_with(ENDING) && !name.contains(['/', '\n'])).then_some(name)
}

/// A name as a part of an address.
#[must_use]
pub fn escaped(name: &str) -> String {
    let mut result = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            result.push(byte.into());
        } else {
            result.push_str(&format!("%{byte:02X}"));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consoles::console;
    use crate::library::build::build;
    use crate::library::index::{Content, FoundFile};

    const ANSWER: &str = r#"{"sha":"x","tree":[{"path":"Legend of Zelda, The - A Link (Europe).png","mode":"1"},
        {"path":"Legend of Zelda, The - A Link (USA).png"},{"path":"Legend of Zelda, The - A Link (USA) (Beta).png"},
        {"path":"Pok\u00e9mon - \"Red\" Version (USA).png"},{"path":"sub/dir.png"},{"path":"notes.txt"},{"path":"cut o"#;

    fn game(name: &str) -> Game {
        let file = FoundFile {
            console: console("gb").unwrap(),
            path: format!("roms/gb/{name}.gb"),
            size: 1,
            changed: 1,
            content: Content::Game,
        };
        build(vec![file]).games()[0].clone()
    }

    #[test]
    fn a_game_finds_the_picture_of_its_region() {
        let names = parse_names(ANSWER);
        assert_eq!(names.names.len(), 4);
        let zelda = game("The Legend of Zelda - A Link (U)");
        let of = |region| names.best(&zelda, region);
        assert_eq!(of("USA"), Some("Legend of Zelda, The - A Link (USA).png"));
        assert_eq!(
            of("Europe"),
            Some("Legend of Zelda, The - A Link (Europe).png")
        );
        assert_eq!(of(""), Some("Legend of Zelda, The - A Link (USA).png"));
        let red = game("Pokémon Red (J)");
        assert_eq!(
            names.best(&red, "Japan"),
            Some("Pokémon - \"Red\" Version (USA).png")
        );
        assert_eq!(names.best(&game("Zelda (U)"), "USA"), None);
        assert!(parse_names("<html>rate limit</html>").is_empty());
    }

    #[test]
    fn a_file_may_name_another_one_but_no_folder() {
        assert_eq!(other_name(b"A (USA).png\n"), Some("A (USA).png"));
        for file in [&b"../A.png"[..], b"\x89PNG", b"A.txt", b"", b"A\nB.png"] {
            assert_eq!(other_name(file), None);
        }
    }

    #[test]
    fn names_become_safe_in_an_address() {
        assert_eq!(escaped("Pokémon & A.png"), "Pok%C3%A9mon%20%26%20A.png");
    }
}
