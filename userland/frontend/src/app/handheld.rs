//! Runs the menus on the handheld: its screen, its buttons, and an eye on the battery and the games drive.

use std::convert::Infallible;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::company::{self, News};
use super::drive_tool::DriveTool;
use super::early::{self, Notes};
use super::errands::Errand;
use super::splash::{self, Cue};
use super::{App, Display, Ending, Light, Message, SharedSeats, lock, pictures};
use crate::draw::canvas::Canvas;
use crate::draw::shelf::Art;
use crate::drive::Drive;
use crate::key::{Action, Key};
use crate::levels::{Dial, Turn};
use crate::menu::request::{DriveState, Event};
use crate::pad::PadId;
use crate::player::link::Signal;
use crate::seats::Player;
use crate::setup::Setup;
use crate::sys::awake::Awake;
use crate::sys::buttons::{Buttons, Change};
use crate::sys::games::GamesWatch;
use crate::sys::pads::{Happening, Pads};
use crate::sys::screen::Screen;
use crate::sys::speed::{self, Busy};
use crate::sys::wireless::Strength;
use crate::sys::{backlight, battery, clock, levels, links};

/// How often the battery and the drive are looked at, and the time on the screen.
const GLANCE: Duration = Duration::from_secs(2);
/// How long a direction is held before it repeats, and how often it does then.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT: Duration = Duration::from_millis(75);
/// The program before may take a moment to let go of the screen.
const SCREEN_TRIES: u32 = 50;
const SCREEN_WAIT: Duration = Duration::from_millis(100);

/// Is there while the system still starts what the menus need, such as the games drive (`/etc/init.d/rcS`).
const STARTING: &str = "/run/rg-starting";
/// The menus are better than nothing if that never ends.
const LONGEST_START: Duration = Duration::from_secs(30);
const START_GLANCE: Duration = Duration::from_millis(10);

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

/// The screen, unless a game or the film at the start has it.
struct OwnScreen {
    screen: Option<Screen>,
    splash: Option<Splash>,
    /// The film still shows its last picture, until the menus put theirs over it.
    offered: Option<Notes>,
    listener: SharedListener,
}

/// The film at the start, which plays while the menus read the drive.
struct Splash {
    cues: Sender<Cue>,
    thread: JoinHandle<io::Result<Notes>>,
}

/// Tells the menus that the film is over, also when its thread fails.
struct SplashEnding(Sender<Message>);

impl Drop for SplashEnding {
    fn drop(&mut self) {
        // The menus end with this program, and so does that thread.
        let _ = self.0.send(Message::SplashEnded);
    }
}

/// Takes the screen, also from a film.
pub(crate) fn open_screen() -> io::Result<Screen> {
    let film = Notes::current();
    film.as_ref().map_or(Ok(()), Notes::end)?;
    let screen = take_screen(&Canvas::default())?;
    film.map_or(Ok(()), |film| film.take())?;
    Ok(screen)
}

/// Takes the screen as soon as nobody else has it.
pub(super) fn take_screen(canvas: &Canvas) -> io::Result<Screen> {
    patiently(|| Screen::open_with(canvas.pixels()))
}

/// Tries this until nobody else has the screen.
pub(crate) fn patiently<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut tries = 0_u32;
    loop {
        match attempt() {
            Err(error) if tries >= SCREEN_TRIES => return Err(error),
            Err(_) => thread::sleep(SCREEN_WAIT),
            Ok(done) => return Ok(done),
        }
        tries = tries.saturating_add(1);
    }
}

/// Plays the film on a thread of this program, for a card whose boot loader does not know [`crate::start`].
fn start_film(film: Vec<u8>, screen: Screen) -> io::Result<Notes> {
    let (notes, lock) = Notes::begin(Path::new(early::FOLDER))?;
    let own = notes.clone();
    thread::spawn(move || {
        if let Err(error) = early::perform(&film, (&own, lock), screen) {
            eprintln!("rg-front: the film at the start: {error}");
        }
    });
    Ok(notes)
}

