//! Bluetooth: the devices that were paired, finding new ones, and what to do with each.

use super::Screen;
use super::page::{Cursor, Page, Pressed, Step, ask, hint, plain};
use super::view::{AskView, Body, Hint, ListRow, Row, RowsView, Stir};
use super::world::World;
use crate::bluetooth::{Address, Device, Kind, News, Outcome, Radio, Stage, Status, Wish};
use crate::key::Key;
use crate::limits::DEVICES_MAX;
use crate::seats::Player;

const TITLE: &str = "Bluetooth";

/// What is known about Bluetooth.
#[derive(Debug, Default)]
pub(crate) struct Bluetooth {
    /// None until it was looked at.
    status: Option<Status>,
    /// New devices, in the order they were found. They stay until nobody looks any more.
    found: Vec<Device>,
    /// The order of the others, which holds while the list is open.
    order: Vec<Address>,
    /// The user wants it to look, which it may not have heard yet.
    is_looking: bool,
    /// It is being turned on or off, so what it says is old.
    is_turning: bool,
    /// The device that the user wants to use, until that ends.
    joining: Option<Address>,
    /// The device that did not answer.
    failed: Option<Address>,
    /// These are being disconnected or forgotten. For the user that is done.
    dropped: Vec<Address>,
    forgotten: Vec<Address>,
    /// The settings keep the radio on, so that this page need not wait for it.
    is_prepared: bool,
    wishes: Vec<Wish>,
}

impl Bluetooth {
    pub(crate) fn take_wishes(&mut self) -> Vec<Wish> {
        std::mem::take(&mut self.wishes)
    }

    fn radio(&self) -> Radio {
        let status = self.status.as_ref();
        status.map(|status| status.radio).unwrap_or_default()
    }

    /// Whether there is a list.
    fn is_usable(&self) -> bool {
        matches!(self.radio(), Radio::On | Radio::Idle)
    }

    /// The devices that were paired, and that still count.
    fn saved(&self) -> impl Iterator<Item = &Device> {
        let devices = self.status.iter().flat_map(|status| &status.devices);
        devices.filter(|device| {
            device.stage != Stage::New && !self.forgotten.contains(&device.address)
        })
    }

    fn is_saved(&self, address: Address) -> bool {
        self.saved().any(|device| device.address == address)
    }

    fn is_in_use(&self, device: &Device) -> bool {
        let is_dropped = self.dropped.contains(&device.address);
        device.stage == Stage::Connected && !is_dropped && self.joining != Some(device.address)
    }

    fn in_use(&self) -> impl Iterator<Item = &Device> {
        self.saved().filter(|device| self.is_in_use(device))
    }

    /// Whether anything is connected.
    pub(crate) fn is_connected(&self) -> bool {
        self.in_use().next().is_some()
    }

    /// All in the order of the list: those that were paired, then new ones. None while it is off.
    fn devices(&self) -> Vec<&Device> {
        if !self.is_usable() {
            return Vec::new();
        }
        let place = |device: &&Device| self.order.iter().position(|known| *known == device.address);
        let mut devices: Vec<_> = self.saved().collect();
        // One that was paired just now comes first.
        devices.sort_by_key(place);
        let new = self.found.iter();
        devices.extend(new.filter(|device| !self.is_saved(device.address)));
        devices
    }

    fn device(&self, address: Address) -> Option<&Device> {
        let mut devices = self.devices().into_iter();
        devices.find(|device| device.address == address)
    }

    /// Said in the settings.
    pub(crate) fn summary(&self) -> String {
        let names: Vec<_> = self.in_use().map(|device| &*device.name).collect();
        match (self.radio(), &*names) {
            _ if self.status.is_none() => String::new(),
            (Radio::Off, _) => "Off".to_owned(),
            (Radio::Missing, _) => "Not available".to_owned(),
            (Radio::On | Radio::Idle, []) => "Not connected".to_owned(),
            (Radio::On | Radio::Idle, [name]) => (*name).to_owned(),
            (Radio::On | Radio::Idle, names) => format!("{} connected", names.len()),
        }
    }

    fn looks(&self) -> bool {
        let says_so = self.status.as_ref().is_some_and(|status| status.is_looking);
        (self.is_looking || says_so) && self.joining.is_none()
    }

