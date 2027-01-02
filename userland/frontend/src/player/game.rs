//! A game that is being played, and its pause menu. Knows neither the screen nor the clock: whoever runs it says what
//! time it is and what happens to the buttons.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::mpsc::Sender;
use std::time::Duration;

use super::face::{Face, GameView, SaveSize, save_picture};
use super::keeper::{self, Job, Keeper, Kept, NewState};
use super::machine::{self, Card, Held};
use super::memory::OnCard;
use super::pause::{Answer, Choice, Kind, Page, Pause, Wish};
use super::saved::{Saved as SavedStates, Way};
use super::session::{Failure, Left, Saved, Session};
use super::states::{self, Place};
use super::watch::Watch;
use super::{Error, Message};
use crate::bluetooth::Status;
use crate::draw::canvas::Canvas;
use crate::draw::picture::Picture;
#[cfg(target_os = "linux")]
use crate::draw::pixel::Pixel;
use crate::draw::screens::paused::{PausePage, PauseView};
use crate::idle::{Due, Idle, RestFace};
use crate::key::{Action, Key};
#[cfg(target_os = "linux")]
use crate::levels::Level;
use crate::power::{Off, PowerMenu, Pressed, Situation};
use crate::saves::{self, SaveReason, SaveState};
use crate::seats::Player;
use crate::setup::Setup;
use crate::sys::emulator::{self, Emulator, Output};
#[cfg(target_os = "linux")]
use crate::sys::screen::Screen;

const NOT_SAVED: &str = "Could not save";
/// A game that has no picture for this long goes on without.
const LONGEST_BLIND: Duration = Duration::from_secs(5);
/// How long controllers and headphones take to come back after sleeping.
const WAKING: Duration = Duration::from_secs(5);

/// Where the game is on its way to the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// It is played or paused.
    Running,
    /// The user saved and quit. If saving fails, the game is still there.
    Quitting,
    /// Nobody has pressed a button for long, and the game's place is being saved.
    FallingAsleep,
    /// The same, and all is written.
    Asleep,
    /// The handheld is switching off, because of the user's choice or because it was told to.
    SwitchingOff(Option<Off>),
    /// The same, and the user's place was saved, or could not be.
    SwitchedOff(Option<Off>, Saved),
    /// The user has left it.
    Left,
}

/// A game that has not made a picture yet, or none since its save state was loaded.
struct Unseen {
    /// Since when it could have.
    since: Duration,
    /// What is shown until then: the picture that was saved with the state.
    still: Option<Picture>,
}

impl Unseen {
    /// A game that is played at once is seen soon enough.
    fn of(session: &Session) -> Self {
        let state = session.state.as_deref();
        let state = state.filter(|_| session.begins_paused);
        Self {
            since: Duration::ZERO,
            still: state.and_then(|state| keeper::picture(&state.with_extension("jpg"))),
        }
    }
}

/// A game in its emulator.
pub(super) struct Game {
    setup: Setup,
    session: Session,
    place: Place,
    emulator: Emulator,
    keeper: Keeper,
    /// How many things the keeper still has to do.
    being_kept: u32,
    on_card: OnCard,
    saved: SavedStates,
    pause: Option<Pause>,
    /// Over everything else.
    power: Option<PowerMenu>,
    is_unpacking: bool,
    /// The pause menu slides away, before a game goes on that paints its own pictures.
    is_resuming: bool,
    idle: Idle,
    rest: RestFace,
    stage: Stage,
    /// The speedrun that is shown. Then nobody plays, and nothing is loaded or saved.
    watch: Option<Watch>,
    unseen: Option<Unseen>,
    /// What each player holds.
    held: [Held; Player::ALL.len()],
    /// Menu is down, and nothing else was done with it yet.
    is_menu_down: bool,
    /// What was connected over Bluetooth last. None until that is known.
    links: Option<Status>,
    /// What was connected and suddenly is not. The game was paused because of that.
    lost: Option<String>,
    /// Sleeping ends every connection, and nobody has to be told.
    woken_at: Option<Duration>,
    /// Since the start of the program.
    now: Duration,
    face: Face,
}

