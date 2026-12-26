//! What each screen shows and does. Nothing here draws, waits or touches the drive: button presses and events go in,
//! a [`View`] and [`Request`]s come out.

use std::collections::HashSet;
use std::time::Duration;

mod console;
mod discs;
mod emulators;
mod game;
mod home;
mod languages;
mod last_best;
mod listing;
mod make_room;
mod page;
mod remove;
pub mod request;
mod resume;
pub mod room;
mod saves;
mod search;
mod settings;
mod storage;
mod try_out;
mod typing;
mod unpacking;
mod versions;
pub mod view;
mod wifi;
mod world;

pub use console::ACROSS as GAMES_ACROSS;
pub use search::KEYS as SEARCH_KEYS;

use crate::key::Key;
use crate::library::GameId;
use crate::power::{Off, PowerMenu, Pressed, Situation};
use crate::text;
use game::GamePage;
use home::Home;
use page::{Page, Step};
use request::{Check, DriveState, Event, Order, Request, Trouble};
use resume::Resume;
use unpacking::Want;
use view::{Body, Header, Side, Tone, View};
use world::{Knowledge, Notice, Start, World};

/// A screen, with what only it has to remember.
#[derive(Debug)]
pub(crate) enum Screen {
    Home(Home),
    Console(console::ConsolePage),
    Search(search::Search),
    Game(GamePage),
    Versions(versions::VersionsPage),
    Discs(discs::DiscsPage),
    Saves(saves::SavesPage),
    DeleteSave(saves::DeletePage),
    Emulators(emulators::EmulatorsPage),
    EmulatorScope(emulators::ScopePage),
    Storage(storage::StoragePage),
    Remove(remove::RemovePage),
    Room(make_room::RoomPage),
    Leaving(make_room::LeavingPage),
    Settings(settings::SettingsPage),
    Languages(languages::LanguagesPage),
    Wifi(wifi::WifiPage),
    Typing(typing::TypingPage),
    WifiFailed(wifi::FailedPage),
    ForgetWifi(wifi::ForgetPage),
}

impl Screen {
    fn press(&mut self, key: Key, world: &mut World) -> Step {
        match self {
            Self::Home(screen) => screen.press(key, world),
            Self::Console(screen) => screen.press(key, world),
            Self::Search(screen) => screen.press(key, world),
            Self::Game(screen) => screen.press(key, world),
            Self::Versions(screen) => screen.press(key, world),
            Self::Discs(screen) => screen.press(key, world),
            Self::Saves(screen) => screen.press(key, world),
            Self::DeleteSave(screen) => screen.press(key, world),
            Self::Emulators(screen) => screen.press(key, world),
            Self::EmulatorScope(screen) => screen.press(key, world),
            Self::Storage(screen) => screen.press(key, world),
            Self::Remove(screen) => screen.press(key, world),
            Self::Room(screen) => screen.press(key, world),
            Self::Leaving(screen) => screen.press(key, world),
            Self::Settings(screen) => screen.press(key, world),
            Self::Languages(screen) => screen.press(key, world),
            Self::Wifi(screen) => screen.press(key, world),
            Self::Typing(screen) => screen.press(key, world),
            Self::WifiFailed(screen) => screen.press(key, world),
            Self::ForgetWifi(screen) => screen.press(key, world),
        }
    }

    fn page(&self, world: &World) -> Page {
        match self {
            Self::Home(screen) => screen.page(world),
            Self::Console(screen) => screen.page(world),
            Self::Search(screen) => screen.page(world),
            Self::Game(screen) => screen.page(world),
            Self::Versions(screen) => screen.page(world),
            Self::Discs(screen) => screen.page(world),
            Self::Saves(screen) => screen.page(world),
            Self::DeleteSave(screen) => screen.page(world),
            Self::Emulators(screen) => screen.page(world),
            Self::EmulatorScope(screen) => screen.page(world),
            Self::Storage(screen) => screen.page(world),
            Self::Remove(screen) => screen.page(world),
            Self::Room(screen) => screen.page(world),
            Self::Leaving(screen) => screen.page(world),
            Self::Settings(screen) => screen.page(world),
            Self::Languages(screen) => screen.page(world),
            Self::Wifi(screen) => screen.page(world),
            Self::Typing(screen) => screen.page(world),
            Self::WifiFailed(screen) => screen.page(world),
            Self::ForgetWifi(screen) => screen.page(world),
        }
    }

