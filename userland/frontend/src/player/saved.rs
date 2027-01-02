//! The save states of the game that is played, as its pause menu lists them.

use std::path::{Path, PathBuf};

use super::keeper::Job;
use super::session::Session;
use crate::draw::picture::Picture;
use crate::draw::shelf::{Art, Shelf};
use crate::menu::view::{Row, SavesView};
use crate::saves::SaveState;

/// What loading a save does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    /// It is loaded at once.
    Here,
    /// Its disc is unpacked, but another one is in the console: the game starts again with it.
    OtherDisc,
    /// Its disc has to be unpacked first, which the menus see to.
    Unpack,
}

#[derive(Debug)]
pub(super) struct Saved {
    /// Those that load in this emulator and version, newest first.
    list: Vec<SaveState>,
    /// The one on another disc that the user goes on from once this game is over.
    pub(super) chosen: Option<SaveState>,
    /// The folder for unpacked games.
    unpacked: PathBuf,
    /// The pictures that were looked at since the game was paused.
    pictures: Shelf,
    /// The last picture that the keeper was asked for.
    asked: Option<PathBuf>,
}

impl Saved {
    pub(super) fn new(list: Vec<SaveState>, unpacked: PathBuf) -> Self {
        Self {
            list,
            chosen: None,
            unpacked,
            pictures: Shelf::default(),
            asked: None,
        }
    }

    /// Something was saved or deleted.
    pub(super) fn update(&mut self, list: Vec<SaveState>) {
        self.list = list;
    }

    pub(super) const fn count(&self) -> usize {
        self.list.len()
    }

    pub(super) fn get(&self, place: usize) -> Option<&SaveState> {
        self.list.get(place)
    }

    pub(super) fn remove(&mut self, place: usize) -> Option<SaveState> {
        (place < self.list.len()).then(|| self.list.remove(place))
    }

    pub(super) const fn pictures(&self) -> &Shelf {
        &self.pictures
    }

    /// The game goes on, and needs the memory more.
    pub(super) fn forget_pictures(&mut self) {
        self.pictures.clear();
        self.asked = None;
    }

    pub(super) fn put_picture(&mut self, path: PathBuf, picture: Option<Picture>) {
        self.pictures.put(Art::Save(path), picture);
    }

    /// What it takes to see the picture of a save, unless it is known or on its way.
    pub(super) fn picture_wanted(&mut self, place: usize) -> Option<Job> {
        let path = self.list.get(place)?.picture();
        if self.pictures.knows(&Art::Save(path.clone())) || self.asked.as_ref() == Some(&path) {
            return None;
        }
        self.asked = Some(path.clone());
        Some(Job::Picture(path))
    }

    pub(super) fn way(&self, session: &Session, save: &SaveState) -> Way {
        let disc = save.name.disc;
        if disc == session.disc {
            Way::Here
        } else if self.has_disc(&session.file, disc) {
            Way::OtherDisc
        } else {
            Way::Unpack
        }
    }

    /// Unpacked discs are folders beside each other. A game that never needs unpacking has all of its discs.
    fn has_disc(&self, file: &Path, disc: u8) -> bool {
        let mut folders = file.ancestors().skip(2);
        let is_unpacked = file.starts_with(&self.unpacked);
        let game = folders.next().filter(|_| is_unpacked);
        game.is_none_or(|game| game.join(disc.to_string()).is_dir())
    }

    /// The list with this save chosen, at a time.
    pub(super) fn view(
        &self,
        session: &Session,
        (place, is_unloadable): (usize, bool),
        now: u64,
    ) -> SavesView {
        let row = |save: &SaveState| {
            let when = save.name.when(now, session.zone);
            Row::new(when, save.name.details(session.discs))
        };
        let chosen = self.list.get(place);
        let way = chosen.map_or(Way::Here, |save| self.way(session, save));
        let (note, room) = match chosen {
            Some(_) if is_unloadable => ("This save can’t be loaded.".to_owned(), ""),
            Some(save) if way == Way::Unpack => (
                format!("Disc {} isn’t unpacked.", save.name.disc),
                "Your place is saved before you quit.",
            ),
            Some(_) | None => (String::new(), ""),
        };
        SavesView {
            rows: self.list.iter().map(row).collect(),
            focus: place,
            picture: chosen.map(SaveState::picture),
            shape: session.shape,
            note,
            room: room.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Duration;

    use super::*;
    use crate::files::remove_folder;
    use crate::idle::Patience;
    use crate::saves::read_name;
    use crate::test_folder::test_folder;
    use crate::zone::Zone;

    fn session(file: PathBuf) -> Session {
        Session {
            emulator: "pcsx_rearmed".to_owned(),
            file,
            saves: PathBuf::new(),
            version: "Trip".to_owned(),
            title: "Trip".to_owned(),
            state: None,
            begins_paused: false,
            disc: 2,
            discs: 3,
            shape: 1333,
            patience: Patience {
                rest: Duration::ZERO,
                sleep: Duration::ZERO,
            },
            zone: Zone::named("Asia/Tokyo").unwrap(),
            players: Vec::new(),
            movie: None,
        }
    }

    fn saves(unpacked: &Path) -> Saved {
        let names = ["3-d2-5-e.auto.state", "2-d1-5-e.state", "1-d3-5-e.state"];
        let state = |name: &str| SaveState {
            name: read_name(name).unwrap(),
            version: "Trip".to_owned(),
            path: name.into(),
        };
        Saved::new(names.map(state).to_vec(), unpacked.to_owned())
    }

    #[test]
    fn a_save_on_another_disc_starts_the_game_again_if_that_is_unpacked() {
        let folder = test_folder("other-discs");
        fs::create_dir_all(folder.join("psx/Trip/1")).unwrap();
        let saved = saves(&folder);
        let ways = |file: PathBuf| {
            let session = session(file);
            [0, 1, 2].map(|place| saved.way(&session, saved.get(place).unwrap()))
        };
        let unpacked = ways(folder.join("psx/Trip/2/Trip.cue"));
        assert_eq!(unpacked, [Way::Here, Way::OtherDisc, Way::Unpack]);
        let as_it_is = ways("/games/roms/psx/Trip (Disc 2).chd".into());
        assert_eq!(as_it_is, [Way::Here, Way::OtherDisc, Way::OtherDisc]);
        remove_folder(&folder).unwrap();
    }

    #[test]
    fn the_list_says_what_it_takes_to_load_a_save() {
        let saved = saves(Path::new("/games/cache"));
        let session = session("/games/cache/psx/Trip/2/Trip.cue".into());
        let view = |place, is_unloadable| saved.view(&session, (place, is_unloadable), 0);
        assert_eq!(view(0, false).rows[0].value, "Disc 2, saved when you quit");
        assert_eq!(
            (view(0, false).note, view(0, false).room),
            Default::default()
        );
        assert_eq!(view(1, false).note, "Disc 1 isn’t unpacked.");
        assert_eq!(view(0, true).note, "This save can’t be loaded.");
    }

    #[test]
    fn a_picture_is_asked_for_once() {
        let mut saved = saves(Path::new("/games/cache"));
        assert!(saved.picture_wanted(0).is_some() && saved.picture_wanted(0).is_none());
        saved.put_picture("3-d2-5-e.auto.jpg".into(), None);
        assert!(saved.picture_wanted(1).is_some() && saved.picture_wanted(0).is_none());
        saved.forget_pictures();
        assert!(saved.picture_wanted(0).is_some() && saved.picture_wanted(9).is_none());
    }
}
