//! Runs the menus from commands on standard input, without screen and buttons. Time only passes when a command says so,
//! and what happens in the background is only seen on `settle`: so the same script always gives the same pictures.

use std::io;
use std::thread;
use std::time::Duration;

use super::pictures::load;
use super::{App, Display, Message};
use crate::menu::request::{DriveState, Event};
use crate::script::{Command, Commands, save_screenshot};
use crate::setup::Setup;

/// Shows nothing: screenshots are made of the canvas.
struct NoScreen;

impl Display for NoScreen {
    fn let_go(&mut self) {}

    fn take_back(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Between two looks at whether the background work is done.
const GLANCE: Duration = Duration::from_millis(1);

pub(super) fn run(setup: Setup) -> io::Result<()> {
    let mut app = App::new(setup);
    let mut time = Duration::ZERO;
    let battery = Event::Battery(app.setup.battery);
    app.event(battery, &mut NoScreen)?;
    app.event(Event::Drive(DriveState::Here), &mut NoScreen)?;
    app.settle()?;
    for command in Commands::from_standard_input()? {
        match command? {
            Command::Press(key) => app.press(key, &mut NoScreen)?,
            Command::Hold(key, duration) => {
                app.press(key, &mut NoScreen)?;
                time = time.saturating_add(duration);
            }
            Command::Wait(duration) => time = time.saturating_add(duration),
            Command::Settle => app.settle()?,
            Command::TakeScreenshot(name) => {
                app.load_pictures();
                app.paint(time);
                save_screenshot(&app.setup, &name, &app.canvas)?;
            }
        }
    }
    app.settle()
}

impl App {
    /// Waits until nothing goes on in the background, also not what the menus want done because of it.
    fn settle(&mut self) -> io::Result<()> {
        loop {
            let is_done = self.errands.are_done();
            while let Ok(message) = self.messages.try_recv() {
                match message {
                    Message::Event(event) => self.event(event, &mut NoScreen)?,
                    Message::Cover(art, picture) => self.deliver_cover(&art, picture),
                    #[cfg(target_os = "linux")]
                    Message::Button(..) | Message::Picture(..) => {}
                }
            }
            if is_done && self.errands.are_done() {
                return Ok(());
            }
            thread::sleep(GLANCE);
        }
    }

    fn load_pictures(&mut self) {
        for art in self.missing_pictures() {
            let picture = load(&self.setup.drive, &art);
            self.put_picture(art, picture);
        }
    }
}
