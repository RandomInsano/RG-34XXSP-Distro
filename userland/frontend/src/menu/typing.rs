//! Typing the password or the name of a Wi-Fi network.

use super::Screen;
use super::page::{Page, Step, hints};
use super::view::{Body, Layer, TypingView};
use super::wifi::Wifi;
use super::world::World;
use crate::key::Key;
use crate::limits::NETWORK_NAME_MAX_LENGTH;
use crate::wifi::Name;

/// Below the letters are five keys, each twice as wide.
pub(crate) const WIDE_ROW: usize = 4;
const COLUMNS: usize = 10;
const WIDE: usize = 5;
const PASSWORD_LENGTH: std::ops::RangeInclusive<usize> = 8..=63;

/// What is being typed.
#[derive(Clone, Debug, PartialEq, Eq)]
enum About {
    Name,
    Password(Name),
    /// Of a network that hides, so nobody knows whether it has one.
    PerhapsPassword(Name),
}

/// The keys, and what was typed so far.
#[derive(Clone, Debug)]
pub(crate) struct TypingPage {
    about: About,
    text: String,
    layer: Layer,
    /// Row and column.
    key: (usize, usize),
    /// The column to come back to from the wide keys.
    column: usize,
}

impl TypingPage {
    const fn new(about: About, text: String) -> Self {
        Self {
            about,
            text,
            layer: Layer::Small,
            key: (2, 4),
            column: 4,
        }
    }

    pub(crate) const fn name() -> Self {
        Self::new(About::Name, String::new())
    }

    /// Goes on with what was typed before.
    pub(crate) fn password(name: Name, wifi: &Wifi) -> Self {
        let draft = wifi.draft(&name);
        Self::new(About::Password(name), draft)
    }

    const fn network(&self) -> Option<&Name> {
        match &self.about {
            About::Name => None,
            About::Password(name) | About::PerhapsPassword(name) => Some(name),
        }
    }

    fn can_send(&self) -> bool {
        let length = self.text.len();
        match self.about {
            About::Name => length > 0,
            About::Password(_) => PASSWORD_LENGTH.contains(&length),
            About::PerhapsPassword(_) => length == 0 || PASSWORD_LENGTH.contains(&length),
        }
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        if key == Key::B {
            if let Some(name) = self.network() {
                world.wifi.keep_draft(name, &self.text);
            }
            return Step::Back;
        } else if key == Key::Start {
            return self.send(&mut world.wifi);
        } else if key == Key::A {
            return self.press_key(&mut world.wifi);
        } else if key == Key::X {
            self.text.pop();
        } else if key == Key::Y {
            self.type_letter(' ');
        } else if key == Key::L1 {
            self.switch(Layer::Capitals);
        } else if key == Key::R1 {
            self.switch(Layer::Symbols);
        } else {
            self.go(key);
        }
        Step::Stay
    }

    fn press_key(&mut self, wifi: &mut Wifi) -> Step {
        let (row, column) = self.key;
        let rows = self.layer.keys();
        if let Some(letter) = rows.get(row).and_then(|row| row.chars().nth(column)) {
            self.type_letter(letter);
            return Step::Stay;
        }
        match column {
            0 => self.switch(Layer::Capitals),
            1 => self.switch(Layer::Symbols),
            2 => self.type_letter(' '),
            3 => drop(self.text.pop()),
            _ => return self.send(wifi),
        }
        Step::Stay
    }

    fn type_letter(&mut self, letter: char) {
        let longest = match self.about {
            About::Name => NETWORK_NAME_MAX_LENGTH,
            About::Password(_) | About::PerhapsPassword(_) => *PASSWORD_LENGTH.end(),
        };
        if self.text.len() < longest {
            self.text.push(letter);
        }
    }

    /// Pressed again, it goes back to the small letters.
    fn switch(&mut self, layer: Layer) {
        self.layer = if self.layer == layer {
            Layer::Small
        } else {
            layer
        };
    }