    fn look(&mut self) {
        if !self.looks() && self.joining.is_none() {
            self.found.clear();
            self.failed = None;
            self.is_looking = true;
            self.wishes.push(Wish::Look);
        }
    }

    /// With nothing paired yet, finding something is the only reason to be here.
    fn look_if_empty(&mut self) {
        if self.saved().next().is_none() {
            self.look();
        }
    }

    fn open(&mut self) {
        if !self.is_usable() {
            return;
        }
        let mut saved: Vec<_> = self.saved().collect();
        saved.sort_by_key(|device| !self.is_in_use(device));
        self.order = saved.into_iter().map(|device| device.address).collect();
        self.look_if_empty();
    }

    /// The user is in the settings.
    pub(crate) fn prepare(&mut self) {
        if self.radio() == Radio::Idle {
            self.is_prepared = true;
            self.wishes.push(Wish::Prepare);
        }
    }

    /// The user leaves the settings.
    pub(crate) fn finish(&mut self) {
        if std::mem::take(&mut self.is_prepared) {
            self.wishes.push(Wish::Leave);
        }
    }

    fn leave(&mut self) {
        self.is_looking = false;
        if let Some(status) = &mut self.status {
            status.is_looking = false;
        }
        self.found.clear();
        self.wishes.push(if self.is_prepared {
            Wish::Rest
        } else {
            Wish::Leave
        });
    }

    fn turn(&mut self) {
        let is_on = self.is_usable();
        self.is_turning = true;
        self.is_prepared = false;
        self.is_looking = false;
        (self.joining, self.failed) = (None, None);
        self.found.clear();
        self.status = Some(Status {
            radio: if is_on { Radio::Off } else { Radio::On },
            ..Status::default()
        });
        let wish = if is_on { Wish::TurnOff } else { Wish::TurnOn };
        self.wishes.push(wish);
    }

    fn join(&mut self, address: Address) {
        let wish = if self.is_saved(address) {
            Wish::Connect(address)
        } else {
            Wish::Pair(address)
        };
        self.is_looking = false;
        self.failed = None;
        self.joining = Some(address);
        self.wishes.push(wish);
    }

    fn disconnect(&mut self, address: Address) {
        self.dropped.push(address);
        self.wishes.push(Wish::Disconnect(address));
    }

    fn forget(&mut self, address: Address) {
        self.joining.take_if(|joining| *joining == address);
        self.failed.take_if(|failed| *failed == address);
        self.found.retain(|device| device.address != address);
        self.forgotten.push(address);
        self.wishes.push(Wish::Forget(address));
    }

    pub(crate) fn hear(&mut self, news: News) {
        match news {
            News::Status(status) if !self.is_turning => self.look_at(status),
            News::Status(_) => {}
            News::Ended(wish, outcome, status) => {
                self.end(wish, outcome);
                if !self.is_turning {
                    self.look_at(status);
                }
                if wish == Wish::TurnOn {
                    self.open();
                }
            }
        }
    }

    fn look_at(&mut self, status: Status) {
        let new = status.devices.iter();
        for device in new.filter(|device| device.stage == Stage::New) {
            let mut found = self.found.iter_mut();
            if let Some(known) = found.find(|known| known.address == device.address) {
                known.clone_from(device);
            } else if self.found.len() < DEVICES_MAX {
                self.found.push(device.clone());
            }
        }
        // It may have come by itself.
        let has_come = |address| status.connected().any(|device| device.address == address);
        self.failed = self.failed.filter(|failed| !has_come(*failed));
        self.status = Some(status);
    }

    fn end(&mut self, wish: Wish, outcome: Outcome) {
        match wish {
            Wish::TurnOn | Wish::TurnOff => self.is_turning = false,
            Wish::Look => self.is_looking = false,
            Wish::Prepare | Wish::Rest | Wish::Leave => {}
            Wish::Pair(address) | Wish::Connect(address) => {
                let is_waited_for = self.joining.take_if(|joining| *joining == address);
                self.failed = is_waited_for.filter(|_| outcome == Outcome::Failed);
            }
            Wish::Disconnect(address) => self.dropped.retain(|other| *other != address),
            Wish::Forget(address) => self.forgotten.retain(|other| *other != address),
        }
    }

