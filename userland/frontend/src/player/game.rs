//! A game that is being played, and its pause menu. Knows neither the screen nor the clock: whoever runs it says what
//! time it is and what happens to the buttons.

use std::fs;
use std::path::Path;
use std::sync::mpsc::Sender;
use std::time::Duration;

use super::face::{Face, save_picture};
use super::keeper::{Job, Keeper, Kept};
use super::machine::{Held, Machine};
use super::memory::OnCard;
use super::pause::{Choice, Pause};
use super::session::{Failure, Left, Saved, Session};
use super::states::{self, Place};
use super::{Error, Message};
use crate::bluetooth::Status;
use crate::draw::canvas::Canvas;
use crate::draw::panel::PauseView;
#[cfg(target_os = "linux")]
use crate::draw::pixel::Pixel;
use crate::idle::{Due, Idle, RestFace};
use crate::key::{Action, Key};
#[cfg(target_os = "linux")]
use crate::levels::Level;
use crate::power::{Off, PowerMenu, Pressed, Situation};
use crate::saves::{SaveReason, SaveState};
use crate::seats::Player;
use crate::setup::Setup;
use crate::sys::emulator;

const NOT_SAVED: &str = "Could not save";
/// How long controllers and headphones take to come back after sleeping.
const WAKING: Duration = Duration::from_secs(5);

/// Where the game is on its way to the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// It is played or paused.
    Running,
    /// The user saved and quit. If saving fails, the game is still there.
    Quitting,
    /// The user puts the handheld to sleep.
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

/// A game in its emulator.
pub(super) struct Game {
    setup: Setup,
    session: Session,
    place: Place,
    machine: Machine,
    keeper: Keeper,
    /// How many things the keeper still has to do.
    being_kept: u32,
    on_card: OnCard,
    /// The save that "Load state" loads.
    newest: Option<SaveState>,
    pause: Option<Pause>,
    /// Over everything else.
    power: Option<PowerMenu>,
    is_unpacking: bool,
    /// The pause menu slides away, before a game goes on that paints its own pictures.
    is_resuming: bool,
    idle: Idle,
    rest: RestFace,
    stage: Stage,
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
        | emulator::Error::NotAnEmulator(_)
        | emulator::Error::OtherVersion(_)
        | emulator::Error::PartRefused(..) => Failure::NoEmulator,
    }
}

/// Goes on from a save state.
fn restore(machine: &mut Machine, path: &Path) -> Result<(), Failure> {
    let state = states::load(path).map_err(|error| {
        eprintln!("rg-front: the save state: {error}");
        Failure::SaveUnreadable
    })?;
    if machine.restore(&state).is_err() {
        // Some emulators only take a state once the game has started.
        machine.step();
        machine.restore(&state).map_err(|error| failed(&error))?;
    }
    Ok(())
}

/// Puts the game's memory in, and goes to where the user left it.
fn prepare(machine: &mut Machine, place: &Place, state: Option<&Path>) -> Result<OnCard, Failure> {
    let on_card = OnCard::load(place, machine).map_err(|error| {
        eprintln!("rg-front: the game's memory: {error}");
        Failure::SaveUnreadable
    })?;
    if let Some(state) = state {
        restore(machine, state)?;
    }
    Ok(on_card)
}

/// Starts the emulator with the game, where the user left it.
fn load(setup: &Setup, session: &Session, place: &Place) -> Result<(Machine, OnCard), Failure> {
    let mut machine = Machine::start(setup, session).map_err(|error| failed(&error))?;
    match prepare(&mut machine, place, session.state.as_deref()) {
        Ok(on_card) => {
            machine.resume();
            Ok((machine, on_card))
        }
        Err(failure) => {
            // The program is about to end, and must not do so under a running game.
            machine.stop();
            Err(failure)
        }
    }
}

impl Game {
    /// Starts the emulator with the game, where the user left it.
    pub(super) fn start(
        setup: &Setup,
        session: Session,
        messages: Sender<Message>,
    ) -> Result<Self, Error> {
        fs::create_dir_all(&session.saves)?;
        let place = Place::of(&session);
        let (machine, on_card) = load(setup, &session, &place)?;
        for player in &session.players {
            machine.hold(*player, &Held::default());
        }
        Ok(Self {
            setup: setup.clone(),
            newest: place.states().into_iter().next(),
            keeper: Keeper::start(place.clone(), messages),
            idle: Idle::new(session.patience),
            session,
            place,
            machine,
            being_kept: 0,
            on_card,
            pause: None,
            power: None,
            is_unpacking: false,
            is_resuming: false,
            rest: RestFace::default(),
            stage: Stage::Running,
            held: Default::default(),
            is_menu_down: false,
            links: None,
            lost: None,
            woken_at: None,
            now: Duration::ZERO,
            face: Face::new(setup.pace),
        })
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
        if self.is_resuming && self.face.menu_due().is_none() {
            self.go_on();
        }
        if self.moves() || self.stage != Stage::Running {
            self.idle.is_busy(self.now);
            return None;
        }
        self.idle.take_due(self.now)
    }

