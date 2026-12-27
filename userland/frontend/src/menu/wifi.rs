//! Wi-Fi: the networks there are, joining one, and forgetting it.

use std::collections::HashMap;

use super::Screen;
use super::page::{Cursor, Page, Pressed, Step, ask, hint, plain};
use super::typing::TypingPage;
use super::view::{
    AskView, Body, NetworkRow, NetworkState, NetworksShown, NetworksView, Row, Signal,
};
use super::world::World;
use crate::key::Key;
use crate::wifi::{Heard, Name, News, Password, Radio, Status, Wish};

/// What is known about Wi-Fi.
#[derive(Debug, Default)]
pub(crate) struct Wifi {
    /// None until it was looked at.
    status: Option<Status>,
    /// The networks on the air. Their order holds while the list is open.
    networks: Vec<Heard>,
    is_looking: bool,
    /// The network that the user wants to join, until that ends.
    joining: Option<Name>,
    /// The network that turned the last password down.
    bad: Option<Name>,
    /// The network that did not answer.
    failed: Option<Name>,
    /// Passwords that were typed but have not worked yet, as typing one takes a while.
    drafts: HashMap<Name, Password>,
    wishes: Vec<(u32, Wish)>,
    last_wish: u32,
}

impl Wifi {
    fn wish(&mut self, wish: Wish) {
        self.last_wish = self.last_wish.wrapping_add(1);
        self.wishes.push((self.last_wish, wish));
    }

    pub(crate) fn take_wishes(&mut self) -> Vec<(u32, Wish)> {
        std::mem::take(&mut self.wishes)
    }

    fn radio(&self) -> Radio {
        self.status
            .as_ref()
            .map_or(Radio::On, |status| status.radio)
    }

    fn now(&self) -> Option<&Name> {
        let now = self.status.as_ref()?.now.as_ref();
        now.filter(|_| self.joining.is_none())
    }

    fn next(&self) -> Option<&Name> {
        let next = self.status.as_ref().and_then(|status| status.next.as_ref());
        self.joining.as_ref().or(next)
    }

    fn is_saved(&self, name: &Name) -> bool {
        let status = self.status.as_ref();
        status.is_some_and(|status| status.saved.contains(name))
    }

    fn is_in_use(&self, name: &Name) -> bool {
        [self.now(), self.next()].contains(&Some(name))
    }

    pub(crate) fn heard(&self, name: &Name) -> Option<&Heard> {
        self.networks.iter().find(|heard| heard.name == *name)
    }

    pub(crate) fn draft(&self, name: &Name) -> String {
        let draft = self.drafts.get(name).cloned();
        draft.unwrap_or_default().0
    }

    pub(crate) fn keep_draft(&mut self, name: &Name, text: &str) {
        let password = Password(text.to_owned());
        self.drafts.insert(name.clone(), password);
    }

    /// Whether this password of a network was turned down.
    pub(crate) fn is_wrong(&self, name: &Name, text: &str) -> bool {
        self.bad.as_ref() == Some(name) && self.draft(name) == text
    }

    /// Whether there is a network in use.
    pub(crate) fn is_connected(&self) -> bool {
        self.now().is_some()
    }

    /// Said in the settings.
    pub(crate) fn summary(&self) -> String {
        if self.status.is_none() {
            return String::new();
        }
        match (self.radio(), self.now(), self.next()) {
            (Radio::Off, ..) => "Off".to_owned(),
            (Radio::Missing, ..) => "Not available".to_owned(),
            (Radio::On, Some(now), _) => now.to_string(),
            (Radio::On, None, Some(_)) => "Connecting".to_owned(),
            (Radio::On, None, None) => "Not connected".to_owned(),
        }
    }

    fn look(&mut self) {
        self.is_looking = self.networks.is_empty();
        self.wish(Wish::Look);
    }

    /// The network in use goes first, then those that were joined before.
    fn open(&mut self) {
        if self.radio() != Radio::On {
            return;
        }
        let mut networks = std::mem::take(&mut self.networks);
        networks.sort_by_key(|heard| self.rank(heard));
        self.networks = networks;
        self.look();
    }

    fn rank(&self, heard: &Heard) -> (u8, u8) {
        let rank = if self.is_in_use(&heard.name) {
            0
        } else if self.is_saved(&heard.name) {
            1
        } else {
            2
        };
        (rank, 4_u8.saturating_sub(heard.bars))
    }

