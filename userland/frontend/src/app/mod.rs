//! Runs the menus: brings button presses and what happens in the background to them, does what they ask for, and shows
//! their screens. It sleeps until something happens.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, ExitStatus};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

#[cfg(any(target_os = "linux", test))]
mod company;
mod copies;
mod covers;
mod errands;
#[cfg(target_os = "linux")]
mod handheld;
#[cfg(target_os = "linux")]
pub(crate) use handheld::{open_screen, sleep};
mod launch;
mod pictures;
mod scripted;
mod storage_tool;
mod unpack;
#[cfg(any(target_os = "linux", test))]
mod watch;

use crate::draw::canvas::Canvas;
use crate::draw::picture::Picture;
use crate::draw::screens::Painter;
use crate::draw::shelf::{Art, Shelf};
use crate::key::Key;
use crate::library::GameId;
use crate::menu::Menus;
use crate::menu::request::{Check, DriveState, Event, Order, Request};
use crate::menu::view::View;
use crate::player::session::{Left, Saved};
use crate::power::Off;
use crate::setup::Setup;
use errands::{Errand, Errands};

/// Something for the main loop.
#[derive(Debug)]
enum Message {
    #[cfg(target_os = "linux")]
    Button(Key, crate::key::Action),
    Event(Event),
    #[cfg(target_os = "linux")]
    Picture(Art, Option<Picture>),
    /// Box art that was just downloaded.
    Cover(Art, Picture),
}

/// How a game's program ended.
#[derive(Clone, Copy, Debug)]
enum Ending {
    ByItself(ExitStatus),
    /// It had frozen.
    #[cfg(any(target_os = "linux", test))]
    Closed,
}

/// The screen and the buttons, which only one program can have.
trait Display {
    /// A game needs it now.
    fn let_go(&mut self);
    /// Runs the game's program until it ends.
    fn run(&mut self, command: Command) -> io::Result<Ending>;
    /// The game has ended.
    fn take_back(&mut self) -> io::Result<()>;
    /// Shows a picture that is no screen of the menus.
    fn show(&mut self, canvas: &Canvas) -> io::Result<()>;
    /// Comes back when the handheld is awake again.
    fn sleep(&mut self);
    /// Tells the handheld to switch off, and shows nothing any more after a while.
    fn switch_off(&mut self) -> io::Result<()>;
}

struct App {
    /// For threads that have something to tell.
    #[cfg(target_os = "linux")]
    sender: Sender<Message>,
    setup: Setup,
    menus: Menus,
    messages: Receiver<Message>,
    errands: Errands,
    canvas: Canvas,
    painter: Painter,
    /// Looks games up in the lists of known copies.
    checks: Sender<Option<Check>>,
    /// The game it was told to look up last, and whether it still is at it.
    checked: Option<Check>,
    is_checking: bool,
    /// The games on the screen without their box art, as told to whoever looks for it.
    lacking: Vec<GameId>,
    shelf: Shelf,
    /// What is on the screen, unless it has to be painted anyway.
    shown: Option<View>,
    /// When something on the screen moves by itself.
    paint_at: Option<Duration>,
    /// The handheld is switching off.
    is_off: bool,
}

/// Shows the menus until the program is told to stop.
///
/// # Errors
///
/// When there is no screen, or it stops working.
pub fn run(setup: Setup) -> io::Result<()> {
    if setup.shots.is_some() {
        return scripted::run(setup);
    }
    #[cfg(target_os = "linux")]
    return handheld::run(setup);
    #[cfg(not(target_os = "linux"))]
    Err(io::Error::other(
        "without the handheld's screen, only a script can run the menus (RG_SHOTS)",
    ))
}

/// The ids of the consoles that have a list of known copies.
fn listed(folder: &Path) -> HashSet<String> {
    names(folder, ".txt")
}

/// The ids of the emulators that are installed.
fn installed(folder: &Path) -> HashSet<String> {
    names(folder, ".so")
}

/// The names of the files that end like this, without that.
fn names(folder: &Path, ending: &str) -> HashSet<String> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let names = files.filter_map(|file| file.file_name().into_string().ok());
    names
        .filter_map(|name| name.strip_suffix(ending).map(str::to_owned))
        .collect()
}

impl App {
    fn new(setup: Setup) -> Self {
        let (sender, messages) = std::sync::mpsc::channel();
        let mut menus = Menus::new(installed(&setup.emulators()));
        menus.set_time(setup.now());
        menus.set_lists(listed(&setup.lists));
        Self {
            checks: copies::start(&setup, sender.clone()),
            checked: None,
            is_checking: false,
            errands: Errands::start(&setup, sender.clone()),
            #[cfg(target_os = "linux")]
            sender,
            menus,
            messages,
            canvas: Canvas::default(),
            painter: Painter::new(setup.pace),
            lacking: Vec::new(),
            shelf: Shelf::default(),
            shown: None,
            paint_at: None,
            is_off: false,
            setup,
        }
    }

