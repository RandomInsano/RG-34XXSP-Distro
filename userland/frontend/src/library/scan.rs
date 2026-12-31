//! Looks at the drive for games. Reading a large archive's list takes a while, so this runs on its own thread.
//!
//! The card's filesystem finds a file by reading its folder from the start, so opening every file, or only asking for
//! its size, takes minutes for a folder with thousands. The names alone take less than a second. So a file that is
//! known by its name is taken as it is, unless unpacking it shows that it was replaced.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::mem;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use super::index::{self, Content, Extent, FoundFile, Member};
use crate::archive::{self, Listing, Selection, base_name};
use crate::consoles::{CONSOLES, Console, Media};
use crate::drive::Drive;
use crate::files;
use crate::limits::GAME_FOLDER_MAX_DEPTH;

const INDEX: &str = ".library";

/// After at least so many new files, what was found so far is written down and shown. A new card takes minutes to look
/// through.
const NEW_FILES_AT_ONCE: usize = 1000;

/// What was on the drive the last time.
///
/// # Errors
///
/// When there is an index but it cannot be read.
pub fn remembered(drive: &Drive) -> io::Result<Vec<FoundFile>> {
    let text = files::load(&drive.games().join(INDEX))?.unwrap_or_default();
    Ok(index::parse(&String::from_utf8_lossy(&text)))
}

/// Looks at the drive again. Gives `None` when nothing has changed; else remembers what there is. `doubted` is the path
/// of a file to read again even if it is known. `show` gets what there is so far when there is much to read.
///
/// # Errors
///
/// When the drive is not here or cannot be read. What was remembered still stands.
pub fn scan(
    drive: &Drive,
    doubted: Option<&str>,
    show: &mut dyn FnMut(Vec<FoundFile>),
) -> io::Result<Option<Vec<FoundFile>>> {
    // Held, so that it cannot go to a computer halfway: every game would seem to be gone.
    let _held = drive.hold()?;
    let known = remembered(drive).unwrap_or_default();
    let count = known.len();
    let known = known.into_iter().map(|file| (file.path.clone(), file));
    let mut scan = Scan {
        drive,
        doubted,
        show,
        known: known.collect(),
        found: Vec::new(),
        new_files: 0,
        is_changed: false,
    };
    scan.look_in_games()?;
    if !scan.is_changed && scan.found.len() == count {
        return Ok(None);
    }
    remember(drive, scan.found).map(Some)
}

fn remember(drive: &Drive, mut found: Vec<FoundFile>) -> io::Result<Vec<FoundFile>> {
    found.sort_by(|one, other| one.path.cmp(&other.path));
    let text = index::to_text(&found);
    files::write(&drive.games().join(INDEX), text.as_bytes())?;
    Ok(found)
}

/// Something in a folder.
struct Entry {
    name: String,
    is_folder: bool,
}

/// What is in a folder and can be written in the index. Files that start with a dot are a computer's own.
fn entries_in(folder: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        // The folder itself says so: this does not look for the file.
        let is_folder = entry.file_type()?.is_dir();
        let name = entry.file_name().into_string();
        let name = name.ok().filter(|name| is_usable(name));
        entries.extend(name.map(|name| Entry { name, is_folder }));
    }
    Ok(entries)
}

fn is_usable(name: &str) -> bool {
    !base_name(name).starts_with('.') && !name.contains(['\t', '\n', '\r'])
}

fn is_wanted(console: &Console, name: &str) -> bool {
    index::is_archive(name) || index::is_movie(console, name) || console.has_game_ending(name)
}

struct Scan<'a> {
    drive: &'a Drive,
    doubted: Option<&'a str>,
    show: &'a mut dyn FnMut(Vec<FoundFile>),
    /// What was there the last time and was not seen yet.
    known: HashMap<String, FoundFile>,
    found: Vec<FoundFile>,
    /// Since they were last shown.
    new_files: usize,
    is_changed: bool,
}