    /// Tells one list from another, apart from what kind of screen it is.
    fn place(&self) -> String {
        match self {
            Self::Console(screen) => screen.place(),
            Self::Versions(screen) => screen.place(),
            Self::Game(screen) => screen.game.to_string(),
            Self::Home(_)
            | Self::Search(_)
            | Self::Discs(_)
            | Self::Saves(_)
            | Self::DeleteSave(_)
            | Self::Emulators(_)
            | Self::EmulatorScope(_)
            | Self::Storage(_)
            | Self::Remove(_)
            | Self::Room(_)
            | Self::Leaving(_)
            | Self::Settings(_)
            | Self::Languages(_)
            | Self::Wifi(_)
            | Self::Typing(_)
            | Self::WifiFailed(_)
            | Self::ForgetWifi(_) => String::new(),
        }
    }

    /// Whether news about other games is told here.
    const fn tells_news(&self) -> bool {
        matches!(
            self,
            Self::Home(_) | Self::Console(_) | Self::Game(_) | Self::Settings(_)
        )
    }
}

/// The menus.
#[derive(Debug)]
pub struct Menus {
    world: World,
    /// The open screen is the last; Back leads to the one before it.
    screens: Vec<Screen>,
    /// The way to the open screen from the one beside it.
    side: Side,
    power: Option<PowerMenu>,
    /// What the handheld was doing when it was switched off, until its games are found or a button is pressed.
    resume: Resume,
}

impl Menus {
    /// The home screen, without any games yet. `emulators` are the ids of those that are installed.
    #[must_use]
    pub fn new(emulators: HashSet<String>) -> Self {
        let world = World {
            installed: emulators,
            ..World::default()
        };
        Self {
            world,
            screens: vec![Screen::Home(Home::default())],
            side: Side::default(),
            power: None,
            resume: Resume::default(),
        }
    }

    /// Tells the menus what time it is, in seconds since 1970.
    pub const fn set_time(&mut self, now: u64) {
        self.world.now = now;
    }

    /// Tells the menus which consoles have a list of known copies.
    pub fn set_lists(&mut self, consoles: HashSet<String>) {
        self.world.lists = consoles;
    }

    /// The game to look up in those lists now: the one whose page is open, or is below the open one.
    #[must_use]
    pub fn check(&self) -> Option<Check> {
        if self.power.is_some() || self.world.drive != DriveState::Here {
            return None;
        }
        let open = self.screens.iter().rev().find_map(|screen| {
            if let Screen::Game(page) = screen {
                Some(&page.game)
            } else {
                None
            }
        })?;
        self.world.check(self.world.game(open)?)
    }

    /// Whether box art may be downloaded.
    #[must_use]
    pub const fn downloads_covers(&self) -> bool {
        self.world.preferences.downloads_covers
    }

    /// How long until the screen rests when nobody presses a button. No time at all: never.
    #[must_use]
    pub fn rest_after(&self) -> Duration {
        self.world.preferences.rest_after.duration()
    }

    /// The battery's level in percent, if there is one.
    #[must_use]
    pub const fn battery(&self) -> Option<u8> {
        self.world.battery
    }

    /// The screen rests now. The power menu does not wait for that to end.
    pub const fn rest(&mut self) {
        self.power = None;
    }

    /// Whether something is being unpacked.
    #[must_use]
    pub const fn is_unpacking(&self) -> bool {
        !self.world.jobs.is_empty()
    }

    /// Whether changes to Wi-Fi can be seen, now or on the way back.
    #[must_use]
    pub fn watches_wifi(&self) -> bool {
        let mut screens = self.screens.iter();
        screens.any(|screen| matches!(screen, Screen::Settings(_)))
    }