    fn turn_on(&mut self) {
        self.status.get_or_insert_default().radio = Radio::On;
        self.wish(Wish::TurnOn);
        self.look();
    }

    fn turn_off(&mut self) {
        let status = self.status.get_or_insert_default();
        (status.radio, status.now, status.next) = (Radio::Off, None, None);
        (self.joining, self.bad) = (None, None);
        self.networks.clear();
        self.is_looking = false;
        self.wish(Wish::TurnOff);
    }

    /// Joins a network, with the password that was typed, or the one that worked before.
    pub(crate) fn join(&mut self, name: &Name) {
        let password = Password(self.draft(name));
        if self.heard(name).is_none() {
            // It hides, so nobody knows how strong it is.
            let heard = Heard {
                name: name.clone(),
                bars: 2,
                is_locked: !password.0.is_empty(),
            };
            self.networks.insert(0, heard);
        }
        self.is_looking = false;
        self.bad = None;
        self.failed.take_if(|failed| failed == name);
        self.joining = Some(name.clone());
        self.wish(Wish::Join(name.clone(), password));
    }

    fn forget(&mut self, name: &Name) {
        self.joining.take_if(|joining| joining == name);
        self.drafts.remove(name);
        if let Some(status) = &mut self.status {
            status.saved.retain(|saved| saved != name);
            for used in [&mut status.now, &mut status.next] {
                used.take_if(|used| used == name);
            }
        }
        self.wish(Wish::Forget(name.clone()));
    }

    /// Takes in what came of the wishes.
    pub(crate) fn hear(&mut self, news: News) {
        match news {
            // An older one does not know yet what was wished for since.
            News::Status(number, status) if number == self.last_wish => {
                self.networks.retain(|_| status.radio == Radio::On);
                self.is_looking &= status.radio == Radio::On;
                self.status = Some(status);
            }
            News::Status(..) => {}
            News::Heard(heard) => self.listed(heard),
            News::Joined(name) => {
                self.drafts.remove(&name);
                self.joining.take_if(|joining| *joining == name);
            }
            News::Refused(name) => {
                self.joining.take_if(|joining| *joining == name);
                self.bad = Some(name);
            }
            News::Failed(name) => {
                self.joining.take_if(|joining| *joining == name);
                self.failed = Some(name);
            }
        }
    }

    /// Those that are listed already stay where they are.
    fn listed(&mut self, mut heard: Vec<Heard>) {
        if self.radio() != Radio::On {
            return;
        }
        if std::mem::take(&mut self.is_looking) {
            heard.sort_by_key(|heard| self.rank(heard));
        }
        let mut networks = std::mem::take(&mut self.networks);
        networks.retain_mut(|old| {
            let Some(place) = heard.iter().position(|new| new.name == old.name) else {
                return self.is_in_use(&old.name);
            };
            *old = heard.remove(place);
            true
        });
        networks.extend(heard);
        self.networks = networks;
    }

    fn state_of(&self, name: &Name) -> (NetworkState, &'static str) {
        if self.now() == Some(name) {
            (NetworkState::Connected, "Connected")
        } else if self.next() == Some(name) {
            (NetworkState::Connecting, "Connecting")
        } else if self.bad.as_ref() == Some(name) {
            (NetworkState::Trouble, "Wrong password")
        } else if self.failed.as_ref() == Some(name) {
            (NetworkState::Trouble, "Couldn’t connect")
        } else if self.is_saved(name) {
            (NetworkState::Other, "Saved")
        } else {
            (NetworkState::Other, "")
        }
    }

    fn row(&self, heard: &Heard) -> NetworkRow {
        let (state, value) = self.state_of(&heard.name);
        NetworkRow {
            row: Row::new(heard.name.to_string(), value),
            state,
            signal: Some(Signal {
                bars: heard.bars,
                is_locked: heard.is_locked,
            }),
        }
    }
}

/// What the buttons act on in the list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum At {
    #[default]
    First,
    Network(Name),
    /// A network that hides.
    Other,
}

/// The networks there are.
#[derive(Clone, Debug, Default)]
pub(crate) struct WifiPage {
    at: At,
}

impl WifiPage {
    /// Looks for networks.
    pub(crate) fn new(world: &mut World) -> Self {
        world.wifi.open();
        Self::default()
    }

    pub(crate) fn go_to(&mut self, name: Name) {
        self.at = At::Network(name);
    }

