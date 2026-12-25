//! Looks at the drive for games. Reading a large archive's list takes a while, so this runs on its own thread.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use super::index::{self, Content, Extent, FoundFile, Member};
use crate::archive::{self, Listing, Selection, base_name};
use crate::consoles::{CONSOLES, Console, Media};
use crate::drive::Drive;
use crate::files;
use crate::limits::GAME_FOLDER_MAX_DEPTH;

const INDEX: &str = ".library";

/// What was on the drive the last time.
///
/// # Errors
///
/// When there is an index but it cannot be read.
pub fn remembered(drive: &Drive) -> io::Result<Vec<FoundFile>> {
    let text = files::load(&drive.games().join(INDEX))?.unwrap_or_default();
    Ok(index::parse(&String::from_utf8_lossy(&text)))
}

/// Looks at the drive again. Gives `None` when nothing has changed; else remembers what there is.
///
/// # Errors
///
/// When the drive is not here or cannot be read. What was remembered still stands.
pub fn scan(drive: &Drive) -> io::Result<Option<Vec<FoundFile>>> {
    // Held, so that it cannot go to a computer halfway: every game would seem to be gone.
    let _held = drive.hold()?;
    let known = remembered(drive).unwrap_or_default();
    let count = known.len();
    let mut scan = Scan {
        drive,
        known: known
            .into_iter()
            .map(|file| (file.path.clone(), file))
            .collect(),
        found: Vec::new(),
        is_changed: false,
    };
    scan.look_in_games()?;
    let mut found = scan.found;
    if !scan.is_changed && found.len() == count {
        return Ok(None);
    }
    found.sort_by(|one, other| one.path.cmp(&other.path));
    files::write(
        &drive.games().join(INDEX),
        index::to_text(&found).as_bytes(),
    )?;
    Ok(Some(found))
}

/// The names in a folder that can be written in the index. Files that start with a dot are a computer's own.
fn names_in(folder: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)? {
        let name = entry?.file_name().into_string();
        names.extend(name.ok().filter(|name| is_usable(name)));
    }
    Ok(names)
}

fn is_usable(name: &str) -> bool {
    !base_name(name).starts_with('.') && !name.contains(['\t', '\n', '\r'])
}

struct Scan<'a> {
    drive: &'a Drive,
    known: HashMap<String, FoundFile>,
    found: Vec<FoundFile>,
    is_changed: bool,
}

impl Scan<'_> {
    fn look_in_games(&mut self) -> io::Result<()> {
        for name in names_in(&self.drive.games())? {
            let is_named = |folder: &&str| folder.eq_ignore_ascii_case(&name);
            let mut consoles = CONSOLES.iter();
            if let Some(console) = consoles.find(|console| console.folders.iter().any(is_named)) {
                self.look_in(console, &format!("roms/{name}"), 0);
            }
        }
        Ok(())
    }

    fn look_in(&mut self, console: &'static Console, folder: &str, depth: usize) {
        let Ok(names) = names_in(&self.drive.file(folder)) else {
            // Not being able to read a folder does not mean that its games are gone.
            let inside = format!("{folder}/");
            let known = self
                .known
                .values()
                .filter(|file| file.path.starts_with(&inside));
            self.found.extend(known.cloned());
            return;
        };
        for name in names {
            let path = format!("{folder}/{name}");
            let Ok(about) = fs::metadata(self.drive.file(&path)) else {
                continue;
            };
            if about.is_dir() && depth < GAME_FOLDER_MAX_DEPTH {
                self.look_in(console, &path, depth.saturating_add(1));
            } else if about.is_file()
                && (index::is_archive(&name) || console.has_game_ending(&name))
            {
                self.add(FoundFile {
                    console,
                    path,
                    size: about.size(),
                    changed: about.mtime(),
                    content: Content::Game,
                });
            }
        }
    }

    fn add(&mut self, mut file: FoundFile) {
        let is_same = |known: &FoundFile| {
            let FoundFile {
                console,
                size,
                changed,
                ..
            } = known;
            (*console, *size, *changed) == (file.console, file.size, file.changed)
        };
        if let Some(known) = self.known.remove(&file.path).filter(is_same) {
            self.found.push(known);
            return;
        }
        self.is_changed = true;
        if index::is_archive(&file.path) {
            // A damaged archive has no games. It is looked at again once it changes.
            let listing = archive::list(&self.drive.file(&file.path)).unwrap_or_default();
            file.content = Content::Archive(members(file.console, &listing));
        }
        self.found.push(file);
    }
}