impl OwnScreen {
    /// Takes the screen, or leaves it to a film that was not over yet.
    fn begin(&mut self, setup: &Setup, messages: Sender<Message>) -> io::Result<()> {
        if let Some(notes) = Notes::current() {
            self.await_film(notes, messages);
            return Ok(());
        }
        let screen = open_screen()?;
        if let Some(film) = splash::find(&setup.splash(), Path::new(splash::MARK)) {
            self.await_film(start_film(film, screen)?, messages);
        } else {
            self.screen = Some(screen);
        }
        Ok(())
    }

    fn await_film(&mut self, notes: Notes, messages: Sender<Message>) {
        let (cues, heard) = channel();
        let thread = thread::spawn(move || {
            let _ending = SplashEnding(messages);
            notes.wait_for_end(&heard)?;
            Ok(notes)
        });
        self.splash = Some(Splash { cues, thread });
    }

    fn tell_splash(&self, cue: Cue) {
        if let Some(splash) = &self.splash {
            // An error means that it is ending right now.
            let _ = splash.cues.send(cue);
        }
    }

    /// The film may end once there is something to show.
    fn hear(&self, event: &Event) {
        if has_something_to_show(event) {
            self.tell_splash(Cue::Ready);
        }
    }

    /// Ends the film if it still runs, and takes the screen back.
    fn end_splash(&mut self) -> io::Result<()> {
        self.tell_splash(Cue::Stop);
        if let Some(splash) = self.splash.take() {
            // The film must not take the menus with it.
            match splash.thread.join() {
                Ok(Ok(notes)) => self.offered = Some(notes),
                Ok(Err(_)) | Err(_) => self.screen = Some(open_screen()?),
            }
        }
        Ok(())
    }

    /// Tells the film's program that it is not needed any more.
    fn accept(&mut self) -> io::Result<()> {
        self.offered.take().map_or(Ok(()), |notes| notes.take())
    }

    fn put_up(&mut self, canvas: &Canvas) -> io::Result<()> {
        if self.offered.is_some() {
            self.screen = Some(take_screen(canvas)?);
            return self.accept();
        }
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
        // A film goes on until the game has a picture, and the game ends it.
        self.splash = None;
        self.offered = None;
        self.screen = None;
    }

    fn run(&mut self, command: Command) -> io::Result<Ending> {
        let (sender, news) = channel();
        *lock(&self.listener) = Listener::Game(sender.clone());
        speed::keep_up_with(Busy::Game);
        let ending = company::keep(command, (sender, &news));
        speed::keep_up_with(Busy::Menus);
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
        self.end_splash()?;
        self.put_up(canvas)
    }

    fn light(&mut self, light: Light) {
        set_light(light);
    }

    fn set_light(&mut self, step: u8) {
        if let Err(error) = backlight::set_step(step) {
            eprintln!("rg-front: the light: {error}");
        }
    }

    fn set_clock(&mut self, time: u64) {
        if let Err(error) = clock::set(time) {
            eprintln!("rg-front: the clock: {error}");
        }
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
        screen: None,
        splash: None,
        offered: None,
        listener: Arc::new(Mutex::new(Listener::Menus)),
    };
    speed::keep_up_with(Busy::Menus);
    let (sender, messages) = channel();
    screen.begin(&setup, sender.clone())?;
    wait_for_system();
    set_light(Light::Full);
    let mut app = App::new(setup, (sender, messages));
    let art_drive = app.setup.drive.clone();
    let light = Event::Light(backlight::step().ok());
    let _ = app.sender.send(Message::Event(light));
    start_threads(&app, &screen.listener);
    let wanted = pictures::start(art_drive, app.sender.clone());
    let start = Instant::now();
    let mut held = Held::default();
    loop {
        app.set_time(start.elapsed());
        app.look_after_itself(&mut screen)?;
        app.show(&mut screen, &wanted)?;
        app.wait(&mut screen, start, &mut held)?;
    }
}

/// The film can play before the rest of the system is there, but the menus cannot do without it.
fn wait_for_system() {
    let start = Instant::now();
    while Path::new(STARTING).exists() {
        if start.elapsed() > LONGEST_START {
            eprintln!("rg-front: the system is still starting");
            return;
        }
        thread::sleep(START_GLANCE);
    }
}