    /// Everything the menus want done since the last time.
    pub fn take_requests(&mut self) -> Vec<Request> {
        self.world.take_requests()
    }

    /// Reacts to a button.
    pub fn press(&mut self, key: Key) {
        self.resume = Resume::default();
        if key == Key::Power || self.power.is_some() {
            return self.press_power(key);
        }
        if self.world.drive != DriveState::Here {
            return;
        }
        let Some(screen) = self.screens.last_mut() else {
            return;
        };
        if key == Key::Start
            && screen.tells_news()
            && let Some(Notice::Failed(game)) = self.world.notice.clone()
        {
            return self.follow(Step::open(Screen::Game(GamePage::new(&game))));
        }
        let step = screen.press(key, &mut self.world);
        self.side = if key == Key::L1 {
            Side::Left
        } else {
            Side::Right
        };
        self.follow(step);
    }

    /// The power menu opens over every screen, also without the games drive.
    fn press_power(&mut self, key: Key) {
        let Some(power) = &mut self.power else {
            self.power = Some(PowerMenu::default());
            return;
        };
        match power.press(key) {
            Pressed::Nothing => {}
            Pressed::Close => self.power = None,
            Pressed::Chose(off) => self.put_away(off, None),
        }
    }

    /// Sleeps or switches off. `played` is the game that did so, if its place is saved.
    pub fn put_away(&mut self, off: Off, played: Option<&Order>) {
        self.power = None;
        let play = played.map(|order| (order.disc, order.game.clone()));
        let resume = match off {
            Off::Sleep => Resume::default(),
            Off::Hibernate => Resume::of(&self.world, &self.screens, play),
            Off::ShutDown => Resume::of(&self.world, &[], None),
        };
        resume.store(&mut self.world.settings);
        self.world.off = Some(off);
    }

    /// Goes back to where the handheld was switched off, as soon as its games are known.
    fn resume(&mut self) {
        let is_ready = self.world.knowledge == Knowledge::Complete;
        if self.resume.is_empty() || !(is_ready || self.resume.is_possible(&self.world)) {
            return;
        }
        let resume = std::mem::take(&mut self.resume);
        if let Some(screens) = resume.go_on(&mut self.world) {
            self.screens = screens;
        }
    }

    fn follow(&mut self, step: Step) {
        match step {
            Step::Stay => return,
            Step::Back => {
                if self.screens.len() > 1 {
                    self.screens.pop();
                }
            }
            Step::Open(screen) => self.screens.push(*screen),
            Step::ToGame(above) => {
                self.return_to(|screen| matches!(screen, Screen::Game(_)));
                if let Some(Screen::Game(page)) = self.screens.last_mut() {
                    page.land();
                }
                self.screens.extend(above.map(|screen| *screen));
            }
            Step::ToWifi(name) => {
                self.return_to(|screen| matches!(screen, Screen::Wifi(_)));
                if let Some(Screen::Wifi(page)) = self.screens.last_mut() {
                    page.go_to(name);
                }
            }
            Step::ToSettings => self.return_to(|screen| matches!(screen, Screen::Settings(_))),
        }
        self.arrive();
    }

    /// Closes every screen above the last one of a kind, if there is one.
    fn return_to(&mut self, is_wanted: impl Fn(&Screen) -> bool) {
        if let Some(place) = self.screens.iter().rposition(is_wanted) {
            self.screens.truncate(place.saturating_add(1));
        }
    }

    /// Whoever sees the page of a game needs no notice about it.
    fn arrive(&mut self) {
        match self.screens.last_mut() {
            Some(Screen::Game(page)) => self.world.dismiss(&page.game),
            Some(Screen::Search(search)) => search.look(&self.world),
            _ => {}
        }
    }

