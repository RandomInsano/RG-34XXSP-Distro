//! A game that is being played, and its pause menu. Knows neither the screen nor the clock: whoever runs it says what
//! time it is and what happens to the buttons.

use std::fs;
use std::path::Path;
use std::sync::mpsc::Sender;
use std::time::Duration;

use super::face::{Face, save_picture};
use super::keeper::{Job, Keeper, Kept};
use super::memory::OnCard;
use super::pause::{Choice, Pause};
use super::session::{Failure, Session};
use super::states::{self, Place};
use super::{Error, Message};
use crate::draw::canvas::Canvas;
use crate::key::{Action, Key};
use crate::saves::{SaveReason, SaveState};
use crate::setup::Setup;
use crate::sys::emulator::{self, Emulator, Folders, hold_buttons};

const NOT_SAVED: &str = "Could not save";

/// Where the game is on its way to the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// It is played or paused.
    Running,
    /// The user saved and quit. If saving fails, the game is still there.
    Quitting,
    /// The handheld is switching off.
    SwitchingOff,
    /// The same, and the user's place was saved, or could not be.
    SwitchedOff(Saved),
    /// The user has left it.
    Left,
}

/// What became of the last save state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Saved {
    Yes,
    No,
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
    /// The save that "Load state" loads.
    newest: Option<SaveState>,
    pause: Option<Pause>,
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
        | emulator::Error::OtherVersion(_) => Failure::NoEmulator,
    }
}

fn start_emulator(setup: &Setup, session: &Session) -> Result<Emulator, emulator::Error> {
    let library = setup.emulators().join(format!("{}.so", session.emulator));
    let folders = Folders::new(&setup.drive.bios(), &session.saves);
    Emulator::start(&library, &session.file, folders)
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

impl Game {
    /// Starts the emulator with the game, where the user left it.
    pub(super) fn start(
        setup: &Setup,
        session: Session,
        messages: Sender<Message>,
    ) -> Result<Self, Error> {
        fs::create_dir_all(&session.saves)?;
        let place = Place::of(&session);
        let mut emulator = start_emulator(setup, &session).map_err(|error| failed(&error))?;
        let on_card = OnCard::load(&place, &mut emulator).map_err(|error| {
            eprintln!("rg-front: the game's memory: {error}");
            Failure::SaveUnreadable
        })?;
        if let Some(state) = &session.state {
            restore(&mut emulator, state)?;
        }
        Ok(Self {
            setup: setup.clone(),
            newest: place.states().into_iter().next(),
            keeper: Keeper::start(place.clone(), messages),
            session,
            place,
            emulator,
            being_kept: 0,
            on_card,
            pause: None,
            stage: Stage::Running,
            held: Vec::new(),
            sticks: [0; 4],
            now: Duration::ZERO,
            face: Face::default(),
        })
    }

    pub(super) const fn set_time(&mut self, now: Duration) {
        self.now = now;
    }

    /// Whether the game moves: it is not paused, and nobody is leaving it.
    pub(super) fn moves(&self) -> bool {
        self.pause.is_none() && self.stage == Stage::Running
    }

    /// Whether there is nothing left but to end the program.
    pub(super) const fn is_over(&self) -> bool {
        matches!(self.stage, Stage::Left | Stage::SwitchedOff(_))
    }

    /// Whether something is still being written.
    pub(super) const fn is_keeping(&self) -> bool {
        self.being_kept > 0
    }

    /// Lets the game go on for one picture.
    pub(super) fn step(&mut self) {
        hold_buttons(&self.held, self.sticks);
        drop(self.emulator.step());
        if self.on_card.is_due(self.now) {
            self.keep_memory();
        }
    }

    /// What the last step made.
    #[cfg(target_os = "linux")]
    pub(super) fn output(&mut self) -> std::sync::MutexGuard<'_, emulator::Output> {
        self.emulator.output()
    }

    pub(super) fn take(&mut self, message: Message) {
        match message {
            Message::Button(key, Action::Pressed) => self.press(key),
            Message::Button(key, Action::Released) => self.held.retain(|held| *held != key),
            #[cfg(target_os = "linux")]
            Message::Sticks(sticks) => self.sticks = sticks,
            Message::Battery(level) => self.face.notices.set_battery(level, self.now),
            Message::Kept(kept) => self.note_kept(kept),
            Message::SwitchOff => {
                self.stage = Stage::SwitchingOff;
                self.save(SaveReason::Left);
            }
        }
    }

    fn press(&mut self, key: Key) {
        if self.stage != Stage::Running {
            return;
        }
        let when = self.newest_when();
        if let Some(pause) = &mut self.pause {
            if let Some(choice) = pause.press(key, when.as_deref()) {
                self.choose(choice);
            }
        } else if key == Key::Menu {
            self.pause = Some(Pause::new());
            self.face.notices.pause();
            self.keep_memory();
        } else {
            self.held.push(key);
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
        self.pause = None;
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
        state.is_ok_and(|state| self.emulator.restore(&state).is_ok())
    }

    fn save(&mut self, reason: SaveReason) {
        self.keep_memory();
        let Some(state) = self.emulator.state() else {
            self.note_state(Saved::No);
            return;
        };
        let picture = save_picture(&self.emulator.output(), self.session.shape);
        self.keep(Job::State {
            state,
            picture,
            about: (reason, self.setup.now()),
        });
    }

    fn keep_memory(&mut self) {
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
            Stage::SwitchingOff | Stage::SwitchedOff(_) => Stage::SwitchedOff(saved),
            Stage::Left => Stage::Left,
        };
    }

    /// Paints what there is to see now.
    pub(super) fn paint(&mut self) -> &Canvas {
        let title = &self.session.title;
        let when = self.newest_when();
        let output = self.emulator.output();
        let shape = self.session.shape;
        match (self.stage, &self.pause) {
            (Stage::SwitchingOff, _) => self.face.farewell(""),
            (Stage::SwitchedOff(Saved::Yes), _) => {
                self.face
                    .farewell(&format!("Your place in {title} is saved."));
            }
            (Stage::SwitchedOff(Saved::No), _) => {
                self.face
                    .farewell(&format!("Your place in {title} could not be saved."));
            }
            (_, Some(pause)) => {
                let rows = pause.rows(when.as_deref());
                self.face.paused((&output, shape), title, &rows);
            }
            (_, None) => self.face.playing(&output, shape, self.now),
        }
        self.face.canvas()
    }

    /// Waits until everything is on the card, then stops the emulator.
    pub(super) fn finish(self) {
        self.keeper.finish();
        self.emulator.stop();
    }
}