    /// The ends of rows and columns join up.
    fn go(&mut self, key: Key) {
        let (row, column) = self.key;
        let count = if row == WIDE_ROW { WIDE } else { COLUMNS };
        let next = |place: usize, count: usize| {
            let next = place.saturating_add(1);
            if next < count { next } else { 0 }
        };
        let before = |place: usize, count: usize| {
            let last = count.saturating_sub(1);
            place.checked_sub(1).unwrap_or(last)
        };
        if key == Key::Right {
            self.set_column(next(column, count));
        } else if key == Key::Left {
            self.set_column(before(column, count));
        } else if key == Key::Down {
            self.set_row(next(row, WIDE_ROW.saturating_add(1)));
        } else if key == Key::Up {
            self.set_row(before(row, WIDE_ROW.saturating_add(1)));
        }
    }

    const fn set_column(&mut self, column: usize) {
        self.key.1 = column;
        self.column = if self.key.0 == WIDE_ROW {
            column.saturating_mul(2)
        } else {
            column
        };
    }

    const fn set_row(&mut self, row: usize) {
        let column = if row == WIDE_ROW {
            self.column / 2
        } else {
            self.column
        };
        self.key = (row, column);
    }

    fn send(&self, wifi: &mut Wifi) -> Step {
        if !self.can_send() {
            return Step::Stay;
        }
        let Some(name) = self.network() else {
            let name = Name::new(&self.text);
            let draft = wifi.draft(&name);
            let password = Self::new(About::PerhapsPassword(name), draft);
            return Step::open(Screen::Typing(password));
        };
        wifi.keep_draft(name, &self.text);
        wifi.join(name);
        Step::ToWifi(name.clone())
    }

    /// What is said about the text so far, and whether that is bad news.
    fn note(&self, wifi: &Wifi) -> (&'static str, bool) {
        let Some(name) = self.network() else {
            return ("", false);
        };
        let may_be_empty = matches!(self.about, About::PerhapsPassword(_));
        if wifi.is_wrong(name, &self.text) {
            ("Wrong password. Check it and try again.", true)
        } else if may_be_empty && self.text.is_empty() {
            ("Leave empty if it has no password", false)
        } else if self.text.len() < *PASSWORD_LENGTH.start() {
            ("8 characters or more", false)
        } else {
            ("", false)
        }
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let (note, is_wrong) = self.note(&world.wifi);
        let (title, aside, send) = self.network().map_or_else(
            || ("Other network".to_owned(), "Network name", "Next"),
            |name| (name.to_string(), "Password", "Join"),
        );
        Page {
            title,
            aside: Some(aside.to_owned()),
            body: Body::Typing(TypingView {
                text: self.text.clone(),
                note,
                is_wrong,
                layer: self.layer,
                focus: self.key,
                send,
                can_send: self.can_send(),
            }),
            hints: hints("Type"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(page: &mut TypingPage, keys: &str) {
        let mut world = World::default();
        for key in keys.split(' ') {
            page.press(key.parse().unwrap(), &mut world);
        }
    }

    #[test]
    fn every_character_of_a_password_can_be_typed() {
        let layers = [Layer::Small, Layer::Capitals, Layer::Symbols];
        let keys = layers.iter().flat_map(|layer| layer.keys());
        assert!(keys.clone().all(|row| row.chars().count() == COLUMNS));
        let keys: String = keys.collect();
        let mut all = (b'!'..=b'~').map(char::from);
        assert_eq!(all.find(|letter| !keys.contains(*letter)), None);
    }

    #[test]
    fn the_keys_join_up_at_the_ends_and_keep_their_column() {
        let mut page = TypingPage::name();
        press(&mut page, "RIGHT DOWN DOWN");
        assert_eq!(page.key, (WIDE_ROW, 2));
        press(&mut page, "DOWN");
        assert_eq!(page.key, (0, 5));
        press(&mut page, "UP LEFT LEFT LEFT");
        assert_eq!(page.key, (WIDE_ROW, 4));
        press(&mut page, "UP RIGHT RIGHT");
        assert_eq!(page.key, (3, 0));
    }

    #[test]
    fn the_layers_stay_until_they_are_pressed_again() {
        let mut page = TypingPage::name();
        press(&mut page, "L1 A A R1 A L1 L1 A Y X");
        assert_eq!(page.text, "GG{g");
        press(&mut page, "DOWN DOWN A UP UP A");
        assert_eq!(page.text, "GG{g g");
    }

    #[test]
    fn a_text_is_no_longer_than_it_may_be() {
        let mut page = TypingPage::name();
        press(&mut page, &["A"; 40].join(" "));
        assert_eq!(page.text.len(), NETWORK_NAME_MAX_LENGTH);
    }
}