    fn state_of(&self, device: &Device) -> (Stir, &'static str) {
        let (address, is_saved) = (Some(device.address), self.is_saved(device.address));
        if self.is_in_use(device) {
            (Stir::Calm, "Connected")
        } else if self.joining == address {
            let what = if is_saved { "Connecting" } else { "Pairing" };
            (Stir::Busy, what)
        } else if self.failed == address {
            (
                Stir::Trouble,
                if is_saved {
                    "Couldn’t connect"
                } else {
                    "Couldn’t pair"
                },
            )
        } else if is_saved {
            (Stir::Calm, "Not connected")
        } else {
            (Stir::Calm, device.kind.text())
        }
    }

    fn row(&self, device: &Device) -> ListRow {
        let (stir, value) = self.state_of(device);
        let is_saved = self.is_saved(device.address);
        ListRow {
            row: Row::new(&*device.name, value),
            group: if is_saved {
                "Your devices"
            } else {
                "New devices"
            },
            stir,
            ..ListRow::default()
        }
    }

    /// The last row, which finds new devices.
    fn look_row(&self) -> ListRow {
        let is_first_look = self
            .found
            .iter()
            .all(|device| self.is_saved(device.address));
        let (label, stir) = if self.looks() {
            ("Looking for new devices", Stir::Busy)
        } else if is_first_look {
            ("Find new devices", Stir::Calm)
        } else {
            ("Look again", Stir::Calm)
        };
        ListRow {
            stir,
            ..ListRow::new(label, "")
        }
    }

    fn note(&self) -> &'static str {
        match self.radio() {
            Radio::Off => "Bluetooth is off",
            Radio::Missing => "Bluetooth isn’t answering. Restarting may help.",
            Radio::On | Radio::Idle if self.looks() => {
                "Put your headphones or controller in pairing mode and it shows up here."
            }
            Radio::On | Radio::Idle => "",
        }
    }
}

/// What the buttons act on in the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum At {
    #[default]
    First,
    Device(Address),
    /// The row that finds new ones.
    Look,
}

/// The devices there are.
#[derive(Clone, Debug, Default)]
pub(crate) struct BluetoothPage {
    at: At,
}

impl BluetoothPage {
    /// Looks for devices if there are none.
    pub(crate) fn new(world: &mut World) -> Self {
        world.bluetooth.open();
        Self::default()
    }

    fn place(&self, devices: &[&Device]) -> usize {
        match self.at {
            At::First => 0,
            At::Look => devices.len(),
            At::Device(address) => {
                let mut devices = devices.iter();
                let place = devices.position(|device| device.address == address);
                place.unwrap_or_default()
            }
        }
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let bluetooth = &mut world.bluetooth;
        if key == Key::X && bluetooth.radio() != Radio::Missing {
            bluetooth.turn();
            self.at = At::First;
            return Step::Stay;
        }
        let devices = bluetooth.devices();
        let mut cursor = Cursor(self.place(&devices));
        let chosen = devices.get(cursor.0).map(|device| (*device).clone());
        let devices: Vec<_> = devices.iter().map(|device| device.address).collect();
        match cursor.press(key, devices.len().saturating_add(1)) {
            Pressed::Back => {
                bluetooth.leave();
                Step::Back
            }
            Pressed::Moved => {
                let device = devices.get(cursor.0).copied();
                self.at = device.map_or(At::Look, At::Device);
                Step::Stay
            }
            Pressed::Chosen(_) => self.pick(chosen, bluetooth),
            Pressed::Other(Key::Y) => self.forget(chosen, bluetooth),
            Pressed::Other(_) => Step::Stay,
        }
    }

    fn pick(&mut self, chosen: Option<Device>, bluetooth: &mut Bluetooth) -> Step {
        let Some(device) = chosen else {
            if bluetooth.is_usable() {
                bluetooth.look();
            }
            return Step::Stay;
        };
        self.at = At::Device(device.address);
        if bluetooth.is_in_use(&device) {
            Step::open(Screen::Device(DevicePage::new(device)))
        } else if bluetooth.joining.is_some() {
            Step::Stay
        } else if bluetooth.failed == Some(device.address) {
            let is_saved = bluetooth.is_saved(device.address);
            Step::open(Screen::AskDevice(AskPage::Failed(FailedPage {
                device,
                is_saved,
            })))
        } else {
            bluetooth.join(device.address);
            Step::Stay
        }
    }

