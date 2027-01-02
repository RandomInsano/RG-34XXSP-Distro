//! What every screen can ask: the games, what is unpacked, the choices made. Changes to it that take the rest of
//! the program some work leave a [`Request`].

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use super::bluetooth::Bluetooth;
use super::last_best::LastBest;
use super::listing::{LastListing, Listing, Question};
use super::request::{Check, Contents, DriveState, JobId, Order, Request, Storage, Trouble};
use super::unpacking::Job;
use super::view::{CopyView, Tile};
use super::wifi::Wifi;
use crate::about::Facts;
use crate::bluetooth::Address;
use crate::consoles::{CONSOLES, Console, Emulator};
use crate::copies::Finding;
use crate::drive::Format;
use crate::library::{Game, GameId, Initial, Library, Source, Version};
use crate::limits::DISC_MAX_NUMBER;
use crate::pad::PadId;
use crate::power::Off;
use crate::saves::{SaveState, Saves};
use crate::seats::{Player, Seats};
use crate::settings::preferences::Preferences;
use crate::settings::{History, Settings, Topic};

/// Something to tell on whatever screen is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Notice {
    /// This disc of a game was unpacked.
    Ready(GameId, u8),
    /// A game could not be unpacked.
    Failed(GameId),
}

impl Notice {
    pub(crate) const fn game(&self) -> &GameId {
        match self {
            Self::Ready(game, _) | Self::Failed(game) => game,
        }
    }
}

/// How much of the drive has been looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Knowledge {
    /// There may be more games than we know of.
    #[default]
    Partial,
    /// We know them all.
    Complete,
}

/// Whether a game starts by itself once it is unpacked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Start {
    #[default]
    ByHand,
    WhenReady,
}

impl Start {
    pub(crate) const fn other(self) -> Self {
        match self {
            Self::ByHand => Self::WhenReady,
            Self::WhenReady => Self::ByHand,
        }
    }