    /// The place in the list, and how long that is. Nothing if there is no list.
    fn place(&self, wifi: &Wifi) -> Option<(usize, usize)> {
        if wifi.radio() != Radio::On || wifi.is_looking {
            return None;
        }
        let other = wifi.networks.len();
        let place = match &self.at {
            At::First => 0,
            At::Network(name) => {
                let mut networks = wifi.networks.iter();
                networks
                    .position(|heard| heard.name == *name)
                    .unwrap_or_default()
            }
            At::Other => other,
        };
        Some((place, other.saturating_add(1)))
    }

    fn chosen<'a>(&self, wifi: &'a Wifi) -> Option<&'a Heard> {
        let (place, _) = self.place(wifi)?;
        wifi.networks.get(place)
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let wifi = &mut world.wifi;
        if key == Key::X {
            if wifi.radio() == Radio::On {
                wifi.turn_off();
            } else {
                wifi.turn_on();
            }
            self.at = At::First;
            return Step::Stay;
        }
        let (place, count) = self.place(wifi).unwrap_or_default();
        let mut cursor = Cursor(place);
        match cursor.press(key, count) {
            Pressed::Back => Step::Back,
            Pressed::Chosen(_) => self.pick(wifi),
            Pressed::Other(Key::Y) => self.forget(wifi),
            Pressed::Moved => {
                let network = wifi.networks.get(cursor.0);
                self.at = network.map_or(At::Other, |heard| At::Network(heard.name.clone()));
                Step::Stay
            }
            Pressed::Other(_) => Step::Stay,
        }
    }

    fn pick(&mut self, wifi: &mut Wifi) -> Step {
        let Some(heard) = self.chosen(wifi).cloned() else {
            self.at = At::Other;
            return Step::open(Screen::Typing(TypingPage::name()));
        };
        let name = heard.name;
        self.at = At::Network(name.clone());
        let is_bad = wifi.bad.as_ref() == Some(&name);
        if wifi.is_in_use(&name) {
            Step::Stay
        } else if wifi.failed.as_ref() == Some(&name) {
            Step::open(Screen::WifiFailed(FailedPage::new(name)))
        } else if !heard.is_locked || (wifi.is_saved(&name) && !is_bad) {
            wifi.join(&name);
            Step::Stay
        } else {
            Step::open(Screen::Typing(TypingPage::password(name, wifi)))
        }
    }

    fn forget(&mut self, wifi: &Wifi) -> Step {
        let chosen = self.chosen(wifi).map(|heard| heard.name.clone());
        let Some(name) = chosen.filter(|name| wifi.is_saved(name)) else {
            return Step::Stay;
        };
        self.at = At::Network(name.clone());
        Step::open(Screen::ForgetWifi(ForgetPage {
            name,
            cursor: Cursor::default(),
        }))
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let wifi = &world.wifi;
        let shown = match wifi.radio() {
            Radio::Missing => NetworksShown::Missing,
            Radio::Off => NetworksShown::Off,
            Radio::On if wifi.is_looking => NetworksShown::Looking,
            Radio::On => NetworksShown::All,
        };
        let place = self.place(wifi);
        let mut rows = Vec::new();
        if place.is_some() {
            rows.extend(wifi.networks.iter().map(|heard| wifi.row(heard)));
            rows.push(NetworkRow {
                row: plain("Other network"),
                state: NetworkState::Other,
                signal: None,
            });
        }
        Page {
            title: "Wi-Fi".to_owned(),
            aside: Some(String::new()),
            body: Body::Networks(NetworksView {
                shown,
                rows,
                focus: place.map_or(0, |(place, _)| place),
            }),
            hints: self.hints(wifi),
        }
    }

    fn hints(&self, wifi: &Wifi) -> Vec<super::view::Hint> {
        let chosen = self.chosen(wifi).map(|heard| &heard.name);
        let mut hints = Vec::new();
        if self.place(wifi).is_some() && !chosen.is_some_and(|name| wifi.is_in_use(name)) {
            let joins = chosen.is_some_and(|name| wifi.failed.as_ref() != Some(name));
            hints.push(hint("A", if joins { "Join" } else { "Select" }));
        }
        hints.push(hint("B", "Back"));
        let is_on = wifi.radio() == Radio::On;
        hints.push(hint("X", if is_on { "Turn off" } else { "Turn on" }));
        if chosen.is_some_and(|name| wifi.is_saved(name)) {
            hints.push(hint("Y", "Forget"));
        }
        hints
    }
}

/// Asked before a network is forgotten.
#[derive(Clone, Debug)]
pub(crate) struct ForgetPage {
    name: Name,
    cursor: Cursor,
}