/// Those that tell what happens to the handheld.
fn start_threads(app: &App, listener: &SharedListener) {
    let (sender, awake) = (app.sender.clone(), SharedAwake::default());
    let nudge = app.bluetooth.nudge();
    links::watch(&app.setup.bluetooth_state, move || nudge.send());
    let dials = start_dials(&app.setup, &sender, listener);
    let post = ButtonsPost {
        messages: sender.clone(),
        listener: listener.clone(),
        dials,
        is_menu_held: false,
        seats: app.seats.clone(),
        sticks: Vec::new(),
    };
    start_buttons(post, awake.clone());
    let (drive, battery) = (app.setup.drive.clone(), app.setup.battery);
    let tool = DriveTool(app.setup.games_tool.clone());
    thread::spawn(move || watch((&drive, &tool, battery), &awake, &sender));
}

/// Changes the volume and the brightness on a thread of its own, and tells whoever has the screen.
fn start_dials(
    setup: &Setup,
    messages: &Sender<Message>,
    listener: &SharedListener,
) -> Sender<(Dial, Turn)> {
    let (levels, seen_by) = (messages.clone(), listener.clone());
    let bluetooth = (setup.bluetooth_tool.clone(), setup.bluetooth_state.clone());
    levels::start(bluetooth, move |level| {
        let message = if pass_to_game(&seen_by, Signal::Level(level)) {
            Message::Level(level)
        } else if level.dial == Dial::Light {
            Message::Event(Event::Light(Some(level.step)))
        } else {
            return;
        };
        // The menus end with this program, and so does this thread.
        let _ = levels.send(message);
    })
}

/// Passes on the buttons and sticks on a thread of its own, for as long as the program runs.
fn start_buttons(mut post: ButtonsPost, awake: SharedAwake) {
    thread::spawn(move || {
        loop {
            // They may be gone for a moment, and come back.
            let Err(error) = post.pass_on(&awake);
            eprintln!("rg-front: buttons: {error}");
            thread::sleep(GLANCE);
        }
    });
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
            // The first button only skips the film. The volume is changed elsewhere.
            Message::Button(key, Action::Pressed) if screen.splash.is_some() => {
                if key.turn().is_none() {
                    screen.tell_splash(Cue::Stop);
                }
            }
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
            Message::GamesChanged => self.errands.send(Errand::LookAgain(None)),
            Message::Event(event) => {
                screen.hear(&event);
                self.event(event, screen)?;
            }
            Message::Level(level) => self.note_level(level),
            Message::SplashEnded => {
                screen.end_splash()?;
                self.come_back();
            }
        }
        Ok(())
    }
}

/// Whether the menus have games now, or know that the drive is not here.
const fn has_something_to_show(event: &Event) -> bool {
    matches!(
        event,
        Event::Library(_)
            | Event::Drive(DriveState::AtComputer | DriveState::Missing | DriveState::New)
    )
}

/// A controller, or none for the handheld's own buttons.
type Source = Option<PadId>;

/// Where the buttons and sticks go.
struct ButtonsPost {
    messages: Sender<Message>,
    listener: SharedListener,
    dials: Sender<(Dial, Turn)>,
    is_menu_held: bool,
    seats: SharedSeats,
    /// Where the sticks of each are.
    sticks: Vec<(Source, [i16; 4])>,
}

impl ButtonsPost {
    /// Passes on what happens to them, until they are gone.
    fn pass_on(&mut self, awake: &SharedAwake) -> io::Result<Infallible> {
        let mut buttons = Buttons::open()?;
        let mut pads = Pads::new()?;
        loop {
            for change in buttons.changes()? {
                // This one woke the handheld up and does not ask for the menu.
                let woke = matches!(change, Change::Button(Key::Power, _));
                if !woke || !lock(awake).has_just_woken() {
                    self.change(None, change)?;
                }
            }
            for (pad, what) in pads.changes() {
                match what {
                    Happening::Came => {
                        lock(&self.seats).sit(pad);
                        self.tell_seats()?;
                    }
                    Happening::Changed(change) => self.change(Some(pad), change)?,
                    Happening::Gone => {
                        self.sticks.retain(|(source, _)| *source != Some(pad));
                        lock(&self.seats).leave(pad);
                        self.tell_seats()?;
                        if matches!(pad, PadId::Usb(_)) {
                            pass_to_game(&self.listener, Signal::Unplugged);
                        }
                    }
                }
            }
            buttons.wait(&pads)?;
        }
    }