fn failed(error: &emulator::Error) -> Failure {
    eprintln!("rg-front: {error}");
    match error {
        emulator::Error::GameFile(_) | emulator::Error::GameRefused => Failure::NotAccepted,
        emulator::Error::StateRefused => Failure::SaveUnreadable,
        emulator::Error::AlreadyLoaded
        | emulator::Error::NoThread(_)
        | emulator::Error::NotAnEmulator(_)
        | emulator::Error::OtherVersion(_)
        | emulator::Error::NoChip(_) => Failure::NoEmulator,
    }
}

/// Goes on from a save state.
fn restore(emulator: &mut Emulator, path: &Path) -> Result<(), Failure> {
    let state = states::load(path).map_err(|error| {
        eprintln!("rg-front: the save state: {error}");
        Failure::SaveUnreadable
    })?;
    if emulator.restore(&state).is_err() {
        // Some emulators only take a state once the game has started.
        drop(emulator.step());
        emulator.restore(&state).map_err(|error| failed(&error))?;
    }
    Ok(())
}

/// Puts the game's memory in, and goes to where the user left it.
fn prepare(
    emulator: &mut Emulator,
    place: &Place,
    state: Option<&Path>,
) -> Result<OnCard, Failure> {
    let on_card = OnCard::load(place, emulator).map_err(|error| {
        eprintln!("rg-front: the game's memory: {error}");
        Failure::SaveUnreadable
    })?;
    if let Some(state) = state {
        restore(emulator, state)?;
    }
    Ok(on_card)
}

/// Starts the emulator with the game, where the user left it.
fn load(
    setup: &Setup,
    session: &Session,
    (place, card): (&Place, Card),
) -> Result<(Emulator, OnCard), Failure> {
    let mut emulator = machine::start(setup, session, card).map_err(|error| failed(&error))?;
    for player in &session.players {
        machine::hold(*player, &Held::default());
    }
    if session.movie.is_some() {
        return Ok((emulator, OnCard::default()));
    }
    match prepare(&mut emulator, place, session.state.as_deref()) {
        Ok(on_card) => Ok((emulator, on_card)),
        Err(failure) => {
            // The program is about to end, and must not do so under a running game.
            emulator.stop();
            Err(failure)
        }
    }
}

/// The save states there are, with a folder for more. A speedrun needs neither.
fn states_of(session: &Session, place: &Place) -> io::Result<Vec<SaveState>> {
    if session.movie.is_some() {
        return Ok(Vec::new());
    }
    fs::create_dir_all(&session.saves)?;
    Ok(place.states())
}

/// What there is to see of the game.
fn view<'a>(unseen: Option<&'a Unseen>, output: &'a Output, session: &Session) -> GameView<'a> {
    let still = unseen.and_then(|unseen| unseen.still.as_ref());
    GameView::of(still, output, session.shape)
}

impl Game {
    /// Starts the emulator with the game, where the user left it.
    pub(super) fn start(
        setup: &Setup,
        session: Session,
        (messages, card): (Sender<Message>, Card),
    ) -> Result<Self, Error> {
        let watch = Watch::of(&session)?;
        let place = Place::of(&session);
        let states = states_of(&session, &place)?;
        let (emulator, on_card) = load(setup, &session, (&place, card))?;
        let begins_paused = session.begins_paused;
        let keeper = Keeper::start(place.clone(), messages);
        let emulator = (emulator, on_card, keeper);
        let mut game = Self::new(setup, (session, place), emulator, (watch, states));
        if begins_paused {
            game.pause();
        }
        Ok(game)
    }