    fn press(&mut self, key: Key, display: &mut dyn Display) -> io::Result<()> {
        self.menus.press(key);
        self.carry_out(display)
    }

    fn event(&mut self, event: Event, display: &mut dyn Display) -> io::Result<()> {
        if event == Event::Drive(DriveState::Here) {
            // Everything on it may have changed.
            self.shelf.clear();
            self.errands.send(Errand::Begin);
        }
        if matches!(&event, Event::Checked(check, _) if self.checked.as_ref() == Some(check)) {
            self.is_checking = false;
        }
        self.menus.handle(event);
        self.carry_out(display)
    }

    /// Does what the menus ask for. Games are played here, everything else elsewhere.
    fn carry_out(&mut self, display: &mut dyn Display) -> io::Result<()> {
        for request in self.menus.take_requests() {
            match request {
                Request::Play(order) => return self.play(&order, display),
                Request::Off(off) => return self.put_away(off, "", display),
                request @ (Request::Unpack(_)
                | Request::Stop(_)
                | Request::Remove { .. }
                | Request::SetShare(_)
                | Request::LookAtStorage(_)
                | Request::SaveSettings(_)
                | Request::DeleteSave(_)) => self.errands.send(Errand::Do(request)),
            }
        }
        Ok(())
    }

    fn play(&mut self, order: &Order, display: &mut dyn Display) -> io::Result<()> {
        // The game needs the card, and most of it has been read by now.
        self.look_up(None);
        self.errands.send(Errand::NotePlayed(order.game.clone()));
        display.let_go();
        let result = launch::play(&self.setup, order, display);
        display.take_back()?;
        self.come_back();
        self.errands.send(Errand::LookAtSaves);
        self.menus.set_time(self.setup.now());
        let left = *result.as_ref().unwrap_or(&Left::ToMenus);
        let ended = Event::GameEnded(order.game.clone(), result.map(|_| ()));
        self.menus.handle(ended);
        match left {
            Left::ToMenus => Ok(()),
            Left::ToSwitchOff(off, saved) => {
                self.menus
                    .put_away(off, (saved == Saved::Yes).then_some(order));
                self.carry_out_the_rest();
                self.put_away(off, &saved.text(&order.title), display)
            }
        }
    }

    /// What the menus want done before the handheld switches off.
    fn carry_out_the_rest(&mut self) {
        for request in self.menus.take_requests() {
            self.errands.send(Errand::Do(request));
        }
    }

    /// Something else was on the screen.
    fn come_back(&mut self) {
        self.shown = None;
        self.painter.come_back();
    }

    /// `text` is what to say while it switches off.
    fn put_away(&mut self, off: Off, text: &str, display: &mut dyn Display) -> io::Result<()> {
        self.look_up(None);
        if off == Off::Sleep {
            display.show(&Canvas::default())?;
            display.sleep();
            self.come_back();
            return Ok(());
        }
        self.canvas.farewell(off.title(), text);
        display.show(&self.canvas)?;
        self.errands.finish();
        self.is_off = true;
        display.switch_off()
    }

    fn look_up(&mut self, check: Option<Check>) {
        if check != self.checked {
            // An error means that its thread has died, and then nothing is looked up.
            let _ = self.checks.send(check.clone());
            self.is_checking = check.is_some();
            self.checked = check;
        }
    }

    /// Paints the screen if it changed. `now` is counted from the start of the program.
    fn paint(&mut self, now: Duration) -> bool {
        self.look_up(self.menus.check());
        let view = self.menus.view();
        let moves = self.paint_at.is_some_and(|at| now >= at);
        if self.shown.as_ref() == Some(&view) && !moves {
            return false;
        }
        self.paint_at = self
            .painter
            .paint(&mut self.canvas, &view, &self.shelf, now);
        self.shown = Some(view);
        if self.painter.lacking() != self.lacking {
            self.lacking = self.painter.lacking().to_vec();
            self.errands.send(Errand::LackCovers(self.lacking.clone()));
        }
        true
    }

    /// What the menus will show next needs these pictures.
    fn missing_pictures(&mut self) -> Vec<Art> {
        self.shelf.missing(&self.menus.view())
    }

    fn deliver_cover(&mut self, art: &Art, picture: Picture) {
        self.shelf.deliver(art, picture);
        self.shown = None;
    }

    fn put_picture(&mut self, art: Art, picture: Option<Picture>) {
        self.shelf.put(art, picture);
        self.shown = None;
    }
}