    /// Takes in something that happened outside.
    pub fn handle(&mut self, event: Event) {
        let world = &mut self.world;
        match event {
            Event::Library(contents) => {
                world.library_seen(*contents);
                self.resume();
                self.search_again();
            }
            Event::LibraryIsComplete => {
                world.knowledge = Knowledge::Complete;
                self.resume();
            }
            Event::Settings(settings) => {
                world.settings_read(settings);
                self.resume = Resume::take(&mut world.settings);
            }
            Event::Storage(storage) => world.storage_seen(*storage),
            Event::Saves(saves) => world.saves = saves,
            Event::Progressed(job, bytes) => world.progressed(job, bytes),
            Event::JobEnded(job, result) => {
                let want = world.job_ended(job, result);
                want.iter().for_each(|want| self.unpacked(want));
            }
            Event::GameEnded(game, result) => self.game_ended(game, result),
            Event::Checking(check, percent) => world.checking = Some((check, percent)),
            Event::Checked(check, copy) => world.checked(check, copy),
            Event::Drive(state) => world.drive = state,
            Event::Battery(level) => world.battery = level,
            Event::Wifi(news) => world.wifi.hear(news),
        }
    }

    /// There are other games than when the user searched.
    fn search_again(&mut self) {
        if let Some(Screen::Search(search)) = self.screens.last_mut() {
            search.look(&self.world);
        }
    }

    fn game_ended(&mut self, game: GameId, result: Result<(), Trouble>) {
        if let Err(trouble) = result {
            self.world.troubles.insert(game, trouble);
        }
        self.follow(Step::ToGame(None));
    }

    /// A disc that was wanted is there, or could not be unpacked. If its page is open, it may start.
    fn unpacked(&mut self, want: &Want) {
        let world = &mut self.world;
        let library = world.library.clone();
        let Some(game) = library.game(&want.game) else {
            return;
        };
        let (is_offered, is_open) = match self.screens.last() {
            Some(Screen::Versions(page)) => (page.place() == want.game.as_str(), false),
            Some(Screen::Game(page)) if page.game == want.game => {
                (false, world.disc_of(game).0 == want.disc)
            }
            _ => (false, false),
        };
        if is_offered {
            world.dismiss(&want.game);
        }
        if !is_open {
            return;
        }
        world.dismiss(&want.game);
        if !world.has_disc(game, want.disc) {
            return;
        }
        let save = want.save.as_ref();
        // Another emulator may have been chosen since.
        let save = save.filter(|(save, _)| world.saves_of(game).any(|other| other == save));
        let (save, start) = save.map_or((None, world.start), |(save, start)| {
            (Some(save.clone()), *start)
        });
        if start == Start::WhenReady {
            world.play(&want.game, want.disc, save.as_ref());
        }
    }

    /// What the screen shows now.
    #[must_use]
    pub fn view(&self) -> View {
        let away = away(self.world.drive);
        let screen = self.screens.last().filter(|_| away.is_none());
        let page = screen.map(|screen| screen.page(&self.world)).or(away);
        let page = page.unwrap_or_else(|| Home::default().page(&self.world));
        let own_place = screen.map_or_else(String::new, Screen::place);
        let news = screen.filter(|screen| screen.tells_news());
        let news = news.and_then(|_| self.news());
        let situation = Situation {
            game: None,
            is_unpacking: self.is_unpacking(),
        };
        let power = self.power.map(|power| power.view(situation));
        let own_hints = page.hints;
        let hints = power.as_ref().map_or(own_hints, |_| {
            vec![page::hint("A", "Select"), page::hint("B", "Cancel")]
        });
        View {
            place: format!("{} {} {own_place}", self.screens.len(), page.title),
            header: self.header(page.title, page.aside, news, &page.body),
            body: page.body,
            hints,
            battery: self.world.battery,
            depth: self.screens.len(),
            side: self.side,
            power,
        }
    }

    fn header(
        &self,
        title: String,
        aside: Option<String>,
        news: Option<(String, Tone)>,
        body: &Body,
    ) -> Header {
        let is_home = matches!(body, Body::Home(_));
        let space = if is_home && news.is_none() {
            page::space_used(&self.world)
        } else {
            String::new()
        };
        let (aside, tone) = news
            .or(aside.map(|aside| (aside, Tone::Quiet)))
            .unwrap_or_else(|| (self.background(), Tone::Quiet));
        Header {
            title,
            aside,
            tone,
            space,
        }
    }

