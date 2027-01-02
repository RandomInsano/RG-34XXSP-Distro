//! Everything that touches the games drive for the menus, on a thread of its own, one thing after the other. Unpacking
//! and looking for games take long, so they have threads too. Games are unpacked one after the other: the card and the
//! archive library are no faster with two, and the first one is ready sooner.

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::Message;
use super::covers::{self, Search, Turn};
use super::drive_tool::DriveTool;
use super::storage_tool::StorageTool;
use super::unpack::unpack;
use super::wifi::Network;
use crate::about::read_facts;
use crate::consoles::CONSOLES;
use crate::drive::{Drive, Format};
use crate::files;
use crate::library::build::build;
use crate::library::index::FoundFile;
use crate::library::scan::{remembered, scan};
use crate::library::unpacked::look;
use crate::library::{GameId, Library};
use crate::menu::request::{
    Contents, Event, JobId, Request, SettingUp, Storage, Task, Trouble, Unpacking,
};
use crate::menu::room::Plays;
use crate::saves;
use crate::settings::Settings;
use crate::settings::preferences::{ClockSetter, Preferences};
use crate::setup::{Fetching, Setup};

/// A drive that takes longer to write a few settings no longer works.
const FINISH_LIMIT: Duration = Duration::from_secs(10);

/// Something to do for the menus.
#[derive(Debug)]
pub(super) enum Errand {
    /// The drive is here: read everything on it.
    Begin,
    /// These games were found.
    Show(Vec<FoundFile>),
    /// There may be other games, and this file is not what it was the last time.
    LookAgain(Option<String>),
    /// What the menus asked for. Playing is not done here.
    Do(Request),
    /// `rg-cache` keeps the games that are played.
    NotePlayed(GameId),
    /// A game may have made new ones.
    LookAtSaves,
    /// These games on the screen lack their box art.
    LackCovers(Vec<GameId>),
    /// This has been unpacked, or has failed.
    Unpacked(JobId),
    /// Say when everything before this is done.
    Report(Sender<()>),
}

/// Exists for as long as something is being done.
type Ticket = Arc<()>;

/// Takes errands, and returns at once.
#[derive(Debug)]
pub(super) struct Errands {
    errands: Sender<(Errand, Ticket)>,
    ticket: Ticket,
}

impl Errands {
    pub(super) fn start(setup: &Setup, messages: Sender<Message>, network: Network) -> Self {
        let (errands, received) = channel();
        let keeper = Keeper {
            setup: setup.clone(),
            preferences: None,
            covers: None,
            network,
            lacking: Vec::new(),
            drive: setup.drive.clone(),
            tool: StorageTool(setup.storage_tool.clone()),
            is_timed: setup.fixed_time.is_none(),
            library: Arc::default(),
            messages,
            errands: errands.clone(),
            running: None,
            waiting: VecDeque::new(),
            scanning: Arc::default(),
        };
        thread::spawn(move || keeper.run(&received));
        let ticket = Ticket::default();
        Self { errands, ticket }
    }

    pub(super) fn send(&self, errand: Errand) {
        // Its thread only ends with the program.
        let _ = self.errands.send((errand, self.ticket.clone()));
    }

    /// Waits until everything asked for so far is done, but not for games that are being unpacked.
    pub(super) fn finish(&self) {
        let (done, wait) = channel();
        self.send(Errand::Report(done));
        let _ = wait.recv_timeout(FINISH_LIMIT);
    }

    /// Whether everything is done. What it led to has been sent by then.
    pub(super) fn are_done(&self) -> bool {
        Arc::strong_count(&self.ticket) == 1
    }
}

