//! Runs the menus: brings button presses and what happens in the background to them, does what they ask for, and shows
//! their screens. It sleeps until something happens.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::Duration;

mod covers;
mod errands;
#[cfg(target_os = "linux")]
mod handheld;
#[cfg(target_os = "linux")]
pub(crate) use handheld::open_screen;
mod launch;
mod pictures;
mod scripted;
mod storage_tool;
mod unpack;

use crate::draw::canvas::Canvas;
use crate::draw::picture::Picture;
use crate::draw::screens::Painter;
use crate::draw::shelf::{Art, Shelf};
use crate::key::Key;
use crate::menu::Menus;
use crate::menu::request::{DriveState, Event, Request};
use crate::menu::view::View;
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

/// The screen, which only one program can have.
trait Display {
    /// A game needs it now.
    fn let_go(&mut self);
    /// The game has ended.
    fn take_back(&mut self) -> io::Result<()>;
}

struct App {
    /// For threads that have something to tell.
    #[cfg(target_os = "linux")]
    sender: std::sync::mpsc::Sender<Message>,
    setup: Setup,
    menus: Menus,
    messages: Receiver<Message>,
    errands: Errands,
    canvas: Canvas,
    painter: Painter,
    shelf: Shelf,
    /// What is on the screen, unless it has to be painted anyway.
    shown: Option<View>,
    /// When something on the screen moves by itself.
    paint_at: Option<Duration>,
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

/// The ids of the emulators that are installed.
fn installed(folder: &Path) -> HashSet<String> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let names = files.filter_map(|file| file.file_name().into_string().ok());
    names
        .filter_map(|name| name.strip_suffix(".so").map(str::to_owned))
        .collect()
}

impl App {
    fn new(setup: Setup) -> Self {
        let (sender, messages) = std::sync::mpsc::channel();
        let mut menus = Menus::new(installed(&setup.emulators()));
        menus.set_time(setup.now());
        Self {
            errands: Errands::start(&setup, sender.clone()),
            #[cfg(target_os = "linux")]
            sender,
            menus,
            messages,
            setup,
            canvas: Canvas::default(),
            painter: Painter::default(),
            shelf: Shelf::default(),
            shown: None,
            paint_at: None,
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
        self.menus.handle(event);
        self.carry_out(display)
    }

    /// Does what the menus ask for. Games are played here, everything else elsewhere.
    fn carry_out(&mut self, display: &mut dyn Display) -> io::Result<()> {
        for request in self.menus.take_requests() {
            let Request::Play(order) = request else {
                self.errands.send(Errand::Do(request));
                continue;
            };
            self.errands.send(Errand::NotePlayed(order.game.clone()));
            display.let_go();
            let result = launch::play(&self.setup, &order);
            display.take_back()?;
            self.shown = None;
            self.errands.send(Errand::LookAtSaves);
            self.menus.set_time(self.setup.now());
            self.menus.handle(Event::GameEnded(order.game, result));
        }
        Ok(())
    }

    /// Paints the screen if it changed. `now` is counted from the start of the program.
    fn paint(&mut self, now: Duration) -> bool {
        let view = self.menus.view();
        let moves = self.paint_at.is_some_and(|at| now >= at);
        if self.shown.as_ref() == Some(&view) && !moves {
            return false;
        }
        self.paint_at = self
            .painter
            .paint(&mut self.canvas, &view, &self.shelf, now);
        self.shown = Some(view);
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
