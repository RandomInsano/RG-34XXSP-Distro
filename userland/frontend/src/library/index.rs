//! `.library`: what was on the drive the last time, so that archives are read only once.
//!
//! The first line is `library 1`. `F CONSOLE SIZE CHANGED FILE` is a file, `M SIZE REACH ALL NAME` a game inside the
//! archive above it, with tabs between.

use std::fmt::Write;

use crate::archive::Selection;
use crate::consoles::{Console, console, has_ending};

const FIRST_LINE: &str = "library 1";
const ARCHIVE_ENDINGS: [&str; 3] = ["zip", "7z", "rar"];

/// A file with a game, or an archive with any number of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundFile {
    /// The console whose folder it is in.
    pub console: &'static Console,
    /// Its path on the drive.
    pub path: String,
    /// Its size in bytes.
    pub size: u64,
    /// When it was last changed, in seconds. Only compared, never shown.
    pub changed: i64,
    /// What it holds.
    pub content: Content,
}

/// What a file on the drive holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    /// A game, as it is.
    Game,
    /// Games in an archive. None if it could not be read.
    Archive(Vec<Member>),
    /// The buttons of a speedrun, for the game in the file beside it with the same name.
    Movie,
}

/// A game, or one disc of it, in an archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// The path inside the archive of the file that names it.
    pub name: String,
    /// The bytes it takes when unpacked.
    pub size: u64,
    /// The bytes that have to be unpacked to get it.
    pub reach: u64,
    /// Which files belong to it.
    pub extent: Extent,
}

/// Which files of an archive belong to a game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    /// Only its own: the one file, or for a disc all that are named like it.
    Own,
    /// All of them.
    WholeArchive,
}

/// Whether a file is an archive, by its name.
#[must_use]
pub fn is_archive(name: &str) -> bool {
    has_ending(name, &ARCHIVE_ENDINGS)
}

/// Whether a file is a speedrun for a game of this console, by its name.
#[must_use]
pub fn is_movie(console: &Console, name: &str) -> bool {
    console.id == "snes" && has_ending(name, &["smv"])
}

/// Reads the index. Lines that make no sense are left out, and so are games in a file that is left out.
#[must_use]
pub fn parse(text: &str) -> Vec<FoundFile> {
    let mut lines = text.split('\n');
    let mut found: Vec<FoundFile> = Vec::new();
    if lines.next() != Some(FIRST_LINE) {
        return found;
    }
    let mut is_known = false;
    for line in lines {
        let Some((kind, rest)) = line.split_once('\t') else {
            continue;
        };
        if kind == "F" {
            let file = parse_file(rest);
            is_known = file.is_some();
            found.extend(file);
        } else if let Some(FoundFile {
            content: Content::Archive(members),
            ..
        }) = found.last_mut().filter(|_| is_known && kind == "M")
        {
            members.extend(parse_member(rest));
        }
    }
    found
}

fn parse_file(line: &str) -> Option<FoundFile> {
    let mut parts = line.splitn(4, '\t');
    let console = console(parts.next()?)?;
    let size = parts.next()?.parse().ok()?;
    let changed = parts.next()?.parse().ok()?;
    let path = parts.next()?;
    let is_on_drive = path.starts_with("roms/") && path.split('/').all(|part| part != "..");
    is_on_drive.then(|| FoundFile {
        console,
        path: path.to_owned(),
        size,
        changed,
        content: if is_archive(path) {
            Content::Archive(Vec::new())
        } else if is_movie(console, path) {
            Content::Movie
        } else {
            Content::Game
        },
    })
}

fn parse_member(line: &str) -> Option<Member> {
    let mut parts = line.splitn(4, '\t');
    Some(Member {
        size: parts.next()?.parse().ok()?,
        reach: parts.next()?.parse().ok()?,
        extent: match parts.next()? {
            "1" => Extent::WholeArchive,
            _ => Extent::Own,
        },
        name: parts.next()?.to_owned(),
    })
}

/// Writes the index.
#[must_use]
pub fn to_text(found: &[FoundFile]) -> String {
    let mut text = format!("{FIRST_LINE}\n");
    for file in found {
        let FoundFile {
            size,
            changed,
            path,
            ..
        } = file;
        // Writing to memory cannot fail.
        let _ = writeln!(text, "F\t{}\t{size}\t{changed}\t{path}", file.console.id);
        let members = match &file.content {
            Content::Game | Content::Movie => &[],
            Content::Archive(members) => members.as_slice(),
        };
        for Member {
            name,
            size,
            reach,
            extent,
        } in members
        {
            let all = i32::from(*extent == Extent::WholeArchive);
            let _ = writeln!(text, "M\t{size}\t{reach}\t{all}\t{name}");
        }
    }
    text
}

impl Member {
    /// The files to unpack for it.
    #[must_use]
    pub fn selection(&self, console: &Console) -> Selection {
        use crate::consoles::Media;
        match (self.extent, console.media) {
            (Extent::WholeArchive, _) => Selection::Everything,
            (Extent::Own, Media::Cartridges) => Selection::One(self.name.clone()),
            (Extent::Own, Media::Discs) => {
                Selection::NamedLike(super::build::stem(&self.name).to_owned())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = "library 1\n\
        F\tgb\t100\t1700000000\troms/gb/A (U).7z\n\
        M\t32768\t65536\t0\tA (U) [!].gb\n\
        M\t32768\t98304\t1\tfolder/A (E).gb\n\
        F\tnes\t40\t-5\troms/nes/B.nes\n";

    #[test]
    fn what_was_written_is_read_back() {
        let found = parse(INDEX);
        assert_eq!(found.len(), 2);
        assert_eq!(to_text(&found), INDEX);
        assert_eq!(found[1].content, Content::Game);
    }

    #[test]
    fn games_never_end_up_in_another_archive() {
        let text = "library 1\n\
            F\tgb\t1\t1\troms/gb/A.zip\n\
            F\tunknown\t1\t1\troms/unknown/B.zip\n\
            M\t1\t1\t0\tB.gb\n\
            F\tgb\t1\t1\t../C.zip\n\
            F\tgb\t1\t1\troms/../C.zip\n\
            M\t1\t1\t0\tC.gb\n\
            nonsense\n";
        let found = parse(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].content, Content::Archive(Vec::new()));
    }

    #[test]
    fn an_index_of_another_version_is_not_read() {
        assert_eq!(parse(&INDEX.replace("library 1", "library 2")), []);
        assert_eq!(parse(""), []);
    }
}
