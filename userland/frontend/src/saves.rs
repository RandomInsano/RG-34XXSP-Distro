//! Save states: `saves/CONSOLE/GAME/states/VERSION/NUMBER-dDISC-TIME-EMULATOR.state`, with a picture beside each.
//! The one that is made on quitting ends in `.auto.state`; the next takes its place.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::date::{CLOCK_WAS_SET, DAY, HOUR, MINUTE, clock_text, date};
use crate::drive::Drive;
use crate::library::GameId;
use crate::zone::Zone;

const ENDING: &str = ".state";
const AUTOMATIC: &str = ".auto";

/// Why a save state was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveReason {
    /// The user asked for it. It stays until they delete it.
    Asked,
    /// The game was left. The next one takes its place.
    Left,
}

/// What the name of a save state says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveName {
    /// Counts up with each save, whatever the clock says.
    pub number: u32,
    /// The disc that was in the console.
    pub disc: u8,
    /// When, in seconds since 1970, as the clock had it.
    pub time: u64,
    /// The id of the emulator that made it. It loads in no other.
    pub emulator: String,
    /// Why it was made.
    pub reason: SaveReason,
}

/// A save state on the drive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveState {
    /// What its name says.
    pub name: SaveName,
    /// The full name of the game's version that made it. It loads in no other.
    pub version: String,
    /// Its file.
    pub path: PathBuf,
}

/// The save states of every game, newest first.
pub type Saves = HashMap<GameId, Vec<SaveState>>;

/// The folder for the save states of a version, in the folder with the game's saves.
#[must_use]
pub fn folder(saves: &Path, version: &str) -> PathBuf {
    saves.join("states").join(version)
}

/// Reads the name of a save state's file. Anything else gives `None`.
#[must_use]
pub fn read_name(file_name: &str) -> Option<SaveName> {
    let name = file_name.strip_suffix(ENDING)?;
    let (name, reason) = name
        .strip_suffix(AUTOMATIC)
        .map_or((name, SaveReason::Asked), |name| (name, SaveReason::Left));
    let mut parts = name.splitn(4, '-');
    Some(SaveName {
        number: parts.next()?.parse().ok()?,
        disc: parts.next()?.strip_prefix('d')?.parse().ok()?,
        time: parts.next()?.parse().ok()?,
        emulator: parts.next()?.to_owned(),
        reason,
    })
}

impl SaveName {
    /// The name of its file.
    #[must_use]
    pub fn file_name(&self) -> String {
        let Self {
            number,
            disc,
            time,
            emulator,
            reason,
        } = self;
        let automatic = match reason {
            SaveReason::Asked => "",
            SaveReason::Left => AUTOMATIC,
        };
        format!("{number:04}-d{disc}-{time}-{emulator}{automatic}{ENDING}")
    }

    /// When it was made, as people there say it. `now` is in seconds since 1970, by the handheld's clock.
    #[must_use]
    pub fn when(&self, now: u64, zone: Zone) -> String {
        if self.time < CLOCK_WAS_SET {
            return format!("Save {}", self.number);
        }
        match now.checked_sub(self.time) {
            Some(0..MINUTE) => return "Just now".to_owned(),
            Some(ago @ MINUTE..HOUR) => return format!("{} min ago", ago / MINUTE),
            _ => {}
        }
        let (time, now) = (zone.local(self.time), zone.local(now));
        let clock = clock_text(time);
        let days = (now / DAY).checked_sub(time / DAY);
        match days {
            Some(0) => format!("Today, {clock}"),
            Some(1) => format!("Yesterday, {clock}"),
            _ => format!("{}, {clock}", date(time, now)),
        }
    }
}

impl SaveState {
    /// The picture that was saved with it.
    #[must_use]
    pub fn picture(&self) -> PathBuf {
        self.path.with_extension("jpg")
    }
}

/// The save states of every game.
#[must_use]
pub fn look(drive: &Drive) -> Saves {
    let mut saves = Saves::new();
    for (console, folder) in folders_in(&drive.root().join("saves")) {
        for (game, folder) in folders_in(&folder) {
            let found = look_at(&folder);
            if !found.is_empty() {
                saves.insert(GameId::new(&format!("{console}/{game}")), found);
            }
        }
    }
    saves
}

/// The save states in the folder with a game's saves, newest first.
#[must_use]
pub fn look_at(folder: &Path) -> Vec<SaveState> {
    let mut saves = Vec::new();
    for (version, folder) in folders_in(&folder.join("states")) {
        saves.extend(states_in(&folder, &version).unwrap_or_default());
    }
    saves.sort_by_key(|save| Reverse(save.name.number));
    saves
}