    pub(crate) const fn text(self) -> &'static str {
        match self {
            Self::ByHand => "Off",
            Self::WhenReady => "On",
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct World {
    pub(crate) library: Arc<Library>,
    pub(crate) knowledge: Knowledge,
    pub(crate) storage: Storage,
    pub(crate) saves: Saves,
    pub(crate) settings: Settings,
    /// Read from `settings`, which also holds them.
    pub(crate) preferences: Preferences,
    pub(crate) are_settings_known: bool,
    /// The ids of the libretro emulators that are there. Empty: not known, so all of them.
    pub(crate) installed: HashSet<String>,
    pub(crate) jobs: Vec<Job>,
    pub(crate) last_job: JobId,
    pub(crate) start: Start,
    pub(crate) troubles: HashMap<GameId, Trouble>,
    pub(crate) notice: Option<Notice>,
    pub(crate) drive: DriveState,
    pub(crate) format: Format,
    pub(crate) battery: Option<u8>,
    /// How strong the Wi-Fi network in use is, from 1 to 4.
    pub(crate) signal: Option<u8>,
    /// How bright the screen is, from 1 to 10, if that can be set.
    pub(crate) light: Option<u8>,
    /// What there is to know about the handheld, once it was asked.
    pub(crate) facts: Facts,
    /// Seconds since 1970, by the handheld's clock.
    pub(crate) now: u64,
    pub(crate) requests: Vec<Request>,
    pub(crate) off: Option<Off>,
    pub(crate) wifi: Wifi,
    pub(crate) bluetooth: Bluetooth,
    /// Which controller belongs to whom.
    pub(crate) seats: Seats,
    /// The consoles with a list of known copies.
    pub(crate) lists: HashSet<String>,
    /// The one that is looked up now, and how much of it was read, in percent.
    pub(crate) checking: Option<(Check, u8)>,
    /// The last one that could not be looked up.
    pub(crate) unreadable: Option<Check>,
    /// For [`Self::listing`].
    pub(crate) last_listing: LastListing,
    /// For [`Self::best_of`].
    pub(crate) last_best: LastBest,
}

impl World {
    /// The games of a console in the user's languages, that start with the letter if there are any.
    pub(crate) fn listing(
        &self,
        console: &'static Console,
        letter: Option<Initial>,
    ) -> Rc<Listing> {
        self.last_listing.answer(Question {
            library: self.library.clone(),
            preferences: self.preferences.clone(),
            console,
            letter,
        })
    }

    pub(crate) fn library_seen(&mut self, contents: Contents) {
        self.library = contents.library;
        self.saves = contents.saves;
        let number = self.storage.number;
        self.storage = contents.storage;
        self.storage.number = number;
    }

    pub(crate) fn settings_read(&mut self, settings: Option<Settings>) {
        self.are_settings_known = settings.is_some();
        self.settings = settings.unwrap_or_default();
        self.preferences = Preferences::from_settings(&self.settings);
        let kept = self.settings.all(Topic::Player);
        let kept = kept
            .filter_map(|(id, player)| Some((Address::parse(id)?.into(), Player::named(player)?)));
        self.seats.remember(kept);
        self.requests.push(Request::SetSeats(self.seats.clone()));
    }

    /// Controllers got other players.
    pub(crate) fn seats_seen(&mut self, seats: Seats) {
        self.settings.clear(Topic::Player);
        for (pad, player) in seats.kept() {
            let PadId::Bluetooth(address) = pad else {
                continue;
            };
            let number = player.number().to_string();
            self.settings
                .set(Topic::Player, &address.to_string(), &number);
        }
        self.seats = seats;
    }

    pub(crate) fn change_seats(&mut self, change: impl FnOnce(&mut Seats)) {
        let mut seats = self.seats.clone();
        change(&mut seats);
        self.requests.push(Request::SetSeats(seats.clone()));
        self.seats_seen(seats);
    }

    pub(crate) fn game(&self, id: &GameId) -> Option<&Game> {
        self.library.game(id)
    }

    /// The version that is unpacked, or else on its way, chosen, or the best.
    pub(crate) fn version_of(&self, game: &Game) -> usize {
        if let Some(unpacked) = self.storage.unpacked.get(&game.id) {
            return unpacked.version;
        }
        let job = self.job(&game.id).map(|job| &*job.want.version);
        let chosen = self.settings.get(Topic::Version, game.id.as_str());
        job.or(chosen)
            .and_then(|name| game.version_named(name))
            .unwrap_or_else(|| self.best_of(game))
    }

    /// The version to use unless the user picks another.
    pub(crate) fn best_of(&self, game: &Game) -> usize {
        self.last_best
            .answer(&self.library, &self.preferences, game)
    }

    /// What there is to look up in the lists of known copies: the game as it is on the card.
    pub(crate) fn check(&self, game: &Game) -> Option<Check> {
        let is_there = self.has_disc(game, 1) && self.job(&game.id).is_none();
        if !is_there || !self.lists.contains(game.console.id) {
            return None;
        }
        Some(Check {
            game: game.id.clone(),
            console: game.console,
            version: self.used_version(game)?.name.clone(),
            source: self.source(game, 1)?.clone(),
        })
    }

    /// Whether a game is a known copy. That stays known when it is removed, but another version is looked up afresh.
    pub(crate) fn copy_of(&self, game: &Game) -> Option<CopyView> {
        if !self.lists.contains(game.console.id) {
            return None;
        }
        let known = self.settings.get(Topic::Copy, game.id.as_str());
        let known = known.and_then(|known| known.split_once(' '));
        let version = self.used_version(game)?;
        if let Some((copy, _)) = known.filter(|(_, name)| *name == version.name) {
            return Finding::named(copy).map(CopyView::Is);
        }
        let check = self.check(game)?;
        let percent = self.checking.as_ref().filter(|(now, _)| *now == check);
        let percent = percent.map_or(0, |(_, percent)| *percent);
        (self.unreadable.as_ref() != Some(&check)).then_some(CopyView::Checking(percent))
    }

    pub(crate) fn checked(&mut self, check: Check, copy: Option<Finding>) {
        self.checking = None;
        if let Some(copy) = copy {
            let value = format!("{} {}", copy.name(), check.version);
            self.settings.set(Topic::Copy, check.game.as_str(), &value);
        } else {
            self.unreadable = Some(check);
        }
    }

    /// Whether the version was chosen by the user, and not by us.
    pub(crate) fn is_version_chosen(&self, game: &Game) -> bool {
        let chosen = self.settings.get(Topic::Version, game.id.as_str());
        chosen.is_some_and(|name| game.version_named(name).is_some())
    }

    /// The disc to play, and how many there are.
    pub(crate) fn disc_of(&self, game: &Game) -> (u8, u8) {
        let count = self.used_version(game).map_or(1, count_discs);
        let disc = self.settings.get(Topic::Disc, game.id.as_str());
        let disc = disc.and_then(|disc| disc.parse().ok()).unwrap_or(1_u8);
        (disc.clamp(1, count), count)
    }

    pub(crate) fn used_version<'a>(&self, game: &'a Game) -> Option<&'a Version> {
        game.versions.get(self.version_of(game))
    }