    fn new(
        setup: &Setup,
        (session, place): (Session, Place),
        (emulator, on_card, keeper): (Emulator, OnCard, Keeper),
        (watch, states): (Option<Watch>, Vec<SaveState>),
    ) -> Self {
        Self {
            setup: setup.clone(),
            saved: SavedStates::new(states, setup.drive.unpacked()),
            keeper,
            idle: Idle::new(session.patience),
            unseen: Some(Unseen::of(&session)),
            session,
            place,
            emulator,
            being_kept: 0,
            on_card,
            pause: None,
            power: None,
            is_unpacking: false,
            is_resuming: false,
            rest: RestFace::default(),
            stage: Stage::Running,
            watch,
            held: Default::default(),
            is_menu_down: false,
            links: None,
            lost: None,
            woken_at: None,
            now: Duration::ZERO,
            face: Face::new(setup.pace),
        }
    }

    pub(super) const fn set_time(&mut self, now: Duration) {
        self.now = now;
    }

    /// Whether the game moves: it is not paused, and nobody is leaving it.
    pub(super) fn moves(&self) -> bool {
        let is_open = self.pause.is_some() || self.power.is_some();
        !is_open && !self.is_resuming && self.stage == Stage::Running
    }

    /// Goes on when the pause menu is gone, and says what is due because nobody has pressed a button. A game that is
    /// played is not left alone, however long that is.
    pub(super) fn look_after_itself(&mut self) -> Option<Due> {
        self.look_for_picture();
        if self.is_resuming && self.face.menu_due().is_none() {
            self.go_on();
        }
        if self.moves() || self.stage != Stage::Running {
            self.idle.is_busy(self.now);
            return None;
        }
        self.idle.take_due(self.now)
    }

    fn look_for_picture(&mut self) {
        let is_late = |since| self.now.saturating_sub(since) > LONGEST_BLIND;
        let has_waited = self.unseen.as_ref().is_some_and(|it| is_late(it.since));
        if self.moves() && (has_waited || emulator::output().is_new) {
            self.unseen = None;
        }
    }

    /// Whether there is something to show while the game moves. Otherwise what the screen shows should stay.
    #[cfg(target_os = "linux")]
    pub(super) fn can_be_seen(&self) -> bool {
        let is_still = |unseen: &Unseen| unseen.still.is_some() && !self.paints_itself();
        self.unseen.as_ref().is_none_or(is_still)
    }

    /// Saves the game's place and goes to sleep, unless something is being unpacked.
    pub(super) fn fall_asleep(&mut self) {
        if !self.is_something_unpacked() {
            self.stage = Stage::FallingAsleep;
            self.save(SaveReason::Left);
        }
    }

    fn is_something_unpacked(&self) -> bool {
        let new = self.setup.drive.unpacked().join(".new");
        let mut jobs = fs::read_dir(new).into_iter().flatten();
        jobs.next().is_some()
    }

    /// Whether the resting screen is there, as it should be.
    #[cfg(target_os = "linux")]
    pub(super) fn is_dark(&mut self) -> bool {
        let is_resting = self.idle.is_resting() && self.stage == Stage::Running;
        is_resting && !self.look_at_clock() && self.face.menu_due().is_none()
    }

    /// Whether the resting screen has something else to show.
    fn look_at_clock(&mut self) -> bool {
        let battery = self.face.notices.gauges().battery;
        let now = self.session.zone.local(self.setup.now());
        self.rest.look(now, battery, None)
    }

    /// How long there is nothing to do, while the game stands still.
    #[cfg(target_os = "linux")]
    pub(super) fn wait(&self) -> Option<Duration> {
        let left = |due: Duration| due.saturating_sub(self.now);
        let moves = self.face.due(self.now).map(left);
        let goes_on = self.is_resuming.then_some(Duration::ZERO);
        let clock = self.idle.is_resting().then(|| self.setup.until_minute());
        let waits = [moves.or(goes_on), clock, self.idle.wait(self.now)];
        waits.into_iter().flatten().min()
    }

    /// Whether the handheld should go to sleep now. [`Self::wake`] comes after that.
    pub(super) fn is_asleep(&self) -> bool {
        self.stage == Stage::Asleep
    }

    /// How the game was left, once it is over.
    pub(super) const fn left(&self) -> Left {
        if let Stage::SwitchedOff(Some(off), saved) = self.stage {
            Left::ToSwitchOff(off, saved)
        } else if self.saved.chosen.is_some() {
            Left::ToSave
        } else {
            Left::ToMenus
        }
    }