/// Something that is being unpacked.
struct Running {
    job: JobId,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

struct Keeper {
    setup: Setup,
    /// What the user likes, if that is known.
    preferences: Option<Preferences>,
    /// Looks for box art, but not during a game.
    covers: Option<Search>,
    /// Box art comes from there.
    network: Network,
    /// What is on the screen without its box art.
    lacking: Vec<GameId>,
    drive: Drive,
    tool: StorageTool,
    /// Whether to tell how long things took.
    is_timed: bool,
    library: Arc<Library>,
    messages: Sender<Message>,
    /// For what other threads find out.
    errands: Sender<(Errand, Ticket)>,
    running: Option<Running>,
    /// What is unpacked after that, in this order.
    waiting: VecDeque<(Task, Ticket)>,
    /// Held by the thread that looks for games: only one at a time writes the index.
    scanning: Arc<Mutex<()>>,
}

const fn way_to_set(preferences: &Preferences) -> &'static str {
    match preferences.clock {
        ClockSetter::Wifi => "auto",
        ClockSetter::Hand => "hand",
    }
}

/// Runs a program of the distribution, and gives what it says. Nothing, if it does not work.
fn run(tool: &Path, arguments: &[&str]) -> String {
    let mut command = Command::new(tool);
    match command.args(arguments).stdin(Stdio::null()).output() {
        Ok(output) => String::from_utf8_lossy(&output.stdout).into_owned(),
        Err(error) => {
            eprintln!("rg-front: {}: {error}", tool.display());
            String::new()
        }
    }
}

fn say(result: io::Result<()>, what: &str) {
    if let Err(error) = result {
        eprintln!("rg-front: {what}: {error}");
    }
}

impl Keeper {
    fn run(mut self, errands: &Receiver<(Errand, Ticket)>) {
        while let Ok((errand, ticket)) = errands.recv() {
            match errand {
                Errand::Begin => self.begin(ticket),
                Errand::Show(found) => self.show(found, ticket),
                Errand::LookAgain(path) => self.look_for_games(path, ticket),
                Errand::Do(request) => self.carry_out(request, ticket),
                Errand::NotePlayed(game) => {
                    self.covers = None;
                    self.tool.note_played(&game);
                }
                Errand::LookAtSaves => {
                    self.tell(Event::Saves(saves::look(&self.drive)));
                    self.look_for_covers(ticket);
                }
                Errand::Unpacked(job) => {
                    // One that was stopped is no longer the one that runs.
                    self.running.take_if(|running| running.job == job);
                    self.unpack_next();
                }
                Errand::Report(done) => {
                    self.covers = None;
                    // An error means that nobody waits any more.
                    let _ = done.send(());
                }
                Errand::LackCovers(games) => {
                    self.lacking.clone_from(&games);
                    if let Some(search) = &self.covers {
                        search.show(games);
                    }
                }
            }
        }
    }

    /// Nobody listens any more when the program ends.
    fn tell(&self, event: Event) {
        let _ = self.messages.send(Message::Event(event));
    }

    /// First what is known from the last time, then everything new.
    fn begin(&mut self, ticket: Ticket) {
        self.tool.clean();
        let settings = Settings::load(&self.drive);
        if let Err(error) = &settings {
            eprintln!("rg-front: the settings cannot be read: {error}");
        }
        self.preferences = settings.as_ref().ok().map(Preferences::from_settings);
        if let Some(preferences) = &self.preferences {
            // The system may be another than the last time: the drive knows what the user wants.
            self.set_up_clock(way_to_set(preferences));
        }
        self.tell(Event::Settings(settings.ok()));
        let found = remembered(&self.drive).unwrap_or_default();
        self.show(found, ticket.clone());
        self.look_for_games(None, ticket);
    }

    /// Takes a while, and the handheld may be switched off meanwhile. That the drive is here then is seen elsewhere.
    fn set_up_drive(&self, format: Format, ticket: Ticket) {
        let (tool, messages) = (
            DriveTool(self.setup.games_tool.clone()),
            self.messages.clone(),
        );
        thread::spawn(move || {
            let tell = |event| {
                let _ = messages.send(Message::Event(event));
            };
            let result = tool.set_up(format, |percent| {
                tell(Event::SettingUp(SettingUp::Done(percent)))
            });
            let result = result.and_then(|status| {
                let failed = || io::Error::other(status.to_string());
                status.success().then_some(()).ok_or_else(failed)
            });
            if result.is_err() {
                say(result, "cannot set up the games drive");
                tell(Event::SettingUp(SettingUp::Failed));
            }
            drop(ticket);
        });
    }