    fn news(&self) -> Option<(String, Tone)> {
        let world = &self.world;
        let notice = world.notice.as_ref()?;
        let game = world.game(notice.game())?;
        let title = &game.title;
        Some(match notice {
            Notice::Failed(_) => (format!("Couldn’t unpack {title}"), Tone::Trouble),
            Notice::Ready(_, disc) if world.disc_of(game).1 > 1 => {
                (format!("{title}, disc {disc} is ready"), Tone::News)
            }
            Notice::Ready(..) => (format!("{title} is ready"), Tone::News),
        })
    }

    /// What goes on in the background.
    fn background(&self) -> String {
        match &*self.world.jobs {
            [] => String::new(),
            [job] => format!("Unpacking {}%", job.percent()),
            jobs => format!("Unpacking {}", text::games(jobs.len())),
        }
    }
}

/// Said while the games are out of reach.
fn away(drive: DriveState) -> Option<Page> {
    let (title, text) = match drive {
        DriveState::Here => return None,
        DriveState::AtComputer => (
            "Your computer has the games",
            "You can add games to the roms folder there. Eject the drive on the computer, or unplug the cable, and \
             your games are back here.",
        ),
        DriveState::Missing => (
            "No games drive",
            "The part of the card that holds your games can’t be read. Restarting the handheld may help.",
        ),
    };
    Some(Page {
        title: title.to_owned(),
        aside: Some(String::new()),
        body: Body::Text(text.to_owned()),
        hints: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::request::{Storage, Trouble};
    use super::try_out::TryOut;
    use super::*;
    use crate::library::GameId;
    use crate::settings::Settings;

    #[test]
    fn a_game_that_stopped_says_so_on_its_page() {
        let mut menus = TryOut::new(1000, &[("psx/Trip", 1, 100)]);
        menus.press("DOWN RIGHT A A A");
        let game = GameId::new("psx/Trip");
        let ended = Event::GameEnded(game, Err(Trouble::NeedsBios));
        menus.menus.handle(ended);
        menus.shows(&["Copy scph5501.bin to the bios folder", "> Play disc 1"]);
        menus.press("A B B").shows(&["Recent |"]);
    }

    #[test]
    fn an_old_look_at_the_storage_does_not_count() {
        let mut menus = TryOut::new(1000, &[("psx/Trip", 1, 100)]);
        menus
            .press("DOWN RIGHT A A DOWN DOWN A DOWN A")
            .shows(&["> Unpack"]);
        let old = Storage::default();
        menus.menus.handle(Event::Storage(Box::new(old)));
        menus.press("B B X").shows(&["0 KB of 1.0 GB used"]);
        let number = menus.menus.world.storage.number;
        let new = Storage {
            number,
            ..Storage::default()
        };
        menus.menus.handle(Event::Storage(Box::new(new)));
        menus.shows(&["of 0 KB used"]);
    }

    #[test]
    fn settings_that_could_not_be_read_are_not_written() {
        let mut menus = TryOut::new(1000, &[]);
        let writes = |menus: &TryOut| {
            let mut requests = menus.requests.iter();
            requests.any(|request| matches!(request, Request::SaveSettings(_)))
        };
        assert!(writes(menus.press("Y DOWN A")));
        menus.menus.handle(Event::Settings(None));
        assert!(!writes(menus.press("A")));
        let text = "setting\tcovers\t0\n";
        menus
            .menus
            .handle(Event::Settings(Some(Settings::parse(text))));
        menus.shows(&["> Download box art over Wi-Fi | Off"]);
    }

    #[test]
    fn nothing_can_be_done_while_the_games_are_away() {
        let mut menus = TryOut::new(1000, &[]);
        menus.menus.handle(Event::Drive(DriveState::AtComputer));
        menus
            .press("A Y")
            .shows(&["Your computer has the games", "[]"]);
        menus.menus.handle(Event::Drive(DriveState::Here));
        menus.shows(&["Consoles |"]);
    }
}