    /// Whether [`Self::show`] puts the game on the screen while it is played, in place of [`Self::paint`].
    #[cfg(target_os = "linux")]
    pub(super) const fn paints_itself(&self) -> bool {
        self.emulator.paints_itself()
    }

    /// Shows the picture of the last step.
    #[cfg(target_os = "linux")]
    pub(super) fn show(&mut self, screen: &mut Screen) -> std::io::Result<()> {
        self.emulator.show(screen)
    }

    /// The volume or brightness to show over a game that paints its own pictures.
    #[cfg(target_os = "linux")]
    pub(super) fn level_above(&self) -> Option<Level> {
        let is_seen = self.paints_itself() && self.moves();
        self.face.level(self.now).filter(|_| is_seen)
    }

    /// That as a picture for a layer of its own.
    #[cfg(target_os = "linux")]
    pub(super) fn level_picture(&mut self, level: Level) -> Vec<Pixel> {
        self.face.level_picture(level)
    }

    /// Whether there is nothing left but to end the program.
    pub(super) const fn is_over(&self) -> bool {
        matches!(self.stage, Stage::Left | Stage::SwitchedOff(..))
    }

    const fn is_switching_off(&self) -> bool {
        matches!(self.stage, Stage::SwitchingOff(_) | Stage::SwitchedOff(..))
    }

    /// Whether something is still being written.
    pub(super) const fn is_keeping(&self) -> bool {
        self.being_kept > 0
    }

    /// Lets the game go on for one picture.
    pub(super) fn step(&mut self) {
        self.hold_for_watching();
        drop(self.emulator.step());
        self.look_at_memory();
    }

    /// Lets the game go on for one picture while the last one is painted. Nothing else may come before the end of that.
    #[cfg(target_os = "linux")]
    pub(super) fn begin_step(&mut self) {
        self.hold_for_watching();
        self.emulator.begin_step();
    }

    /// Waits until that is done.
    #[cfg(target_os = "linux")]
    pub(super) fn finish_step(&mut self) {
        self.emulator.finish_step();
        self.look_at_memory();
    }

    fn hold_for_watching(&mut self) {
        if let Some(watch) = &mut self.watch {
            machine::hold(Player::One, watch.next());
        }
    }

    fn look_at_memory(&mut self) {
        if self.on_card.is_due(self.now) {
            self.keep_memory();
        }
    }

    pub(super) fn take(&mut self, message: Message) {
        match message {
            Message::Button(player, key, Action::Pressed) => self.press(player, key),
            Message::Button(player, key, Action::Released) => self.release(player, key),
            #[cfg(target_os = "linux")]
            Message::Sticks(player, sticks) => {
                if let Some(held) = self.held.get_mut(player.place()) {
                    held.sticks = sticks;
                }
                self.hold(player);
            }
            Message::Bluetooth(status) => self.note_links(status),
            #[cfg(target_os = "linux")]
            Message::Unplugged => self.lose("Controller".to_owned()),
            // Whoever runs the game answers, as only it knows when everything before is done.
            #[cfg(target_os = "linux")]
            Message::AreYouThere => {}
            Message::Battery(level) => self.face.notices.set_battery(level, self.now),
            Message::Signal(bars) => self.face.notices.set_signal(bars),
            Message::Level(level) if !self.idle.is_resting() => {
                self.face.show_level(level, self.now);
            }
            Message::Level(_) => {}
            Message::Kept(kept) => self.note_kept(kept),
            // It may be told more than once.
            Message::SwitchOff if self.is_switching_off() => {}
            Message::SwitchOff => {
                self.stage = Stage::SwitchingOff(None);
                self.save(SaveReason::Left);
            }
        }
    }

    fn note_links(&mut self, status: Status) {
        self.face.notices.set_links(&status);
        let lost = self.links.as_ref().and_then(|links| links.lost_in(&status));
        let lost = lost.map(|device| device.name.clone());
        self.links = Some(status);
        if let Some(name) = lost {
            self.lose(name);
        }
    }