fn folders_in(folder: &Path) -> Vec<(String, PathBuf)> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let folders = entries.filter(|entry| entry.path().is_dir());
    folders
        .filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.path())))
        .collect()
}

/// The number for the next save state in a folder: above every other, also those of other discs and emulators.
///
/// # Errors
///
/// When the folder cannot be read.
pub fn next_number(folder: &Path) -> io::Result<u32> {
    let saves = states_in(folder, "")?;
    let highest = saves.iter().map(|save| save.name.number).max();
    Ok(highest.unwrap_or_default().saturating_add(1))
}

fn states_in(folder: &Path, version: &str) -> io::Result<Vec<SaveState>> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut saves = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_str().and_then(read_name);
        let path = entry.path();
        let version = version.to_owned();
        saves.extend(name.map(|name| SaveState {
            name,
            version,
            path,
        }));
    }
    Ok(saves)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::remove_folder;
    use crate::test_folder::test_folder;

    /// 24 December 2026, 14:30.
    const NOW: u64 = 1_798_122_600;

    #[test]
    fn a_name_is_read_as_it_was_written() {
        let name = "0012-d2-1798122600-mednafen_pce_fast.state";
        let save = read_name(name).unwrap();
        assert_eq!((save.number, save.disc, save.time), (12, 2, NOW));
        assert_eq!(save.emulator, "mednafen_pce_fast");
        assert_eq!(save.file_name(), name);
        let left = "0013-d1-5-mgba.auto.state";
        assert_eq!(read_name(left).unwrap().file_name(), left);
        for name in ["", "0012-d2-5-x.jpg", "x-d1-5-a.state", "1-1-5-a.state"] {
            assert_eq!(read_name(name), None, "{name}");
        }
    }

    #[test]
    fn times_are_told_as_people_do() {
        for (time, text) in [
            (NOW - 59, "Just now"),
            (NOW - 150, "2 min ago"),
            (NOW - 5 * HOUR, "Today, 9:30 AM"),
            (NOW - 24 * HOUR, "Yesterday, 2:30 PM"),
            (NOW - 48 * HOUR, "December 22, 2:30 PM"),
            (NOW + 24 * HOUR, "December 25, 2:30 PM"),
            (1_835_395_200, "February 29 2028, 12:00 AM"),
            (5, "Save 7"),
        ] {
            // The same time all year as in Greenwich.
            assert_eq!(when_in("Atlantic/Reykjavik", time), text);
        }
        assert!(when_in("Atlantic/Reykjavik", u64::MAX).contains("2100"));
    }

    #[test]
    fn a_day_begins_when_it_does_where_the_user_is() {
        assert_eq!(when_in("Asia/Tokyo", NOW - 2 * HOUR), "Today, 9:30 PM");
        assert_eq!(
            when_in("Asia/Tokyo", NOW - 24 * HOUR),
            "Yesterday, 11:30 PM"
        );
    }

    fn when_in(zone: &str, time: u64) -> String {
        let name = format!("7-d1-{time}-a.state");
        let save = read_name(&name).unwrap();
        save.when(NOW, Zone::named(zone).unwrap())
    }

    #[test]
    fn saves_are_newest_first() {
        let folder = test_folder("saves");
        let drive = Drive::in_folder(folder.clone());
        assert!(look(&drive).is_empty());
        let game = GameId::new("gb/A");
        let states = super::folder(&drive.saves(&game), "A (U)");
        fs::create_dir_all(&states).unwrap();
        for name in [
            "0002-d1-9-mgba",
            "0010-d1-3-mgba",
            "0011-d1-3-gambatte.auto",
        ] {
            fs::write(states.join(format!("{name}.state")), "").unwrap();
        }
        let saves = look(&drive);
        let numbers: Vec<_> = saves[&game].iter().map(|save| save.name.number).collect();
        assert_eq!(numbers, [11, 10, 2]);
        let newest = &saves[&game][0];
        assert_eq!(newest.version, "A (U)");
        assert_eq!(newest.name.reason, SaveReason::Left);
        assert_eq!(newest.name.emulator, "gambatte");
        assert!(newest.picture().ends_with("0011-d1-3-gambatte.auto.jpg"));
        assert_eq!(next_number(&states).unwrap(), 12);
        remove_folder(&folder).unwrap();
    }
}