    fn forget(&mut self, chosen: Option<Device>, bluetooth: &Bluetooth) -> Step {
        let chosen = chosen.filter(|device| may_forget(bluetooth, device));
        let Some(device) = chosen else {
            return Step::Stay;
        };
        self.at = At::Device(device.address);
        Step::open(Screen::AskDevice(AskPage::Forget(ForgetPage::new(device))))
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let bluetooth = &world.bluetooth;
        let devices = bluetooth.devices();
        let mut rows = Vec::new();
        if bluetooth.is_usable() {
            rows.extend(devices.iter().map(|device| bluetooth.row(device)));
            rows.push(bluetooth.look_row());
        }
        let focus = self.place(&devices);
        Page {
            title: TITLE.to_owned(),
            aside: Some(String::new()),
            hints: hints(bluetooth, devices.get(focus).copied()),
            body: Body::Rows(RowsView {
                rows,
                focus,
                note: bluetooth.note().to_owned(),
                ..RowsView::default()
            }),
        }
    }
}

/// One in use is forgotten on its own page.
fn may_forget(bluetooth: &Bluetooth, device: &Device) -> bool {
    bluetooth.is_saved(device.address) && !bluetooth.is_in_use(device)
}

/// What A does with a device, or without one with the row that finds new ones.
fn effect(bluetooth: &Bluetooth, chosen: Option<&Device>) -> Option<&'static str> {
    let Some(device) = chosen else {
        let is_idle = bluetooth.is_usable() && !bluetooth.looks() && bluetooth.joining.is_none();
        return is_idle.then_some("Select");
    };
    if bluetooth.is_in_use(device) {
        Some("Select")
    } else if bluetooth.joining.is_some() {
        None
    } else if bluetooth.failed == Some(device.address) {
        Some("Select")
    } else if bluetooth.is_saved(device.address) {
        Some("Connect")
    } else {
        Some("Pair")
    }
}

fn hints(bluetooth: &Bluetooth, chosen: Option<&Device>) -> Vec<Hint> {
    let mut hints = Vec::new();
    hints.extend(effect(bluetooth, chosen).map(|effect| hint("A", effect)));
    hints.push(hint("B", "Back"));
    match bluetooth.radio() {
        Radio::On | Radio::Idle => hints.push(hint("X", "Turn off")),
        Radio::Off => hints.push(hint("X", "Turn on")),
        Radio::Missing => {}
    }
    if chosen.is_some_and(|device| may_forget(bluetooth, device)) {
        hints.push(hint("Y", "Forget"));
    }
    hints
}

/// What can be done with a device in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Deed {
    MoveOn,
    Disconnect,
    Forget,
}

/// A device in use.
#[derive(Clone, Debug)]
pub(crate) struct DevicePage {
    device: Device,
    cursor: Cursor,
}

const fn about(kind: Kind, player: Player) -> &'static str {
    match (kind, player) {
        (Kind::Headphones | Kind::Speaker, _) => {
            "Sound plays here instead of the speaker, slightly behind the picture."
        }
        (Kind::Controller, Player::One) => "Player 1 is shared with the handheld’s own buttons.",
        (Kind::Controller, _) => "The handheld’s own buttons are player 1.",
    }
}

impl DevicePage {
    fn new(device: Device) -> Self {
        let cursor = Cursor::default();
        Self { device, cursor }
    }