    /// `doubted` is a file to read again although it is known.
    fn look_for_games(&self, doubted: Option<String>, ticket: Ticket) {
        let (drive, messages) = (self.drive.clone(), self.messages.clone());
        let (errands, scanning) = (self.errands.clone(), self.scanning.clone());
        thread::spawn(move || {
            #[cfg(target_os = "linux")]
            crate::sys::background::give_way();
            let _turn = scanning.lock().unwrap_or_else(PoisonError::into_inner);
            say(make_folders(&drive), "cannot make the folders for games");
            let show = |found| {
                let _ = errands.send((Errand::Show(found), ticket.clone()));
            };
            match scan(&drive, doubted.as_deref(), &mut { show }) {
                Ok(found) => found.into_iter().for_each(show),
                Err(error) => say(Err(error), "cannot look for games"),
            }
            let _ = messages.send(Message::Event(Event::LibraryIsComplete));
        });
    }

    /// Starts again from the beginning. What is there already takes no time.
    fn look_for_covers(&mut self, ticket: Ticket) {
        let preferences = self.preferences.clone();
        let preferences = preferences.filter(|likes| likes.downloads_covers);
        let wanted = preferences.filter(|_| self.setup.fetching != Fetching::Never);
        self.covers = wanted.map(|preferences| {
            let wanted = (self.library.clone(), preferences);
            let seen = (self.lacking.clone(), self.turn_for_covers());
            let ways = (self.messages.clone(), self.network.clone());
            covers::start(&self.setup, wanted, ways, seen, ticket)
        });
    }

    fn take_preferences(&mut self, settings: &str, ticket: Ticket) {
        let preferences = Preferences::from_settings(&Settings::parse(settings));
        let before = self.preferences.replace(preferences.clone());
        let is_same_clock = before
            .as_ref()
            .is_some_and(|before| before.clock == preferences.clock);
        if !is_same_clock {
            self.set_up_clock(way_to_set(&preferences));
        }
        if before.is_none_or(|before| before.downloads_covers != preferences.downloads_covers) {
            self.look_for_covers(ticket);
        }
    }

    /// Tells `rg-clock` what to do. See its first lines.
    fn set_up_clock(&self, what: &str) {
        run(&self.setup.clock_tool, &[what]);
    }

    fn show(&mut self, found: Vec<FoundFile>, ticket: Ticket) {
        self.library = Arc::new(build(found));
        self.tell(Event::Library(Box::new(Contents {
            library: self.library.clone(),
            storage: self.storage(0),
            saves: saves::look(&self.drive),
        })));
        self.look_for_covers(ticket);
    }

    fn delete_save(&self, path: &Path) {
        say(saves::delete(path), "cannot delete a save");
        self.tell(Event::Saves(saves::look(&self.drive)));
    }

    fn storage(&self, number: u32) -> Storage {
        let plays = files::load(&self.drive.unpacked().join(".plays"));
        let plays = plays.ok().flatten().unwrap_or_default();
        Storage {
            number,
            unpacked: look(&self.drive, &self.library),
            space: self.tool.space(),
            plays: Plays::from_text(&String::from_utf8_lossy(&plays)),
        }
    }

    fn carry_out(&mut self, request: Request, ticket: Ticket) {
        match request {
            Request::Unpack(task) => self.unpack(*task, ticket),
            Request::Stop(job) => self.stop(job),
            Request::Remove { game, disc: None } => self.tool.remove(&game),
            Request::Remove {
                game,
                disc: Some(disc),
            } => say(self.remove_disc(&game, disc), "cannot remove a disc"),
            Request::SetShare(share) => self.tool.set_share(share),
            Request::KeepClock => self.set_up_clock("keep"),
            Request::LookAtHandheld => self.look_at_handheld(),
            Request::SetUpDrive(format) => self.set_up_drive(format, ticket),
            Request::LookAtStorage(number) => {
                self.tell(Event::Storage(Box::new(self.storage(number))));
            }
            Request::SaveSettings(text) => {
                say(self.save_settings(&text), "cannot keep the settings");
                self.take_preferences(&text, ticket);
            }
            Request::DeleteSave(path) => self.delete_save(&path),
            // Done elsewhere.
            Request::Wifi(..)
            | Request::Bluetooth(_)
            | Request::SetSeats(_)
            | Request::SetClock(_)
            | Request::SetLight(_)
            | Request::Play(_)
            | Request::Off(_) => {}
        }
    }