    /// Where a disc of the version in use comes from.
    pub(crate) fn source<'a>(&self, game: &'a Game, disc: u8) -> Option<&'a Source> {
        source_of(self.used_version(game)?, disc)
    }

    /// Whether a disc can be played now: it is unpacked, or never needs to be.
    pub(crate) fn has_disc(&self, game: &Game, disc: u8) -> bool {
        let version = self.version_of(game);
        let unpacked = self.storage.unpacked.get(&game.id);
        unpacked.is_some_and(|unpacked| unpacked.has(version, disc))
            || self
                .source(game, disc)
                .is_some_and(|source| source.member.is_none())
    }

    /// Whether the game never needs unpacking in the version in use.
    pub(crate) fn plays_as_it_is(&self, game: &Game) -> bool {
        let version = self.used_version(game);
        version.is_some_and(|version| version.discs.iter().all(|disc| disc.member.is_none()))
    }

    /// The numbers of the unpacked discs, in order.
    pub(crate) fn unpacked_discs(&self, game: &GameId) -> Vec<u8> {
        let unpacked = self.storage.unpacked.get(game);
        unpacked.map_or_else(Vec::new, |unpacked| {
            unpacked.discs.keys().copied().collect()
        })
    }

    pub(crate) fn job(&self, game: &GameId) -> Option<&Job> {
        self.jobs.iter().find(|job| job.want.game == *game)
    }

    pub(crate) fn is_unpacking(&self, game: &GameId, disc: u8) -> bool {
        self.job(game).is_some_and(|job| job.want.disc == disc)
    }

    /// What can play the games of a console here.
    pub(crate) fn emulators(&self, console: &Console) -> Vec<&'static Emulator> {
        let emulators = console.emulators.iter();
        let installed = emulators
            .filter(|emulator| self.installed.is_empty() || self.installed.contains(emulator.id));
        let installed: Vec<_> = installed.collect();
        if installed.is_empty() {
            return console.emulators.iter().collect();
        }
        installed
    }

    /// What plays the games of a console that have none of their own.
    pub(crate) fn usual_emulator(&self, console: &Console) -> Option<&'static Emulator> {
        let chosen = self.settings.get(Topic::ConsoleEmulator, console.id);
        self.emulator_named(console, chosen)
            .or_else(|| self.emulators(console).first().copied())
    }

    pub(crate) fn emulator_of(&self, game: &Game) -> Option<&'static Emulator> {
        let own = self.settings.get(Topic::Emulator, game.id.as_str());
        self.emulator_named(game.console, own)
            .or_else(|| self.usual_emulator(game.console))
    }

    fn emulator_named(&self, console: &Console, id: Option<&str>) -> Option<&'static Emulator> {
        let mut emulators = self.emulators(console).into_iter();
        emulators.find(|emulator| Some(emulator.id) == id)
    }

    /// The save states that load in the version and emulator in use, newest first.
    pub(crate) fn saves_of<'a>(&'a self, game: &'a Game) -> impl Iterator<Item = &'a SaveState> {
        let emulator = self.emulator_of(game).map(|emulator| emulator.id);
        let version = self.used_version(game).map(|version| &version.name);
        let saves = self.saves.get(&game.id).into_iter().flatten();
        saves.filter(move |save| {
            Some(&save.version) == version && Some(&*save.name.emulator) == emulator
        })
    }

    /// Games that were played or unpacked lately, after those being unpacked for the first time.
    pub(crate) fn recent(&self) -> Vec<&Game> {
        let known = self.settings.list(History::Recent);
        let known: Vec<_> = known.filter_map(|id| self.game(&GameId::new(id))).collect();
        let jobs = self.jobs.iter();
        let new = jobs.filter_map(|job| self.game(&job.want.game));
        let mut recent: Vec<_> = new.filter(|game| !known.contains(game)).collect();
        recent.extend(known);
        recent
    }

    /// The unpacked games, the one played last first. Those never played are last.
    pub(crate) fn stored(&self) -> Vec<&Game> {
        let mut stored = self.recent();
        let unpacked = self.storage.unpacked.keys();
        let mut places: Vec<_> = unpacked.filter_map(|id| self.library.place(id)).collect();
        places.sort_unstable();
        let games = places.iter();
        stored.extend(games.filter_map(|place| self.library.games().get(*place)));
        let mut seen = HashSet::new();
        stored.retain(|game| {
            self.storage.unpacked.contains_key(&game.id)
                && self.job(&game.id).is_none()
                && seen.insert(game.id.as_str())
        });
        stored
    }

    /// The consoles that have games, with how many.
    pub(crate) fn consoles(&self) -> Vec<(&'static Console, usize)> {
        let count = |console: &'static Console| (console, self.library.of_console(console).len());
        let consoles = CONSOLES.iter().map(count);
        consoles.filter(|(_, count)| *count > 0).collect()
    }

    pub(crate) fn tile(&self, game: &Game) -> Tile {
        Tile {
            game: game.id.clone(),
            title: game.title.clone(),
            progress: self.job(&game.id).map(Job::percent),
        }
    }

    /// Changes what the user likes.
    pub(crate) fn prefer(&mut self, change: impl FnOnce(&mut Preferences)) {
        change(&mut self.preferences);
        self.preferences.store(&mut self.settings);
    }

    pub(crate) fn set_disc(&mut self, game: &GameId, disc: u8) {
        let disc = disc.to_string();
        self.settings.set(Topic::Disc, game.as_str(), &disc);
    }

    /// The time where the user is.
    pub(crate) fn local(&self) -> u64 {
        self.preferences.zone.local(self.now)
    }

    /// When a save was made.
    pub(crate) fn when(&self, save: &SaveState) -> String {
        save.name.when(self.now, self.preferences.zone)
    }

    /// Forgets what was said about a game.
    pub(crate) fn dismiss(&mut self, game: &GameId) {
        if self.notice.as_ref().map(Notice::game) == Some(game) {
            self.notice = None;
        }
    }

    /// Starts a game, from a save state or from the beginning.
    pub(crate) fn play(&mut self, id: &GameId, disc: u8, save: Option<&SaveState>) {
        if let Some(order) = self.order(id, disc, save) {
            self.start(order);
        }
    }

    /// Shows the speedrun of a game. It only stays in step in one emulator, so the user's choice does not count.
    pub(crate) fn watch(&mut self, id: &GameId, disc: u8) {
        if let Some(mut order) = self.order(id, disc, None) {
            order.movie.clone_from(&order.source.movie);
            let emulators = self.emulators(order.console);
            order.emulator = emulators.first().unwrap_or(&order.emulator);
            self.start(order);
        }
    }

    /// Goes back to a game that nobody asked for just now, so it waits in the pause menu.
    pub(crate) fn play_paused(&mut self, id: &GameId, disc: u8, save: &SaveState) {
        if let Some(mut order) = self.order(id, disc, Some(save)) {
            order.begins_paused = true;
            self.start(order);
        }
    }

    fn start(&mut self, order: Order) {
        let id = &order.game;
        self.troubles.remove(id);
        self.dismiss(id);
        self.set_disc(id, order.disc);
        self.settings.put_first(History::Recent, id.as_str());
        self.requests.push(Request::Play(Box::new(order)));
    }

    fn order(&self, id: &GameId, disc: u8, save: Option<&SaveState>) -> Option<Order> {
        let game = self.game(id)?;
        Some(Order {
            game: game.id.clone(),
            title: game.title.clone(),
            console: game.console,
            version: self.used_version(game)?.name.clone(),
            disc,
            discs: self.disc_of(game).1,
            source: self.source(game, disc)?.clone(),
            emulator: self.emulator_of(game)?,
            state: save.map(|save| save.path.clone()),
            movie: None,
            begins_paused: false,
        })
    }

    /// Everything to be done since the last time.
    pub(crate) fn take_requests(&mut self) -> Vec<Request> {
        if self.are_settings_known {
            let changes = self.settings.take_changes();
            self.requests.extend(changes.map(Request::SaveSettings));
        }
        let wishes = self.wifi.take_wishes().into_iter();
        let wishes = wishes.map(|(number, wish)| Request::Wifi(number, wish));
        self.requests.extend(wishes);
        let wishes = self.bluetooth.take_wishes().into_iter();
        self.requests.extend(wishes.map(Request::Bluetooth));
        self.requests.extend(self.off.take().map(Request::Off));
        let mut requests = std::mem::take(&mut self.requests);
        // What comes after a game waits until it is over, and settings must not.
        requests.sort_by_key(|request| matches!(request, Request::Play(_) | Request::Off(_)));
        requests
    }
}

pub(crate) fn count_discs(version: &Version) -> u8 {
    u8::try_from(version.discs.len())
        .unwrap_or(DISC_MAX_NUMBER)
        .max(1)
}

pub(crate) fn source_of(version: &Version, disc: u8) -> Option<&Source> {
    version.discs.get(usize::from(disc).checked_sub(1)?)
}