impl ForgetPage {
    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        match self.cursor.press(key, 2) {
            Pressed::Chosen(1) => {
                world.wifi.forget(&self.name);
                Step::Back
            }
            Pressed::Back | Pressed::Chosen(_) => Step::Back,
            Pressed::Moved | Pressed::Other(_) => Step::Stay,
        }
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let heard = world.wifi.heard(&self.name);
        let text = if heard.is_some_and(|heard| !heard.is_locked) {
            "It won’t be joined by itself any more."
        } else {
            "You’ll need its password to join again."
        };
        ask(
            "Wi-Fi",
            AskView {
                title: format!("Forget {}?", self.name),
                text: text.to_owned(),
                rows: vec![plain("Keep it"), plain("Forget it")],
                focus: self.cursor.within(2),
            },
        )
    }
}

/// What to do about a network that did not answer.
#[derive(Clone, Debug)]
pub(crate) struct FailedPage {
    name: Name,
    cursor: Cursor,
}

impl FailedPage {
    const fn new(name: Name) -> Self {
        let cursor = Cursor(0);
        Self { name, cursor }
    }

    fn count(&self, wifi: &Wifi) -> usize {
        let heard = wifi.heard(&self.name);
        if heard.is_some_and(|heard| heard.is_locked) {
            2
        } else {
            1
        }
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let wifi = &mut world.wifi;
        match self.cursor.press(key, self.count(wifi)) {
            Pressed::Back => Step::Back,
            Pressed::Chosen(0) => {
                wifi.join(&self.name);
                Step::ToWifi(self.name.clone())
            }
            Pressed::Chosen(_) => {
                let typing = TypingPage::password(self.name.clone(), wifi);
                Step::open(Screen::Typing(typing))
            }
            Pressed::Moved | Pressed::Other(_) => Step::Stay,
        }
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let wifi = &world.wifi;
        let is_weak = wifi.heard(&self.name).is_some_and(|heard| heard.bars == 1);
        let text = if is_weak {
            "It didn’t answer. Its signal is weak, so moving closer may help."
        } else {
            "It didn’t answer. Restarting the router may help."
        };
        let count = self.count(wifi);
        let mut rows = vec![plain("Try again"), plain("Type the password again")];
        rows.truncate(count);
        ask(
            "Wi-Fi",
            AskView {
                title: format!("Couldn’t connect to {}", self.name),
                text: text.to_owned(),
                rows,
                focus: self.cursor.within(count),
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::request::{Event, Request};
    use super::super::try_out::TryOut;
    use super::*;

    fn locked(name: &str, bars: u8) -> Heard {
        Heard {
            name: Name::new(name),
            bars,
            is_locked: true,
        }
    }

    fn unlocked(name: &str, bars: u8) -> Heard {
        Heard {
            is_locked: false,
            ..locked(name, bars)
        }
    }

    fn tell(menus: &mut TryOut, news: News) -> &mut TryOut {
        menus.menus.handle(Event::Wifi(news));
        menus
    }

    fn wishes(menus: &TryOut) -> Vec<(u32, Wish)> {
        let requests = menus.requests.iter();
        let wishes = requests.filter_map(|request| {
            if let Request::Wifi(number, wish) = request {
                Some((*number, wish.clone()))
            } else {
                None
            }
        });
        wishes.collect()
    }

    fn in_use(name: Name) -> Status {
        Status {
            radio: Radio::On,
            now: Some(name.clone()),
            saved: vec![name],
            ..Status::default()
        }
    }

    /// The list of networks, with these saved and this one in use.
    fn opened(saved: &[&str], now: Option<&str>) -> TryOut {
        let mut menus = TryOut::new(1000, &[]);
        let status = Status {
            radio: Radio::On,
            now: now.map(Name::new),
            next: None,
            saved: saved.iter().copied().map(Name::new).collect(),
            is_refused: false,
        };
        tell(&mut menus, News::Status(0, status));
        menus.press("Y A").shows(&["Looking"]);
        assert_eq!(wishes(&menus), [(1, Wish::Look)]);
        let found = vec![
            locked("Maple House", 4),
            unlocked("Corner Cafe", 3),
            locked("Cedar 12", 1),
        ];
        tell(&mut menus, News::Heard(found));
        menus
    }

    #[test]
    fn the_first_network_is_joined_with_a_password() {
        let mut menus = opened(&[], None);
        menus.shows(&[
            "> Maple House",
            "Other network",
            "[A Join, B Back, X Turn off]",
        ]);
        menus.press("A").shows(&["Maple House | Password"]);
        menus.press("A A A A A A A START");
        menus.shows(&["8 characters or more"]).press("A START");
        let password = Password("gggggggg".to_owned());
        let name = Name::new("Maple House");
        assert_eq!(wishes(&menus), [(2, Wish::Join(name.clone(), password))]);
        menus.shows(&["> Maple House | Connecting", "[B Back, X Turn off]"]);
        tell(&mut menus, News::Refused(name.clone())).shows(&["> Maple House | Wrong password"]);
        menus
            .press("A")
            .shows(&["“gggggggg”", "Wrong password. Check it"]);
        menus
            .press("X")
            .shows(&["“ggggggg”", "8 characters or more"]);
        menus.press("B A").shows(&["“ggggggg”"]).press("Y START");
        tell(&mut menus, News::Joined(name.clone()));
        let status = in_use(name);
        // What was seen before the last wish does not count.
        tell(&mut menus, News::Status(2, status.clone())).shows(&["> Maple House\n"]);
        tell(&mut menus, News::Status(3, status)).shows(&["> Maple House | Connected", "Y Forget"]);
        menus.press("B").shows(&["> Wi-Fi | Maple House"]);
    }

    #[test]
    fn known_networks_come_first_and_need_no_password() {
        let mut menus = opened(&["Cedar 12", "Corner Cafe"], Some("Cedar 12"));
        menus.shows(&["> Cedar 12 | Connected\n  Corner Cafe | Saved\n  Maple House"]);
        menus.press("DOWN A").shows(&["> Corner Cafe | Connecting"]);
        let cafe = Name::new("Corner Cafe");
        assert_eq!(wishes(&menus), [(2, Wish::Join(cafe, Password::default()))]);
        menus
            .press("Y")
            .shows(&["Forget Corner Cafe?", "by itself"]);
        menus.press("DOWN A").shows(&["> Corner Cafe\n"]);
        menus.press("UP Y A").shows(&["> Cedar 12"]);
    }

    #[test]
    fn a_network_that_does_not_answer_can_be_tried_again() {
        let mut menus = opened(&[], None);
        menus.press("DOWN DOWN A A A A A A A A A START");
        let cedar = Name::new("Cedar 12");
        tell(&mut menus, News::Failed(cedar.clone())).shows(&["Couldn’t connect", "A Select"]);
        menus
            .press("A")
            .shows(&["Couldn’t connect to Cedar 12", "weak"]);
        menus.press("DOWN A").shows(&["“gggggggg”"]);
        menus.press("B UP A").shows(&["> Cedar 12 | Connecting"]);
        let password = Password("gggggggg".to_owned());
        assert_eq!(wishes(&menus), [(3, Wish::Join(cedar, password))]);
    }

    #[test]
    fn a_hidden_network_is_joined_by_its_name() {
        let mut menus = opened(&[], None);
        menus.press("DOWN DOWN DOWN A");
        menus.shows(&["Other network | Network name", "Next"]);
        menus.press("START").shows(&["Other network"]);
        menus.press("A A START");
        menus.shows(&["gg | Password", "Leave empty if it has no password"]);
        menus.press("B").shows(&["“gg”", "Other network |"]);
        menus
            .press("START START")
            .shows(&["> gg | Connecting", "Maple House"]);
    }

    #[test]
    fn turning_it_off_empties_the_list() {
        let mut menus = opened(&["Cedar 12"], Some("Cedar 12"));
        menus.press("X").shows(&["Off", "[B Back, X Turn on]"]);
        assert_eq!(wishes(&menus), [(2, Wish::TurnOff)]);
        // Nothing can be chosen, and an answer that comes late changes nothing.
        tell(&mut menus, News::Heard(vec![locked("Late", 2)]));
        menus.press("A DOWN Y").shows(&["Wi-Fi |", "Off"]);
        menus.press("B").shows(&["> Wi-Fi | Off"]);
        menus.press("A X").shows(&["Looking"]);
        assert_eq!(wishes(&menus), [(3, Wish::TurnOn), (4, Wish::Look)]);
    }

    #[test]
    fn a_new_look_leaves_the_list_in_its_order() {
        let mut menus = opened(&[], None);
        menus.press("DOWN");
        let found = vec![locked("New", 4), unlocked("Corner Cafe", 1)];
        tell(&mut menus, News::Heard(found));
        menus.shows(&["> Corner Cafe\n  New\n  Other network"]);
    }
}
