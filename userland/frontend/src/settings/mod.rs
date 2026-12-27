//! The user's choices and history: `saves/frontend.txt`, lines of what it is, about which game, and a value, with
//! tabs between. Lists of games are in order.

use std::io;

pub mod preferences;

use crate::drive::Drive;
use crate::files;

/// What a line is about. The names are in the user's file: never change one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    /// The version of a game to use.
    Version,
    /// The disc of a game to use.
    Disc,
    /// The emulator for a game.
    Emulator,
    /// The emulator for all games of a console that have none of their own.
    ConsoleEmulator,
    /// A setting, named by the id.
    Setting,
    /// Whether a game is a known copy, and the version that was looked at.
    Copy,
    /// The player of a controller, by its address.
    Player,
    /// Where to go on after the handheld was switched off.
    Resume,
    /// A disc to go on unpacking then.
    Unpacking,
}

/// A list of games, latest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum History {
    /// Played or unpacked.
    Recent,
    /// Removed to make room.
    Cleared,
}

impl Topic {
    const fn name(self) -> &'static str {
        match self {
            Self::Version => "version",
            Self::Disc => "disc",
            Self::Emulator => "emulator",
            Self::ConsoleEmulator => "console-emulator",
            Self::Setting => "setting",
            Self::Copy => "copy",
            Self::Player => "player",
            Self::Resume => "resume",
            Self::Unpacking => "unpacking",
        }
    }
}

impl History {
    const fn name(self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::Cleared => "cleared",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    what: String,
    id: String,
    value: String,
}

/// Choices and history. Lines of a later version that mean nothing to us are kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    lines: Vec<Line>,
    is_changed: bool,
}

impl Settings {
    /// Reads the settings, or starts without any if there is no file.
    ///
    /// # Errors
    ///
    /// When there is a file but it cannot be read. Do not save new settings over it.
    pub fn load(drive: &Drive) -> io::Result<Self> {
        let text = files::load(&drive.settings())?.unwrap_or_default();
        Ok(Self::parse(&String::from_utf8_lossy(&text)))
    }