/// Which files in an archive are games. A disc is its `.cue` and every file named like it.
fn members(console: &Console, listing: &Listing) -> Vec<Member> {
    let is_game = |name: &str| console.has_game_ending(name) && is_usable(name);
    let games: Vec<_> = listing
        .0
        .iter()
        .filter(|file| is_game(&file.name))
        .collect();
    let extent = if console.media == Media::Discs && games.len() == 1 {
        Extent::WholeArchive
    } else {
        Extent::Own
    };
    let member = |name: &str| {
        let mut member = Member {
            name: name.to_owned(),
            size: 0,
            reach: 0,
            extent,
        };
        let selection: Selection = member.selection(console);
        member.size = listing.size(&selection);
        member.reach = listing.reach(&selection);
        member
    };
    games.into_iter().map(|file| member(&file.name)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::ListedFile;
    use crate::consoles::console;
    use crate::test_folder::test_folder;

    fn listing(files: &[(&str, u64)]) -> Listing {
        let file = |(name, size): &(&str, u64)| ListedFile {
            name: (*name).to_owned(),
            size: *size,
            block: 0,
        };
        Listing(files.iter().map(file).collect())
    }

    #[test]
    fn a_disc_is_every_file_named_like_it() {
        let files = [
            ("A (Disc 1).cue", 1),
            ("A (Disc 1).bin", 10),
            ("A (Disc 2).cue", 2),
            ("A (Disc 2).bin", 20),
        ];
        let found = members(console("psx").unwrap(), &listing(&files));
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].size, found[0].reach), (11, 11));
        assert_eq!((found[1].size, found[1].reach), (22, 33));
        let found = members(console("psx").unwrap(), &listing(&files[..2]));
        assert_eq!(found[0].extent, Extent::WholeArchive);
    }

    #[test]
    fn only_games_count() {
        let files = [
            ("read me.txt", 5),
            ("A.gb", 10),
            ("._A.gb", 1),
            ("x/.hidden.gb", 1),
            ("a\tb.gb", 1),
        ];
        let found = members(console("gb").unwrap(), &listing(&files));
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].size, found[0].reach), (10, 15));
    }

    #[test]
    fn a_second_look_finds_nothing_new() {
        let folder = test_folder("scan");
        let drive = Drive::in_folder(folder.clone());
        assert!(scan(&drive).is_err(), "there is no roms folder yet");
        fs::create_dir_all(folder.join("roms/NES/more")).unwrap();
        fs::write(folder.join("roms/NES/more/A.nes"), "a").unwrap();
        fs::write(folder.join("roms/NES/._A.nes"), "a").unwrap();
        fs::write(folder.join("roms/NES/B.zip"), "not an archive").unwrap();
        let found = scan(&drive).unwrap().unwrap();
        let paths: Vec<_> = found.iter().map(|file| &*file.path).collect();
        assert_eq!(paths, ["roms/NES/B.zip", "roms/NES/more/A.nes"]);
        assert_eq!(found[0].content, Content::Archive(Vec::new()));
        assert_eq!(scan(&drive).unwrap(), None);
        assert_eq!(remembered(&drive).unwrap(), found);
        fs::remove_file(folder.join("roms/NES/B.zip")).unwrap();
        assert_eq!(scan(&drive).unwrap().unwrap().len(), 1);
        files::remove_folder(&folder).unwrap();
    }
}