    fn deeds(&self) -> &'static [Deed] {
        match self.device.kind {
            Kind::Controller => &[Deed::MoveOn, Deed::Disconnect, Deed::Forget],
            Kind::Headphones | Kind::Speaker => &[Deed::Disconnect, Deed::Forget],
        }
    }

    fn player(&self, world: &World) -> Player {
        world
            .seats
            .of(self.device.address.into())
            .unwrap_or_default()
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let address = self.device.address;
        let deeds = self.deeds();
        let place = match self.cursor.press(key, deeds.len()) {
            Pressed::Back => return Step::Back,
            Pressed::Chosen(place) => place,
            Pressed::Moved | Pressed::Other(_) => return Step::Stay,
        };
        match deeds.get(place) {
            Some(Deed::MoveOn) => {
                world.change_seats(|seats| seats.move_on(address.into()));
                Step::Stay
            }
            Some(Deed::Disconnect) => {
                world.bluetooth.disconnect(address);
                Step::Back
            }
            Some(Deed::Forget) => Step::open(Screen::AskDevice(AskPage::Forget(ForgetPage::new(
                self.device.clone(),
            )))),
            None => Step::Stay,
        }
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let player = self.player(world);
        let row = |deed: &Deed| match deed {
            Deed::MoveOn => Row::new("Plays as", format!("Player {}", player.number())),
            Deed::Disconnect => plain("Disconnect"),
            Deed::Forget => plain("Forget"),
        };
        let deeds = self.deeds();
        // It may have told since this page was opened.
        let now = world.bluetooth.device(self.device.address);
        let battery = now.unwrap_or(&self.device).battery;
        let battery = battery.map_or_else(String::new, |level| format!("Battery {level}%"));
        Page {
            aside: Some(battery),
            ..ask(
                TITLE,
                AskView {
                    title: self.device.name.clone(),
                    text: about(self.device.kind, player).to_owned(),
                    rows: deeds.iter().map(row).collect(),
                    focus: self.cursor.within(deeds.len()),
                },
            )
        }
    }
}

/// Asked before a device is forgotten.
#[derive(Clone, Debug)]
pub(crate) struct ForgetPage {
    device: Device,
    cursor: Cursor,
}

impl ForgetPage {
    fn new(device: Device) -> Self {
        let cursor = Cursor::default();
        Self { device, cursor }
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let address = self.device.address;
        match self.cursor.press(key, 2) {
            Pressed::Chosen(1) => {
                world.bluetooth.forget(address);
                world.change_seats(|seats| seats.forget(address.into()));
                Step::ToBluetooth
            }
            Pressed::Back | Pressed::Chosen(_) => Step::Back,
            Pressed::Moved | Pressed::Other(_) => Step::Stay,
        }
    }

    pub(crate) fn page(&self) -> Page {
        Page {
            aside: Some(String::new()),
            ..ask(
                TITLE,
                AskView {
                    title: format!("Forget {}?", self.device.name),
                    text: "You’ll need to pair it again to use it.".to_owned(),
                    rows: vec![plain("Keep it"), plain("Forget it")],
                    focus: self.cursor.within(2),
                },
            )
        }
    }
}

/// What to do about a device that did not answer.
#[derive(Clone, Debug)]
pub(crate) struct FailedPage {
    device: Device,
    is_saved: bool,
}

impl FailedPage {
    pub(crate) fn press(&self, key: Key, world: &mut World) -> Step {
        match Cursor::default().press(key, 1) {
            Pressed::Back => Step::Back,
            Pressed::Chosen(_) => {
                world.bluetooth.join(self.device.address);
                Step::ToBluetooth
            }
            Pressed::Moved | Pressed::Other(_) => Step::Stay,
        }
    }

    pub(crate) fn page(&self) -> Page {
        let (what, how) = if self.is_saved {
            ("connect to", "turned on")
        } else {
            ("pair with", "still in pairing mode")
        };
        let text = format!(
            "It didn’t answer. Check that it’s {how}, close by, and not connected to something else."
        );
        Page {
            aside: Some(String::new()),
            ..ask(
                TITLE,
                AskView {
                    title: format!("Couldn’t {what} {}", self.device.name),
                    text,
                    rows: vec![plain("Try again")],
                    focus: 0,
                },
            )
        }
    }
}

/// A question about a device.
#[derive(Debug)]
pub(crate) enum AskPage {
    Failed(FailedPage),
    Forget(ForgetPage),
}

