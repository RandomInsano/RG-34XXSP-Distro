//! Runs the menus on the handheld: its screen, its buttons, and an eye on the battery and the games drive.

use std::convert::Infallible;
use std::io;
use std::process::{Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::company::{self, News};
use super::{App, Display, Ending, Light, Message, pictures};
use crate::draw::canvas::Canvas;
use crate::draw::shelf::Art;
use crate::drive::Drive;
use crate::key::{Action, Key};
use crate::menu::request::{DriveState, Event};
use crate::player::link::Signal;
use crate::setup::Setup;
use crate::sys::awake::Awake;
use crate::sys::buttons::{Buttons, Change};
use crate::sys::screen::Screen;
use crate::sys::{backlight, battery};

/// How often the battery and the drive are looked at, and the time on the screen.
const GLANCE: Duration = Duration::from_secs(2);
/// How long a direction is held before it repeats, and how often it does then.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT: Duration = Duration::from_millis(75);
/// The program before may take a moment to let go of the screen.
const SCREEN_TRIES: u32 = 50;
const SCREEN_WAIT: Duration = Duration::from_millis(100);

/// How long the last words stay.
const FAREWELL: Duration = Duration::from_millis(2500);

/// Who the buttons are for.
enum Listener {
    Menus,
    /// A game is starting or has just ended.
    Nobody,
    Game(Sender<News>),
}

type SharedListener = Arc<Mutex<Listener>>;
type SharedAwake = Arc<Mutex<Awake>>;

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The screen, unless a game has it.
struct OwnScreen {
    screen: Option<Screen>,
    listener: SharedListener,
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
    fn put_up(&mut self, canvas: &Canvas) -> io::Result<()> {
        let Some(screen) = &mut self.screen else {
            return Ok(());
        };
        screen.wait()?;
        screen.show(canvas.pixels())
    }
}

impl Display for OwnScreen {
    fn let_go(&mut self) {
        *lock(&self.listener) = Listener::Nobody;
        self.screen = None;
    }

    fn run(&mut self, command: Command) -> io::Result<Ending> {
        let (sender, news) = channel();
        *lock(&self.listener) = Listener::Game(sender.clone());
        let ending = company::keep(command, (sender, &news));
        *lock(&self.listener) = Listener::Nobody;
        ending
    }

    fn take_back(&mut self) -> io::Result<()> {
        self.screen = Some(open_screen()?);
        // The game may have ended in the middle of its rest.
        set_light(Light::Full);
        *lock(&self.listener) = Listener::Menus;
        Ok(())
    }

    fn show(&mut self, canvas: &Canvas) -> io::Result<()> {
        self.put_up(canvas)
    }

    fn light(&mut self, light: Light) {
        set_light(light);
    }

    fn may_sleep(&self) -> bool {
        !battery::is_on_cable()
    }

    fn sleep(&mut self) {
        sleep();
    }

    fn switch_off(&mut self) -> io::Result<()> {
        Command::new("poweroff").stdin(Stdio::null()).status()?;
        thread::sleep(FAREWELL);
        self.put_up(&Canvas::default())?;
        // The system ends this program on its way.
        loop {
            thread::park();
        }
    }
}

/// Without it, all still works.
fn set_light(light: Light) {
    let result = match light {
        Light::Full => backlight::restore(),
        Light::Low => backlight::dim(),
    };
    if let Err(error) = result {
        eprintln!("rg-front: the light: {error}");
    }
}

/// Puts the handheld to sleep, and comes back when it is awake.
pub(crate) fn sleep() {
    let mut command = Command::new("rg-suspend");
    match command.stdin(Stdio::null()).status() {
        Ok(status) if status.success() => {}
        Ok(status) => eprintln!("rg-front: rg-suspend ended with {status}"),
        Err(error) => eprintln!("rg-front: rg-suspend: {error}"),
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
        listener: Arc::new(Mutex::new(Listener::Menus)),
    };
    set_light(Light::Full);
    let mut app = App::new(setup);
    let (sender, messages) = (app.sender.clone(), app.sender.clone());
    let (drive, art_drive) = (app.setup.drive.clone(), app.setup.drive.clone());
    let listener = screen.listener.clone();
    let awake = SharedAwake::default();
    let looked_at = awake.clone();
    thread::spawn(move || {
        loop {
            // They may be gone for a moment, and come back.
            let Err(error) = pass_on_buttons(&messages, &listener, &awake);
            eprintln!("rg-front: buttons: {error}");
            thread::sleep(GLANCE);
        }
    });
    let watcher = sender.clone();
    let battery = app.setup.battery;
    thread::spawn(move || watch((&drive, battery), &looked_at, &watcher));
    let wanted = pictures::start(art_drive, sender);
    let start = Instant::now();
    let mut held = Held::default();
    loop {
        app.set_time(start.elapsed());
        app.look_after_itself(&mut screen)?;
        app.show(&mut screen, &wanted)?;
        app.wait(&mut screen, start, &mut held)?;
    }
}

impl App {
    fn show(&mut self, screen: &mut OwnScreen, wanted: &Sender<Art>) -> io::Result<()> {
        if !self.idle.is_resting() {
            for art in self.missing_pictures() {
                let _ = wanted.send(art);
            }
        }
        if self.paint() {
            screen.put_up(&self.canvas)?;
            if self.idle.is_resting() && self.paint_at.is_none() {
                screen.light(Light::Low);
            }
        }
        Ok(())
    }

    /// How long nothing has to be done, unless something happens.
    fn rest_of_wait(&self, start: Instant, held: &Held) -> Duration {
        let now = start.elapsed();
        let moves = self.paint_at.map(|at| at.saturating_sub(now));
        // The time stands on the resting screen, and saves are so many minutes old.
        let clock = if self.idle.is_resting() {
            self.setup.until_minute()
        } else {
            GLANCE
        };
        let waits = [moves, held.wait(), self.idle.wait(now)];
        waits.into_iter().flatten().fold(clock, Duration::min)
    }

    /// Sleeps until something happens, and takes it in with everything else that has happened by then.
    fn wait(&mut self, screen: &mut OwnScreen, start: Instant, held: &mut Held) -> io::Result<()> {
        let wait = self.rest_of_wait(start, held);
        let mut next = match self.messages.recv_timeout(wait) {
            Ok(message) => Some(message),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return Err(io::ErrorKind::BrokenPipe.into()),
        };
        self.set_time(start.elapsed());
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
            // A button that wakes the screen does nothing else, also when it is held.
            Message::Button(key, Action::Pressed) if self.idle.is_resting() => {
                self.press(key, screen)?;
            }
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

/// Passes on what happens to the buttons and sticks, until they are gone.
fn pass_on_buttons(
    messages: &Sender<Message>,
    listener: &SharedListener,
    awake: &SharedAwake,
) -> io::Result<Infallible> {
    let mut buttons = Buttons::open()?;
    let mut sticks = [0; 4];
    loop {
        buttons.wait()?;
        let before = sticks;
        for change in buttons.changes()? {
            match change {
                // This one woke the handheld up and does not ask for the menu.
                Change::Button(Key::Power, _) if lock(awake).has_just_woken() => {}
                Change::Button(key, action) => {
                    let is_for_menus = pass_to_game(listener, Signal::Button(key, action));
                    // The menus have to know when a button that was pressed there is let go in a game.
                    if is_for_menus || action == Action::Released {
                        let message = Message::Button(key, action);
                        messages.send(message).map_err(io::Error::other)?;
                    }
                }
                Change::Stick(place, far) => {
                    if let Some(stick) = sticks.get_mut(place) {
                        *stick = far;
                    }
                }
            }
        }
        if sticks != before {
            pass_to_game(listener, Signal::Sticks(sticks));
        }
    }
}

/// Tells the game that runs, if there is one. Says whether the menus should know instead.
fn pass_to_game(listener: &SharedListener, signal: Signal) -> bool {
    match &*lock(listener) {
        Listener::Menus => return true,
        Listener::Nobody => {}
        Listener::Game(news) => {
            // An error means that it is ending right now.
            let _ = news.send(News::Pass(signal));
        }
    }
    false
}

/// Tells when the battery's level or the place of the games drive changes.
fn watch((drive, battery): (&Drive, Option<u8>), awake: &SharedAwake, messages: &Sender<Message>) {
    let mut last = (None, None);
    loop {
        lock(awake).look();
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