    fn tell_seats(&self) -> io::Result<()> {
        let seats = lock(&self.seats).clone();
        let message = Message::Event(Event::Seats(seats));
        self.messages.send(message).map_err(io::Error::other)
    }

    fn player(&self, source: Source) -> Player {
        let of = |pad| lock(&self.seats).of(pad);
        source.and_then(of).unwrap_or_default()
    }

    fn change(&mut self, source: Source, change: Change) -> io::Result<()> {
        match change {
            Change::Button(key, action) => self.button(source, key, action),
            Change::Stick(place, far) => {
                self.stick(source, place, far);
                Ok(())
            }
        }
    }

    fn stick(&mut self, source: Source, place: usize, far: i16) {
        if self.sticks.iter().all(|(known, _)| *known != source) {
            self.sticks.push((source, [0; 4]));
        }
        let mut all = self.sticks.iter_mut();
        let sticks = all.find(|(known, _)| *known == source);
        if let Some(stick) = sticks.and_then(|(_, sticks)| sticks.get_mut(place)) {
            *stick = far;
        }
        let player = self.player(source);
        let theirs = self.sticks.iter();
        let theirs = theirs.filter(|(source, _)| self.player(*source) == player);
        // The first player may use a controller while the handheld's own sticks rest.
        let sticks = theirs.fold([0_i16; 4], |far, (_, sticks)| {
            std::array::from_fn(|place| {
                let both = [far, *sticks].map(|sticks| sticks.get(place).copied());
                let farther = both
                    .into_iter()
                    .flatten()
                    .max_by_key(|far| far.unsigned_abs());
                farther.unwrap_or_default()
            })
        });
        pass_to_game(&self.listener, Signal::Sticks(player, sticks));
    }

    fn button(&mut self, source: Source, key: Key, action: Action) -> io::Result<()> {
        // A controller has no volume to press with it.
        if key == Key::Menu && source.is_none() {
            self.is_menu_held = action == Action::Pressed;
        }
        if let (Some(turn), Action::Pressed) = (key.turn(), action) {
            let dial = if self.is_menu_held {
                Dial::Light
            } else {
                Dial::Sound
            };
            self.dials.send((dial, turn)).map_err(io::Error::other)?;
        }
        let signal = Signal::Button(self.player(source), key, action);
        let is_for_menus = pass_to_game(&self.listener, signal);
        // The menus have to know when a button that was pressed there is let go in a game.
        if is_for_menus || action == Action::Released {
            let message = Message::Button(key, action);
            self.messages.send(message).map_err(io::Error::other)?;
        }
        Ok(())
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

/// Tells when the battery's level, the place of the games drive or the games on it change.
fn watch(
    (drive, tool, battery): (&Drive, &DriveTool, Option<u8>),
    awake: &SharedAwake,
    messages: &Sender<Message>,
) {
    let mut last = (None, None);
    let mut watch = GamesWatch::default();
    let games = drive.games();
    let mut strength = Strength::default();
    loop {
        lock(awake).look();
        let now = (Some(tool.state(drive)), battery.or_else(battery::level));
        let drive_news = now.0.filter(|_| now.0 != last.0);
        let is_here = now.0 == Some(DriveState::Here);
        if watch.have_changed(is_here.then_some(&*games))
            && messages.send(Message::GamesChanged).is_err()
        {
            return;
        }
        let told = [
            drive_news
                .filter(|_| is_here)
                .map(|_| Event::Format(tool.format())),
            drive_news.map(Event::Drive),
            (now.1 != last.1).then_some(Event::Battery(now.1)),
            strength.look().map(Event::Signal),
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