impl AskPage {
    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        match self {
            Self::Failed(page) => page.press(key, world),
            Self::Forget(page) => page.press(key, world),
        }
    }

    pub(crate) fn page(&self) -> Page {
        match self {
            Self::Failed(page) => page.page(),
            Self::Forget(page) => page.page(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::request::{Event, Request};
    use super::super::try_out::TryOut;
    use super::*;
    use crate::bluetooth::read_status;
    use crate::seats::Seats;

    const EARS: &str = "00:00:00:00:00:01";
    const PAD: &str = "00:00:00:00:00:02";
    const OTHER: &str = "00:00:00:00:00:03";

    fn address(text: &str) -> Address {
        Address::parse(text).unwrap()
    }

    /// The names are `Ears`, `Pad` and `Other`.
    fn status(lines: &[(&str, &str)]) -> Status {
        let line = |(address, stage): &(&str, &str)| {
            let (kind, name) = match *address {
                EARS => ("headphones", "45617273"),
                PAD => ("controller", "506164"),
                _ => ("controller", "4f74686572"),
            };
            format!("device {address} {kind} {stage} 60 {name}\n")
        };
        let lines: String = lines.iter().map(line).collect();
        read_status(&format!("radio on\n{lines}"))
    }

    fn tell(menus: &mut TryOut, news: News) -> &mut TryOut {
        menus.menus.handle(Event::Bluetooth(news));
        menus
    }

    fn end(menus: &mut TryOut, wish: Wish, lines: &[(&str, &str)]) {
        let news = News::Ended(wish, Outcome::Done, status(lines));
        menus.menus.handle(Event::Bluetooth(news));
    }

    fn wishes(menus: &TryOut) -> Vec<Wish> {
        let requests = menus.requests.iter();
        let wishes = requests.filter_map(|request| {
            if let Request::Bluetooth(wish) = request {
                Some(*wish)
            } else {
                None
            }
        });
        wishes.collect()
    }

    fn opened(lines: &[(&str, &str)]) -> TryOut {
        let mut menus = TryOut::new(1000, &[]);
        tell(&mut menus, News::Status(status(lines)));
        menus.at_setting("Bluetooth").press("A");
        menus
    }

    #[test]
    fn the_first_device_is_found_and_paired() {
        let mut menus = opened(&[]);
        assert_eq!(wishes(&menus), [Wish::Look]);
        menus.shows(&[
            "> Looking for new devices",
            "pairing mode",
            "[B Back, X Turn off]",
        ]);
        end(&mut menus, Wish::Look, &[(EARS, "new")]);
        menus.shows(&[
            "> Ears | Headphones\n  Look again",
            "[A Pair, B Back, X Turn off]",
        ]);
        menus
            .press("A")
            .shows(&["> Ears | Pairing", "[B Back, X Turn off]"]);
        assert_eq!(wishes(&menus), [Wish::Pair(address(EARS))]);
        // It is not among those that are found any more.
        tell(&mut menus, News::Status(status(&[]))).shows(&["> Ears | Pairing"]);
        end(
            &mut menus,
            Wish::Pair(address(EARS)),
            &[(EARS, "connected")],
        );
        menus.shows(&["> Ears | Connected", "  Find new devices", "[A Select,"]);
        menus.press("B").shows(&["> Bluetooth | Ears"]);
        assert_eq!(wishes(&menus), [Wish::Leave]);
        assert!(menus.menus.view().is_linked);
    }

    #[test]
    fn the_radio_is_on_before_anyone_looks() {
        let mut menus = TryOut::new(1000, &[]);
        tell(&mut menus, News::Status(read_status("radio idle")));
        menus.press("Y");
        assert_eq!(wishes(&menus), [Wish::Prepare]);
        end(&mut menus, Wish::Prepare, &[]);
        assert_eq!(wishes(menus.press("DOWN A")), [Wish::Look]);
        assert_eq!(wishes(menus.press("B")), [Wish::Rest]);
        assert_eq!(wishes(menus.press("B")), [Wish::Leave]);
        // It stays on for what was paired.
        tell(&mut menus, News::Status(status(&[(EARS, "saved")])));
        assert_eq!(wishes(menus.press("Y B")), []);
    }

    #[test]
    fn a_device_that_does_not_answer_can_be_tried_again() {
        let mut menus = opened(&[(EARS, "saved")]);
        assert_eq!(wishes(&menus), []);
        menus.shows(&[
            "> Ears | Not connected",
            "[A Connect, B Back, X Turn off, Y Forget]",
        ]);
        let wish = Wish::Connect(address(EARS));
        assert_eq!(wishes(menus.press("A")), [wish]);
        // Nothing else can be done with it, or with others.
        assert_eq!(wishes(menus.press("A DOWN A UP")), []);
        let failed = News::Ended(wish, Outcome::Failed, status(&[(EARS, "saved")]));
        tell(&mut menus, failed).shows(&["> Ears | Couldn’t connect", "A Select"]);
        menus
            .press("A")
            .shows(&["Couldn’t connect to Ears", "turned on, close by"]);
        menus.press("A").shows(&["> Ears | Connecting"]);
        assert_eq!(wishes(&menus), [wish]);
    }

    #[test]
    fn a_device_is_disconnected_and_forgotten() {
        let mut menus = opened(&[(PAD, "saved"), (EARS, "connected")]);
        menus.shows(&["> Ears | Connected\n  Pad | Not connected"]);
        menus.press("A").shows(&[
            "Bluetooth | Battery 60%",
            "Ears\nSound plays here",
            "> Disconnect",
        ]);
        menus
            .press("A")
            .shows(&["> Ears | Not connected", "Y Forget"]);
        assert_eq!(wishes(&menus), [Wish::Disconnect(address(EARS))]);
        // What was seen before that is no news.
        tell(&mut menus, News::Status(status(&[(EARS, "connected")])));
        menus.shows(&["> Ears | Not connected"]);
        menus
            .press("Y")
            .shows(&["Forget Ears?", "pair it again", "> Keep it"]);
        menus.press("DOWN A").shows(&["> Find new devices"]);
        assert_eq!(wishes(&menus), [Wish::Forget(address(EARS))]);
        end(&mut menus, Wish::Forget(address(EARS)), &[]);
        menus.press("B").shows(&["> Bluetooth | Not connected"]);
    }

    #[test]
    fn controllers_change_places() {
        let mut menus = opened(&[(PAD, "connected"), (OTHER, "connected")]);
        let mut seats = Seats::default();
        seats.sit(address(PAD).into());
        seats.sit(address(OTHER).into());
        menus.menus.handle(Event::Seats(seats));
        menus
            .press("A")
            .shows(&["> Plays as | Player 1", "is shared"]);
        menus
            .press("A")
            .shows(&["> Plays as | Player 2", "are player 1"]);
        let is_told = |request: &Request| matches!(request, Request::SetSeats(_));
        assert!(menus.requests.iter().any(is_told));
        menus.press("B DOWN A").shows(&["Other\n", "Player 1"]);
        menus.press("B B").shows(&["> Bluetooth | 2 connected"]);
    }

    #[test]
    fn turning_it_off_empties_the_list() {
        let mut menus = opened(&[(EARS, "connected")]);
        menus
            .press("X")
            .shows(&["Bluetooth is off", "[B Back, X Turn on]"]);
        assert_eq!(wishes(&menus), [Wish::TurnOff]);
        tell(&mut menus, News::Status(status(&[(EARS, "connected")])));
        menus.press("A DOWN Y").shows(&["Bluetooth is off"]);
        let off = News::Ended(Wish::TurnOff, Outcome::Done, read_status("radio off"));
        tell(&mut menus, off)
            .press("B")
            .shows(&["> Bluetooth | Off"]);
        menus.press("A X").shows(&["> Find new devices"]);
        assert_eq!(wishes(&menus), [Wish::TurnOn]);
        end(&mut menus, Wish::TurnOn, &[]);
        menus.press("").shows(&["> Looking for new devices"]);
        assert_eq!(wishes(&menus), [Wish::Look]);
    }

    #[test]
    fn without_bluetooth_there_is_nothing_to_do() {
        let mut menus = TryOut::new(1000, &[]);
        tell(&mut menus, News::Status(read_status("radio missing")));
        menus.at_setting("Bluetooth | Not available").press("A");
        menus.shows(&["isn’t answering", "[B Back]"]).press("X A Y");
        assert_eq!(wishes(&menus), []);
    }
}