    fn look_at_handheld(&self) {
        let said = run(&self.setup.about_tool, &[]);
        self.tell(Event::Facts(read_facts(&said)));
    }

    fn unpack(&mut self, task: Task, ticket: Ticket) {
        if let Err(trouble) = self.tool.make_room(task.bytes, &task.keep) {
            return self.tell(Event::JobEnded(task.job, Err(trouble)));
        }
        self.waiting.push_back((task, ticket));
        self.unpack_next();
    }

    /// Unpacks what has waited longest, unless something is being unpacked. The search for box art waits meanwhile, as it
    /// uses the card and the processor too.
    fn unpack_next(&mut self) {
        if self.running.is_none() {
            let next = self.waiting.pop_front();
            self.running = next.map(|(task, ticket)| self.start(task, ticket));
        }
        if let Some(search) = &self.covers {
            search.take_turns(self.turn_for_covers());
        }
    }

    const fn turn_for_covers(&self) -> Turn {
        match self.running {
            Some(_) => Turn::Waits,
            None => Turn::Goes,
        }
    }

    fn start(&self, task: Task, ticket: Ticket) -> Running {
        let stop = Arc::new(AtomicBool::new(false));
        let (drive, messages) = (self.drive.clone(), self.messages.clone());
        let (job, is_timed, stopped) = (task.job, self.is_timed, stop.clone());
        let errands = self.errands.clone();
        let thread = thread::spawn(move || {
            #[cfg(target_os = "linux")]
            crate::sys::background::give_way();
            let start = Instant::now();
            let mut report = |bytes| {
                let _ = messages.send(Message::Event(Event::Progressed(job, bytes)));
            };
            let result = unpack(&drive, &task, &stopped, &mut report);
            let took = if is_timed {
                u64::try_from(start.elapsed().as_millis()).unwrap_or_default()
            } else {
                0
            };
            if result == Err(Trouble::Damaged) {
                // Perhaps it was replaced by another archive with the same name.
                let _ = errands.send((Errand::LookAgain(Some(task.source.path)), ticket.clone()));
            }
            let result = result.map(|()| Unpacking(took));
            let _ = messages.send(Message::Event(Event::JobEnded(job, result)));
            let _ = errands.send((Errand::Unpacked(job), ticket));
        });
        Running { job, stop, thread }
    }

    /// Waits until it has stopped: what it had written takes room until then.
    fn stop(&mut self, job: JobId) {
        self.waiting.retain(|(task, _)| task.job != job);
        if let Some(running) = self.running.take_if(|running| running.job == job) {
            running.stop.store(true, Ordering::Relaxed);
            let _ = running.thread.join();
            self.unpack_next();
        }
    }

    /// Out of sight first, so that a power cut never leaves half a disc that looks whole.
    fn remove_disc(&self, game: &GameId, disc: u8) -> io::Result<()> {
        let old = self.drive.unpacked().join(".old");
        files::remove_folder(&old)?;
        fs::rename(self.drive.unpacked_game(game).join(disc.to_string()), &old)?;
        files::remove_folder(&old)
    }

    fn save_settings(&self, text: &str) -> io::Result<()> {
        let path = self.drive.settings();
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        files::write(&path, text.as_bytes())
    }
}

/// Where games and files from the consoles go, so that nobody has to guess the names.
fn make_folders(drive: &Drive) -> io::Result<()> {
    let _held = drive.hold()?;
    for console in &CONSOLES {
        let mut folders = console.folders.iter();
        let is_there = folders.any(|folder| drive.games().join(folder).is_dir());
        if let (false, Some(first)) = (is_there, console.folders.first()) {
            fs::create_dir_all(drive.games().join(first))?;
        }
    }
    fs::create_dir_all(drive.bios())
}