    /// A controller or headphones that suddenly are not there any more pause the game.
    fn lose(&mut self, name: String) {
        let has_slept = |at| self.now.saturating_sub(at) < WAKING;
        if self.moves() && !self.woken_at.is_some_and(has_slept) {
            self.lost = Some(name);
            self.pause();
        }
    }

    fn press(&mut self, player: Player, key: Key) {
        if self.idle.ignores(key) {
            return;
        }
        self.face.touch(self.now);
        if self.idle.touch(self.now) {
            self.rest.forget();
            return;
        }
        // Menu waits until it is let go, as it changes the brightness together with these.
        if key.turn().is_some() {
            self.is_menu_down = false;
        } else if key == Key::Menu {
            self.is_menu_down = true;
        } else {
            self.act(player, key);
        }
    }

    fn act(&mut self, player: Player, key: Key) {
        if self.stage != Stage::Running || self.is_resuming {
            return;
        }
        if key == Key::Power || self.power.is_some() {
            return self.press_power(key);
        }
        if let Some(pause) = &mut self.pause {
            if let Some(wish) = pause.press(key, self.saved.count()) {
                self.fulfil(wish);
            }
            self.look_at_picture();
        } else if key == Key::Menu {
            self.pause();
        } else if let Some(held) = self.held.get_mut(player.place()) {
            held.keys.push(key);
            self.hold(player);
        }
    }

    /// Tells the game what a player holds.
    fn hold(&self, player: Player) {
        let held = self.held.get(player.place());
        if let Some(held) = held.filter(|_| self.watch.is_none()) {
            machine::hold(player, held);
        }
    }

    fn pause(&mut self) {
        let kind = match self.watch {
            Some(_) => Kind::Watching,
            None => Kind::Playing,
        };
        self.pause = Some(Pause::new(kind));
        self.face.notices.pause();
        self.keep_memory();
    }

    /// The power menu opens over the pause menu too, and leaves it as it was.
    fn press_power(&mut self, key: Key) {
        let Some(power) = &mut self.power else {
            self.is_unpacking = self.is_something_unpacked();
            self.power = Some(PowerMenu::default());
            self.face.notices.pause();
            return;
        };
        match power.press(key) {
            Pressed::Nothing => {}
            Pressed::Close => self.close_power(),
            Pressed::Chose(off) => {
                self.stage = Stage::SwitchingOff(Some(off));
                self.save(SaveReason::Left);
            }
        }
    }

    fn close_power(&mut self) {
        self.power = None;
        if self.pause.is_none() {
            self.resume();
        }
    }

    /// The handheld is awake again, and everything is as it was.
    pub(super) fn wake(&mut self) {
        self.stage = Stage::Running;
        self.woken_at = Some(self.now);
        self.power = None;
        self.idle.is_busy(self.now);
        self.rest.forget();
        // The place was saved, so the list has changed.
        if let Some(pause) = &mut self.pause {
            pause.close_saves(Choice::Resume);
        } else {
            // The buttons were let go while it slept.
            self.held.iter_mut().for_each(|held| held.keys.clear());
            Player::ALL.into_iter().for_each(|player| self.hold(player));
            self.is_menu_down = false;
            self.go_on();
        }
    }

    fn release(&mut self, player: Player, key: Key) {
        if let Some(held) = self.held.get_mut(player.place()) {
            held.keys.retain(|held| *held != key);
        }
        self.hold(player);
        if key == Key::Menu && std::mem::take(&mut self.is_menu_down) {
            self.act(player, key);
        }
    }

    fn fulfil(&mut self, wish: Wish) {
        match wish {
            Wish::Resume => self.resume(),
            Wish::Save => self.save(SaveReason::Asked),
            Wish::Load(place) => self.load(place),
            Wish::Delete(place) => {
                if let Some(save) = self.saved.remove(place) {
                    self.keep(Job::Delete(save.path));
                }
            }
            Wish::SaveAndQuit => {
                self.stage = Stage::Quitting;
                self.save(SaveReason::Left);
            }
            Wish::Quit => {
                self.keep_memory();
                self.stage = Stage::Left;
            }
        }
    }

