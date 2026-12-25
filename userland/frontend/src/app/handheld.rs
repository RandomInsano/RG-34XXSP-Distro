//! Runs the menus on the handheld: its screen, its buttons, and an eye on the battery and the games drive.

use std::convert::Infallible;
use std::io;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use super::{App, Display, Message, pictures};
use crate::draw::canvas::Canvas;
use crate::draw::shelf::Art;
use crate::drive::Drive;
use crate::key::{Action, Key};
use crate::menu::request::{DriveState, Event};
use crate::setup::Setup;
use crate::sys::battery;
use crate::sys::buttons::{Buttons, Change};
use crate::sys::screen::Screen;

/// How often the battery and the drive are looked at, and the time on the screen.
const GLANCE: Duration = Duration::from_secs(2);
/// How long a direction is held before it repeats, and how often it does then.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT: Duration = Duration::from_millis(75);
/// The program before may take a moment to let go of the screen.
const SCREEN_TRIES: u32 = 50;
const SCREEN_WAIT: Duration = Duration::from_millis(100);

/// The screen, unless a game has it.
struct OwnScreen {
    screen: Option<Screen>,
    /// Buttons that are pressed in a game are not meant for the menus.
    is_playing: Arc<AtomicBool>,
}

/// Takes the screen as soon as nobody else has it.
pub(crate) fn open_screen() -> io::Result<Screen> {
    let mut tries = 0_u32;
    loop {
        match Screen::open() {
            Err(error) if tries >= SCREEN_TRIES => return Err(error),
            Err(_) => thread::sleep(SCREEN_WAIT),
            Ok(screen) => return Ok(screen),
        }
        tries = tries.saturating_add(1);
    }
}

impl OwnScreen {
    fn show(&mut self, canvas: &Canvas) -> io::Result<()> {
        let Some(screen) = &mut self.screen else {
            return Ok(());
        };
        screen.wait()?;
        screen.show(canvas.pixels())
    }
}

impl Display for OwnScreen {
    fn let_go(&mut self) {
        self.is_playing.store(true, Ordering::Relaxed);
        self.screen = None;
    }

    fn take_back(&mut self) -> io::Result<()> {
        self.screen = Some(open_screen()?);
        self.is_playing.store(false, Ordering::Relaxed);
        Ok(())
    }
}

/// A direction that is held down repeats.
#[derive(Default)]
struct Held(Option<(Key, Instant)>);

impl Held {
    fn change(&mut self, key: Key, action: Action) {
        let is_direction = [Key::Up, Key::Down, Key::Left, Key::Right].contains(&key);
        match action {
            Action::Pressed if is_direction => {
                self.0 = Instant::now().checked_add(REPEAT_AFTER).map(|at| (key, at));
            }
            Action::Pressed => self.0 = None,
            Action::Released => self.0 = self.0.filter(|(held, _)| *held != key),
        }
    }

    /// The button to press again now.
    fn repeated(&mut self) -> Option<Key> {
        let now = Instant::now();
        let (key, _) = self.0.filter(|(_, at)| *at <= now)?;
        self.0 = now.checked_add(REPEAT).map(|at| (key, at));
        Some(key)
    }

    fn wait(&self) -> Option<Duration> {
        let (_, at) = self.0?;
        Some(at.saturating_duration_since(Instant::now()))
    }
}

pub(super) fn run(setup: Setup) -> io::Result<()> {
    let mut screen = OwnScreen {
        screen: Some(open_screen()?),
        is_playing: Arc::default(),
    };
    let mut app = App::new(setup);
    let (sender, messages) = (app.sender.clone(), app.sender.clone());
    let (drive, art_drive) = (app.setup.drive.clone(), app.setup.drive.clone());
    let is_playing = screen.is_playing.clone();
    thread::spawn(move || {
        loop {
            // They may be gone for a moment, and come back.
            let Err(error) = pass_on_buttons(&messages, &is_playing);
            eprintln!("rg-front: buttons: {error}");
            thread::sleep(GLANCE);
        }
    });
    let watcher = sender.clone();
    let battery = app.setup.battery;
    thread::spawn(move || watch(&drive, battery, &watcher));
    let wanted = pictures::start(art_drive, sender);
    let start = Instant::now();
    let mut held = Held::default();
    loop {
        app.show(&mut screen, start, &wanted)?;
        app.wait(&mut screen, start, &mut held)?;
    }
}