impl Scan<'_> {
    fn look_in_games(&mut self) -> io::Result<()> {
        for Entry { name, .. } in entries_in(&self.drive.games())? {
            let is_named = |folder: &&str| folder.eq_ignore_ascii_case(&name);
            let mut consoles = CONSOLES.iter();
            if let Some(console) = consoles.find(|console| console.folders.iter().any(is_named)) {
                self.look_in(console, &format!("roms/{name}"), 0);
            }
        }
        Ok(())
    }

    fn look_in(&mut self, console: &'static Console, folder: &str, depth: usize) {
        let Ok(entries) = entries_in(&self.drive.file(folder)) else {
            // Not being able to read a folder does not mean that its games are gone.
            let inside = format!("{folder}/");
            let known = mem::take(&mut self.known).into_iter();
            let (kept, known) = known.partition(|(path, _)| path.starts_with(&inside));
            self.known = known;
            let kept: HashMap<_, _> = kept;
            self.found.extend(kept.into_values());
            return;
        };
        for Entry { name, is_folder } in entries {
            let path = format!("{folder}/{name}");
            if is_folder && depth < GAME_FOLDER_MAX_DEPTH {
                self.look_in(console, &path, depth.saturating_add(1));
            } else if !is_folder && is_wanted(console, &name) {
                self.look_at(console, path);
            }
        }
    }

    fn look_at(&mut self, console: &'static Console, path: String) {
        let known = self.known.remove(&path);
        let known = known.filter(|known| known.console == console);
        let is_doubted = self.doubted == Some(&*path);
        // A damaged archive may have been replaced by a good one. There are few of them.
        let is_sure = |known: &FoundFile| !is_doubted && known.content != Content::Archive(vec![]);
        if let Some(known) = known.clone().filter(is_sure) {
            return self.found.push(known);
        }
        let Ok(about) = fs::metadata(self.drive.file(&path)) else {
            return;
        };
        let (size, changed) = (about.size(), about.mtime());
        let is_same = |known: &FoundFile| (known.size, known.changed) == (size, changed);
        if let Some(known) = known.filter(is_same) {
            return self.found.push(known);
        }
        self.add(FoundFile {
            console,
            path,
            size,
            changed,
            content: Content::Game,
        });
    }

    fn add(&mut self, mut file: FoundFile) {
        if index::is_archive(&file.path) {
            // A damaged archive has no games. It is looked at again once it changes.
            let listing = archive::list(&self.drive.file(&file.path)).unwrap_or_default();
            file.content = Content::Archive(members(file.console, &listing));
        } else if index::is_movie(file.console, &file.path) {
            file.content = Content::Movie;
        }
        self.found.push(file);
        self.is_changed = true;
        self.new_files = self.new_files.saturating_add(1);
        // More of them the longer the list is, as all of it is written each time.
        if self.new_files >= NEW_FILES_AT_ONCE.max(self.found.len() / 4) {
            self.new_files = 0;
            self.show_so_far();
        }
    }

    /// Files that were there the last time still count: they may only not have had their turn.
    fn show_so_far(&mut self) {
        let mut found = self.found.clone();
        found.extend(self.known.values().cloned());
        // If it cannot be written now, the end of the scan reports it.
        if let Ok(found) = remember(self.drive, found) {
            (self.show)(found);
        }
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

    fn look(drive: &Drive) -> io::Result<Option<Vec<FoundFile>>> {
        scan(drive, None, &mut |_| ())
    }

    #[test]
    fn a_known_file_is_only_read_again_when_in_doubt() {
        let folder = test_folder("scan-doubt");
        let drive = Drive::in_folder(folder.clone());
        let game = folder.join("roms/gb/A.gb");
        fs::create_dir_all(folder.join("roms/gb")).unwrap();
        fs::write(&game, "a").unwrap();
        look(&drive).unwrap();
        fs::write(&game, "longer").unwrap();
        assert_eq!(look(&drive).unwrap(), None);
        let found = scan(&drive, Some("roms/gb/A.gb"), &mut |_| ()).unwrap();
        assert_eq!(found.unwrap()[0].size, 6);
        files::remove_folder(&folder).unwrap();
    }

    #[test]
    fn a_damaged_archive_is_read_again_once_it_changes() {
        let folder = test_folder("scan-damaged");
        let drive = Drive::in_folder(folder.clone());
        let archive = folder.join("roms/gb/A.zip");
        fs::create_dir_all(folder.join("roms/gb")).unwrap();
        fs::write(&archive, "damaged").unwrap();
        look(&drive).unwrap();
        assert_eq!(look(&drive).unwrap(), None);
        fs::write(&archive, "another one").unwrap();
        assert_eq!(look(&drive).unwrap().unwrap()[0].size, 11);
        files::remove_folder(&folder).unwrap();
    }

    #[test]
    fn a_long_look_keeps_and_shows_what_it_has() {
        let folder = test_folder("scan-long");
        let drive = Drive::in_folder(folder.clone());
        fs::create_dir_all(folder.join("roms/gb")).unwrap();
        fs::write(folder.join("roms/gb/Old.gb"), "a").unwrap();
        look(&drive).unwrap();
        for number in 0..NEW_FILES_AT_ONCE {
            fs::write(folder.join(format!("roms/gb/{number}.gb")), "a").unwrap();
        }
        let mut shown = Vec::new();
        let mut show = |found: Vec<FoundFile>| {
            assert_eq!(remembered(&drive).unwrap(), found);
            shown.push(found.len());
        };
        let found = scan(&drive, None, &mut show).unwrap().unwrap();
        assert_eq!(shown, [NEW_FILES_AT_ONCE + 1]);
        assert_eq!(found.len(), NEW_FILES_AT_ONCE + 1);
        files::remove_folder(&folder).unwrap();
    }

    #[test]
    fn a_second_look_finds_nothing_new() {
        let folder = test_folder("scan");
        let drive = Drive::in_folder(folder.clone());
        assert!(look(&drive).is_err(), "there is no roms folder yet");
        fs::create_dir_all(folder.join("roms/NES/more")).unwrap();
        fs::write(folder.join("roms/NES/more/A.nes"), "a").unwrap();
        fs::write(folder.join("roms/NES/._A.nes"), "a").unwrap();
        fs::write(folder.join("roms/NES/B.zip"), "not an archive").unwrap();
        let found = look(&drive).unwrap().unwrap();
        let paths: Vec<_> = found.iter().map(|file| &*file.path).collect();
        assert_eq!(paths, ["roms/NES/B.zip", "roms/NES/more/A.nes"]);
        assert_eq!(found[0].content, Content::Archive(Vec::new()));
        assert_eq!(look(&drive).unwrap(), None);
        assert_eq!(remembered(&drive).unwrap(), found);
        fs::remove_file(folder.join("roms/NES/B.zip")).unwrap();
        assert_eq!(look(&drive).unwrap().unwrap().len(), 1);
        files::remove_folder(&folder).unwrap();
    }
}