    fn resume(&mut self) {
        if self.emulator.paints_itself() {
            self.is_resuming = true;
            self.face.notices.resume(self.now);
        } else {
            self.go_on();
        }
    }

    fn go_on(&mut self) {
        self.is_resuming = false;
        self.pause = None;
        self.lost = None;
        if let Some(unseen) = &mut self.unseen {
            unseen.since = self.now;
        }
        self.saved.forget_pictures();
        self.face.notices.resume(self.now);
    }

    fn note(&mut self, choice: Choice, note: &'static str) {
        if let Some(pause) = &mut self.pause {
            pause.note = Some((choice, note));
        }
    }

    /// Goes on from a save. One on another disc needs the game to start again, which the menus do.
    fn load(&mut self, place: usize) {
        let Some(save) = self.saved.get(place).cloned() else {
            return;
        };
        let way = self.saved.way(&self.session, &save);
        let is_done = if way == Way::Here {
            // The game stands still, so the file can be read here and now.
            let state = states::load(&save.path);
            state.is_ok_and(|state| self.emulator.restore(&state).is_ok())
        } else {
            saves::choose(&self.place.folder, &save).is_ok()
        };
        if !is_done {
            if let Some(pause) = &mut self.pause {
                pause.is_unloadable = true;
            }
            return;
        }
        match way {
            Way::Here => self.resume(),
            Way::OtherDisc => {
                self.saved.chosen = Some(save);
                self.keep_memory();
                self.stage = Stage::Left;
            }
            Way::Unpack => {
                self.saved.chosen = Some(save);
                self.stage = Stage::Quitting;
                self.save(SaveReason::Left);
            }
        }
    }

    /// Asks for the picture of the save the buttons act on.
    fn look_at_picture(&mut self) {
        let page = self.pause.as_ref().map(|pause| pause.page);
        if let Some(Page::Saves(place) | Page::Delete(place, _)) = page
            && let Some(job) = self.saved.picture_wanted(place)
        {
            self.keep(job);
        }
    }

    fn save(&mut self, reason: SaveReason) {
        if self.watch.is_some() {
            return self.note_state(Saved::Nothing);
        }
        self.keep_memory();
        let Some(state) = self.emulator.state() else {
            self.note_state(Saved::No);
            return;
        };
        self.emulator.copy_picture();
        let size = if self.stage == Stage::SwitchingOff(Some(Off::Hibernate)) {
            SaveSize::Screen
        } else {
            SaveSize::List
        };
        let picture = save_picture(
            view(self.unseen.as_ref(), &emulator::output(), &self.session),
            size,
        );
        self.keep(Job::State(NewState {
            state,
            picture,
            about: (reason, self.setup.now()),
            spared: self.saved.chosen.as_ref().map(|save| save.path.clone()),
        }));
    }

    fn keep_memory(&mut self) {
        if self.watch.is_some() {
            return;
        }
        let changes = self
            .on_card
            .changes(&self.place, &mut self.emulator, self.now);
        for job in changes {
            self.keep(job);
        }
    }

    fn keep(&mut self, job: Job) {
        self.being_kept = self.being_kept.saturating_add(1);
        self.keeper.send(job);
    }

    fn note_kept(&mut self, kept: Kept) {
        self.being_kept = self.being_kept.saturating_sub(1);
        match kept {
            Kept::Memory(_) => {}
            Kept::State(result) => {
                let saved = result.as_ref().map_or(Saved::No, |_| Saved::Yes);
                if let Ok(list) = result {
                    self.saved.update(list);
                }
                self.note_state(saved);
            }
            Kept::Deleted(list) => self.saved.update(list),
            Kept::Picture(path, picture) => self.saved.put_picture(path, picture),
        }
    }