impl App {
    fn show(
        &mut self,
        screen: &mut OwnScreen,
        start: Instant,
        wanted: &Sender<Art>,
    ) -> io::Result<()> {
        for art in self.missing_pictures() {
            let _ = wanted.send(art);
        }
        if self.paint(start.elapsed()) {
            screen.show(&self.canvas)?;
        }
        Ok(())
    }

    /// Sleeps until something happens, and takes it in with everything else that has happened by then.
    fn wait(&mut self, screen: &mut OwnScreen, start: Instant, held: &mut Held) -> io::Result<()> {
        let moves = self.paint_at.map(|at| at.saturating_sub(start.elapsed()));
        let waits = [Some(GLANCE), moves, held.wait()];
        let wait = waits.into_iter().flatten().min().unwrap_or(GLANCE);
        let mut next = match self.messages.recv_timeout(wait) {
            Ok(message) => Some(message),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return Err(io::ErrorKind::BrokenPipe.into()),
        };
        self.menus.set_time(self.setup.now());
        while let Some(message) = next {
            self.take(message, screen, held)?;
            next = self.messages.try_recv().ok();
        }
        if let Some(key) = held.repeated() {
            self.press(key, screen)?;
        }
        Ok(())
    }

    fn take(
        &mut self,
        message: Message,
        screen: &mut OwnScreen,
        held: &mut Held,
    ) -> io::Result<()> {
        match message {
            Message::Button(key, action) => {
                held.change(key, action);
                if action == Action::Pressed {
                    self.press(key, screen)?;
                }
            }
            Message::Picture(art, picture) => self.put_picture(art, picture),
            Message::Cover(art, picture) => self.deliver_cover(&art, picture),
            Message::Event(event) => self.event(event, screen)?,
        }
        Ok(())
    }
}

/// Passes on what happens to the buttons, until they are gone.
fn pass_on_buttons(messages: &Sender<Message>, is_playing: &AtomicBool) -> io::Result<Infallible> {
    let mut buttons = Buttons::open()?;
    loop {
        buttons.wait()?;
        for change in buttons.changes()? {
            let Change::Button(key, action) = change else {
                continue;
            };
            if action == Action::Released || !is_playing.load(Ordering::Relaxed) {
                let message = Message::Button(key, action);
                messages.send(message).map_err(io::Error::other)?;
            }
        }
    }
}

/// Tells when the battery's level or the place of the games drive changes.
fn watch(drive: &Drive, battery: Option<u8>, messages: &Sender<Message>) {
    let mut last = (None, None);
    loop {
        let now = (Some(state_of(drive)), battery.or_else(battery::level));
        let told = [
            now.0.filter(|_| now.0 != last.0).map(Event::Drive),
            (now.1 != last.1).then_some(Event::Battery(now.1)),
        ];
        for event in told.into_iter().flatten() {
            if messages.send(Message::Event(event)).is_err() {
                return;
            }
        }
        last = now;
        thread::sleep(GLANCE);
    }
}

fn state_of(drive: &Drive) -> DriveState {
    if drive.is_here() {
        return DriveState::Here;
    }
    let mut command = Command::new("rg-games");
    let output = command.arg("state").stdin(Stdio::null()).output();
    if output.is_ok_and(|output| output.stdout.starts_with(b"computer")) {
        DriveState::AtComputer
    } else {
        DriveState::Missing
    }
}