    /// The same as when the user chooses to sleep, unless something is being unpacked.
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
        self.rest.look(now, battery)
    }

    /// How long there is nothing to do, if the game itself does not move.
    #[cfg(target_os = "linux")]
    pub(super) fn wait(&self) -> Option<Duration> {
        let left = |due: Duration| due.saturating_sub(self.now);
        if self.moves() {
            return self.face.level_end(self.now).map(left);
        }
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
        } else {
            Left::ToMenus
        }
    }

    /// Whether it goes on and shows its pictures without [`Self::step`].
    #[cfg(target_os = "linux")]
    pub(super) const fn runs_itself(&self) -> bool {
        self.machine.runs_itself()
    }

    /// The volume or brightness to show over a game that paints its own pictures.
    #[cfg(target_os = "linux")]
    pub(super) fn level_above(&self) -> Option<Level> {
        let is_seen = self.runs_itself() && self.moves();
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
        self.machine.step();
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
                self.machine.pause();
                self.save(SaveReason::Left);
            }
        }
    }

    /// A controller or headphones that suddenly are not there any more pause the game.
    fn note_links(&mut self, status: Status) {
        self.face.notices.set_links(&status);
        let has_slept = |at| self.now.saturating_sub(at) < WAKING;
        let lost = self.links.as_ref().and_then(|links| links.lost_in(&status));
        let lost = lost.map(|device| device.name.clone());
        self.links = Some(status);
        if self.moves() && !self.woken_at.is_some_and(has_slept) && lost.is_some() {
            self.lost = lost;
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
        let when = self.newest_when();
        if let Some(pause) = &mut self.pause {
            if let Some(choice) = pause.press(key, when.as_deref()) {
                self.choose(choice);
            }
        } else if key == Key::Menu {
            self.pause();
        } else if let Some(held) = self.held.get_mut(player.place()) {
            held.keys.push(key);
            self.hold(player);
        }
    }

    /// Tells the game what a player holds.
    fn hold(&self, player: Player) {
        if let Some(held) = self.held.get(player.place()) {
            self.machine.hold(player, held);
        }
    }

    fn pause(&mut self) {
        self.pause = Some(Pause::new());
        self.machine.pause();
        self.face.notices.pause();
        self.keep_memory();
    }

    /// The power menu opens over the pause menu too, and leaves it as it was.
    fn press_power(&mut self, key: Key) {
        let Some(power) = &mut self.power else {
            self.is_unpacking = self.is_something_unpacked();
            self.power = Some(PowerMenu::default());
            self.machine.pause();
            self.face.notices.pause();
            return;
        };
        match power.press(key) {
            Pressed::Nothing => {}
            Pressed::Close => self.close_power(),
            Pressed::Chose(off) => {
                self.stage = match off {
                    Off::Sleep => Stage::FallingAsleep,
                    Off::Hibernate | Off::ShutDown => Stage::SwitchingOff(Some(off)),
                };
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
        if self.pause.is_none() {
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

    fn newest_when(&self) -> Option<String> {
        let newest = self.newest.as_ref()?;
        Some(newest.name.when(self.setup.now(), self.session.zone))
    }

    fn choose(&mut self, choice: Choice) {
        match choice {
            Choice::Resume => self.resume(),
            Choice::Save => self.save(SaveReason::Asked),
            Choice::Load => {
                if self.load_newest() {
                    self.resume();
                } else {
                    self.note(Choice::Load, "Could not load");
                }
            }
            Choice::SaveAndQuit => {
                self.stage = Stage::Quitting;
                self.save(SaveReason::Left);
            }
            Choice::Quit => {
                self.keep_memory();
                self.stage = Stage::Left;
            }
        }
    }

    fn resume(&mut self) {
        if self.machine.runs_itself() {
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
        self.machine.resume();
        self.face.notices.resume(self.now);
    }

    fn note(&mut self, choice: Choice, note: &'static str) {
        if let Some(pause) = &mut self.pause {
            pause.note = Some((choice, note));
        }
    }

    /// Reads the file here and now, as the game stands still anyway.
    fn load_newest(&mut self) -> bool {
        let Some(newest) = &self.newest else {
            return false;
        };
        let state = states::load(&newest.path);
        state.is_ok_and(|state| self.machine.restore(&state).is_ok())
    }

    fn save(&mut self, reason: SaveReason) {
        self.keep_memory();
        let Some(state) = self.machine.state() else {
            self.note_state(Saved::No);
            return;
        };
        let picture = save_picture(&emulator::output(), self.session.shape);
        self.keep(Job::State {
            state,
            picture,
            about: (reason, self.setup.now()),
        });
    }

    fn keep_memory(&mut self) {
        let changes = self
            .on_card
            .changes(&self.place, &mut self.machine, self.now);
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
        if let Kept::State(result) = kept {
            let saved = result.as_ref().map_or(Saved::No, |_| Saved::Yes);
            self.newest = result.ok().or(self.newest.take());
            self.note_state(saved);
        }
    }

    /// A save state was made, or could not be.
    fn note_state(&mut self, saved: Saved) {
        self.stage = match self.stage {
            Stage::Quitting if saved == Saved::Yes => Stage::Left,
            Stage::Quitting => {
                self.note(Choice::SaveAndQuit, NOT_SAVED);
                Stage::Running
            }
            Stage::Running => {
                let note = match saved {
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
        let title = &*self.session.title;
        let when = self.newest_when();
        let pause = self.pause.as_ref();
        let pause = pause.filter(|_| !self.is_resuming);
        let pause = pause.map(|pause| {
            let (rows, focus) = pause.rows(when.as_deref());
            let game = title.to_owned();
            let lost = self.lost.clone();
            PauseView {
                game,
                lost,
                rows,
                focus,
            }
        });
        let situation = Situation {
            game: Some(title),
            is_unpacking: self.is_unpacking,
        };
        let power = self.power.map(|power| power.view(situation));
        let output = emulator::output();
        let picture = (&*output, self.session.shape);
        self.face.show(picture, (pause, power), self.now);
    }

    /// Waits until everything is on the card, then stops the emulator.
    pub(super) fn finish(self) {
        self.keeper.finish();
        self.machine.stop();
    }
}