    /// A save state was made, or could not be.
    fn note_state(&mut self, saved: Saved) {
        self.stage = match self.stage {
            Stage::Quitting if saved != Saved::No => Stage::Left,
            Stage::Quitting => {
                self.stay();
                Stage::Running
            }
            Stage::Running => {
                let note = match saved {
                    Saved::Nothing => "",
                    Saved::Yes => "Saved",
                    Saved::No => NOT_SAVED,
                };
                self.note(Choice::Save, note);
                Stage::Running
            }
            Stage::SwitchingOff(off) | Stage::SwitchedOff(off, _) => Stage::SwitchedOff(off, saved),
            // A game that could not be saved is still in memory.
            Stage::FallingAsleep | Stage::Asleep => Stage::Asleep,
            Stage::Left => Stage::Left,
        };
    }

    /// The user's place could not be saved, so the game is not left.
    fn stay(&mut self) {
        let choice = match self.saved.chosen.take() {
            Some(_) => Choice::Load,
            None => Choice::SaveAndQuit,
        };
        if let Some(pause) = &mut self.pause {
            pause.close_saves(choice);
        }
        self.note(choice, NOT_SAVED);
    }

    /// Paints what there is to see now.
    pub(super) fn paint(&mut self) -> &Canvas {
        let title = &*self.session.title;
        let ending = |off: Option<Off>| off.map_or("Switching off", Off::title);
        match self.stage {
            Stage::Asleep => self.face.farewell("", ""),
            Stage::SwitchingOff(off) => self.face.farewell(ending(off), ""),
            Stage::SwitchedOff(off, saved) => {
                self.face.farewell(ending(off), &saved.text(title));
            }
            Stage::Running | Stage::FallingAsleep if self.idle.is_resting() => {
                self.look_at_clock();
                self.face.rest(self.rest.view(), self.now);
            }
            Stage::Running | Stage::Quitting | Stage::FallingAsleep | Stage::Left => {
                self.paint_game();
            }
        }
        self.face.canvas()
    }

    fn paint_game(&mut self) {
        self.emulator.copy_picture();
        let pause = self.pause.as_ref();
        let pause = pause.filter(|_| !self.is_resuming);
        let pause = pause.map(|pause| self.pause_view(pause));
        let situation = Situation {
            game: Some(&self.session.title),
            is_unpacking: self.is_unpacking,
        };
        let power = self.power.map(|power| power.view(situation));
        let output = emulator::output();
        let picture = view(self.unseen.as_ref(), &output, &self.session);
        let menus = (pause, self.saved.pictures(), power);
        self.face.show(picture, menus, self.now);
    }

    fn pause_view(&self, pause: &Pause) -> PauseView {
        let now = self.setup.now();
        let saves = |place| {
            let place = (place, pause.is_unloadable);
            self.saved.view(&self.session, place, now)
        };
        let page = match pause.page {
            Page::Menu => {
                let (rows, focus) = pause.rows(self.saved.count());
                PausePage::Menu { rows, focus }
            }
            Page::Saves(place) => PausePage::Saves {
                saves: saves(place),
                effect: self.effect(place),
            },
            Page::Delete(place, answer) => PausePage::Delete {
                saves: saves(place),
                warning: self.warning(place, now),
                focus: usize::from(answer == Answer::Delete),
            },
        };
        PauseView {
            game: self.session.title.clone(),
            lost: self.lost.clone(),
            page,
        }
    }

    /// What A does with a save.
    fn effect(&self, place: usize) -> &'static str {
        let save = self.saved.get(place);
        match save.map(|save| self.saved.way(&self.session, save)) {
            Some(Way::Unpack) => "Quit and continue",
            Some(Way::Here | Way::OtherDisc) | None => "Load",
        }
    }

    fn warning(&self, place: usize, now: u64) -> String {
        let save = self.saved.get(place);
        save.map_or_else(String::new, |save| {
            let when = save.name.when(now, self.session.zone);
            save.name.warning(&when, self.session.discs)
        })
    }

    /// Waits until everything is on the card, then stops the emulator.
    pub(super) fn finish(self) {
        self.keeper.finish();
        self.emulator.stop();
    }
}
