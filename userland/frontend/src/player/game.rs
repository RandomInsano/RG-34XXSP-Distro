//! A game that is being played, and its pause menu. Knows neither the screen nor the clock: whoever runs it says what
//! time it is and what happens to the buttons.

use std::fs;
use std::path::Path;
use std::sync::mpsc::Sender;
use std::time::Duration;

use super::face::{Face, save_picture};
use super::keeper::{Job, Keeper, Kept};
use super::machine::Machine;
use super::memory::OnCard;
use super::pause::{Choice, Pause};
use super::session::{Failure, Left, Saved, Session};
use super::states::{self, Place};
use super::{Error, Message};
use crate::draw::canvas::Canvas;
use crate::draw::panel::PauseView;
use crate::key::{Action, Key};
use crate::power::{Off, PowerMenu, Pressed, Situation};
use crate::saves::{SaveReason, SaveState};
use crate::setup::Setup;
use crate::sys::emulator::{self, hold_buttons};

const NOT_SAVED: &str = "Could not save";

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
    /// The pause menu goes once its button is up: a game that reads the buttons itself must not see that press.
    is_resuming: bool,
    stage: Stage,
    held: Vec<Key>,
    sticks: [i16; 4],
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

impl Game {
    /// Starts the emulator with the game, where the user left it.
    pub(super) fn start(
        setup: &Setup,
        session: Session,
        messages: Sender<Message>,
    ) -> Result<Self, Error> {
        fs::create_dir_all(&session.saves)?;
        let place = Place::of(&session);
        let mut machine = Machine::start(setup, &session).map_err(|error| failed(&error))?;
        let on_card = match prepare(&mut machine, &place, session.state.as_deref()) {
            Ok(on_card) => on_card,
            Err(failure) => {
                // The program is about to end, and must not do so under a running game.
                machine.stop();
                return Err(failure.into());
            }
        };
        machine.resume();
        Ok(Self {
            setup: setup.clone(),
            newest: place.states().into_iter().next(),
            keeper: Keeper::start(place.clone(), messages),
            session,
            place,
            machine,
            being_kept: 0,
            on_card,
            pause: None,
            power: None,
            is_unpacking: false,
            is_resuming: false,
            stage: Stage::Running,
            held: Vec::new(),
            sticks: [0; 4],
            now: Duration::ZERO,
            face: Face::new(setup.pace),
        })
    }

    pub(super) const fn set_time(&mut self, now: Duration) {
        self.now = now;
    }

    /// Whether the game moves: it is not paused, and nobody is leaving it.
    pub(super) fn moves(&self) -> bool {
        self.pause.is_none() && self.power.is_none() && self.stage == Stage::Running
    }

    /// When a menu on its way in or out has to be painted again, if the game itself does not move.
    #[cfg(target_os = "linux")]
    pub(super) fn due(&self) -> Option<Duration> {
        self.face.due()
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
        hold_buttons(&self.held, self.sticks);
        self.machine.step();
        if self.on_card.is_due(self.now) {
            self.keep_memory();
        }
    }

    pub(super) fn take(&mut self, message: Message) {
        match message {
            Message::Button(key, Action::Pressed) => self.press(key),
            Message::Button(key, Action::Released) => self.release(key),
            #[cfg(target_os = "linux")]
            Message::Sticks(sticks) => self.sticks = sticks,
            // Whoever runs the game answers, as only it knows when everything before is done.
            #[cfg(target_os = "linux")]
            Message::AreYouThere => {}
            Message::Battery(level) => self.face.notices.set_battery(level, self.now),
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

    fn press(&mut self, key: Key) {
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
            self.pause = Some(Pause::new());
            self.machine.pause();
            self.face.notices.pause();
            self.keep_memory();
        } else {
            self.held.push(key);
        }
    }

    /// The power menu opens over the pause menu too, and leaves it as it was.
    fn press_power(&mut self, key: Key) {
        let Some(power) = &mut self.power else {
            let new = self.setup.drive.unpacked().join(".new");
            let mut jobs = fs::read_dir(new).into_iter().flatten();
            self.is_unpacking = jobs.next().is_some();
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
        self.power = None;
        if self.pause.is_none() {
            // The buttons were let go while it slept.
            self.held.clear();
            self.go_on();
        }
    }

    fn release(&mut self, key: Key) {
        self.held.retain(|held| *held != key);
        if self.is_resuming && self.stage == Stage::Running {
            self.go_on();
        }
    }

    fn newest_when(&self) -> Option<String> {
        let newest = self.newest.as_ref()?;
        Some(newest.name.when(self.setup.now()))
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
        } else {
            self.go_on();
        }
    }

    fn go_on(&mut self) {
        self.is_resuming = false;
        self.pause = None;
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
            Stage::Running | Stage::Quitting | Stage::FallingAsleep | Stage::Left => {
                self.paint_game();
            }
        }
        self.face.canvas()
    }

    fn paint_game(&mut self) {
        let title = &*self.session.title;
        let when = self.newest_when();
        let pause = self.pause.as_ref().map(|pause| {
            let (rows, focus) = pause.rows(when.as_deref());
            let game = title.to_owned();
            PauseView { game, rows, focus }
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