    /// Reads settings from text. Lines that make no sense are left out.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let line = |line: &str| {
            let (what, rest) = line.split_once('\t')?;
            let (id, value) = rest.split_once('\t')?;
            Some(Line {
                what: what.to_owned(),
                id: id.to_owned(),
                value: value.to_owned(),
            })
        };
        Self {
            lines: text.split('\n').filter_map(line).collect(),
            is_changed: false,
        }
    }

    /// The settings as text.
    #[must_use]
    pub fn to_text(&self) -> String {
        let line = |Line { what, id, value }: &Line| format!("{what}\t{id}\t{value}\n");
        self.lines.iter().map(line).collect()
    }

    /// The settings to write, if they have changed since the last time.
    pub fn take_changes(&mut self) -> Option<String> {
        std::mem::take(&mut self.is_changed).then(|| self.to_text())
    }

    /// The value for a game, a console or a setting.
    #[must_use]
    pub fn get(&self, topic: Topic, id: &str) -> Option<&str> {
        let place = self.place(topic.name(), id)?;
        self.lines.get(place).map(|line| &*line.value)
    }

    /// Sets a value. A line break or tab, which no value has, becomes a space.
    pub fn set(&mut self, topic: Topic, id: &str, value: &str) {
        let value = value.replace(['\n', '\t'], " ");
        if self.get(topic, id) != Some(&value) {
            self.forget(topic, id);
            self.lines.push(Line {
                what: topic.name().to_owned(),
                id: id.to_owned(),
                value,
            });
            self.is_changed = true;
        }
    }

    /// Forgets a value.
    pub fn forget(&mut self, topic: Topic, id: &str) {
        self.remove(topic.name(), id);
    }

    /// Forgets every value of a kind.
    pub fn clear(&mut self, topic: Topic) {
        let count = self.lines.len();
        self.lines.retain(|line| line.what != topic.name());
        self.is_changed |= self.lines.len() != count;
    }

    /// Every id with a value of this kind, and the value.
    pub fn all(&self, topic: Topic) -> impl Iterator<Item = (&str, &str)> {
        let lines = self.lines.iter();
        lines
            .filter(move |line| line.what == topic.name())
            .map(|line| (&*line.id, &*line.value))
    }

    /// Puts a game at the front of a list.
    pub fn put_first(&mut self, history: History, id: &str) {
        self.remove(history.name(), id);
        let line = Line {
            what: history.name().to_owned(),
            id: id.to_owned(),
            value: String::new(),
        };
        self.lines.insert(0, line);
        self.is_changed = true;
    }

    /// Takes a game off a list.
    pub fn take_off(&mut self, history: History, id: &str) {
        self.remove(history.name(), id);
    }

    /// The games on a list, latest first.
    pub fn list(&self, history: History) -> impl Iterator<Item = &str> {
        let lines = self.lines.iter();
        lines
            .filter(move |line| line.what == history.name())
            .map(|line| &*line.id)
    }

    fn place(&self, what: &str, id: &str) -> Option<usize> {
        let mut lines = self.lines.iter();
        lines.position(|line| line.id == id && line.what == what)
    }

    /// Removes every such line: if there were two, the second would come back to life.
    fn remove(&mut self, what: &str, id: &str) {
        let count = self.lines.len();
        self.lines.retain(|line| line.id != id || line.what != what);
        self.is_changed |= self.lines.len() != count;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::remove_folder;
    use crate::test_folder::test_folder;

    const TEXT: &str = "recent\tgb/B\t\n\
        recent\tgb/A\t\n\
        version\tgb/A\tA (U)\twith a tab\n\
        something\tnew\tof a later version\n\
        setting\tlanguages\t0 7\n";

    #[test]
    fn what_was_written_is_read_back() {
        let settings = Settings::parse(TEXT);
        assert_eq!(settings.to_text(), TEXT);
        let recent: Vec<_> = settings.list(History::Recent).collect();
        assert_eq!(recent, ["gb/B", "gb/A"]);
        assert_eq!(settings.get(Topic::Setting, "languages"), Some("0 7"));
    }

    #[test]
    fn a_list_has_each_game_once() {
        let mut settings = Settings::parse(TEXT);
        settings.put_first(History::Recent, "gb/A");
        settings.put_first(History::Cleared, "gb/A");
        let recent: Vec<_> = settings.list(History::Recent).collect();
        assert_eq!(recent, ["gb/A", "gb/B"]);
        settings.take_off(History::Recent, "gb/A");
        assert_eq!(settings.list(History::Recent).count(), 1);
        assert_eq!(settings.list(History::Cleared).count(), 1);
    }

    #[test]
    fn a_value_given_twice_does_not_come_back() {
        let mut settings = Settings::parse("disc\tpsx/A\t2\ndisc\tpsx/A\t3\n");
        settings.set(Topic::Disc, "psx/A", "1");
        assert_eq!(settings.to_text(), "disc\tpsx/A\t1\n");
    }

    #[test]
    fn only_changes_are_written() {
        let folder = test_folder("settings");
        let drive = Drive::in_folder(folder.clone());
        let mut settings = Settings::load(&drive).unwrap();
        assert_eq!(settings.take_changes(), None);
        settings.set(Topic::Disc, "psx/A", "2\n3");
        let text = settings.take_changes().unwrap();
        std::fs::create_dir(folder.join("saves")).unwrap();
        files::write(&drive.settings(), text.as_bytes()).unwrap();
        assert_eq!(Settings::load(&drive).unwrap(), settings);
        settings.set(Topic::Disc, "psx/A", "2 3");
        assert_eq!(settings.take_changes(), None);
        remove_folder(&folder).unwrap();
    }

    #[test]
    fn unreadable_settings_are_not_empty_settings() {
        let folder = test_folder("unreadable");
        std::fs::create_dir_all(folder.join("saves/frontend.txt")).unwrap();
        assert!(Settings::load(&Drive::in_folder(folder.clone())).is_err());
        remove_folder(&folder).unwrap();
    }
}
