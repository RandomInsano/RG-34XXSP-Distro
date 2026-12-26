//! Runs the menus from commands on standard input, without screen and buttons. Time only passes when a command says so,
//! and what happens in the background is only seen on `settle`: so the same script always gives the same pictures.

use std::io;
use std::process;
use std::thread;
use std::time::Duration;

use super::pictures::load;
use super::{App, Display, Ending, Light, Message};
use crate::draw::canvas::Canvas;
use crate::menu::request::{DriveState, Event};
use crate::script::{Command, Commands, save_screenshot};
use crate::setup::Setup;

/// Shows nothing: screenshots are made of the canvas.
struct NoScreen;

impl Display for NoScreen {
    fn let_go(&mut self) {}

    /// The game goes on with the script where the menus are now.
    fn run(&mut self, mut command: process::Command) -> io::Result<Ending> {
        command.status().map(Ending::ByItself)
    }

    fn take_back(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn show(&mut self, _: &Canvas) -> io::Result<()> {
        Ok(())
    }

    fn light(&mut self, _: Light) {}

    fn may_sleep(&self) -> bool {
        true
    }

    fn sleep(&mut self) {}

    fn switch_off(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Between two looks at whether the background work is done.
const GLANCE: Duration = Duration::from_millis(1);

pub(super) fn run(setup: Setup) -> io::Result<()> {
    let mut app = App::new(setup);
    let battery = Event::Battery(app.setup.battery);
    app.event(battery, &mut NoScreen)?;
    app.event(Event::Drive(DriveState::Here), &mut NoScreen)?;
    app.settle()?;
    for command in Commands::from_standard_input()? {
        match command? {
            Command::TakeScreenshot(name) if app.is_off => {
                save_screenshot(&app.setup, &name, &app.canvas)?;
            }
            _ if app.is_off => break,
            Command::Press(key) => app.press(key, &mut NoScreen)?,
            Command::Hold(key, duration) => {
                app.press(key, &mut NoScreen)?;
                app.pass(duration)?;
            }
            Command::Wait(duration) => app.pass(duration)?,
            Command::Settle => app.settle()?,
            Command::TakeScreenshot(name) => {
                app.load_pictures();
                app.paint();
                save_screenshot(&app.setup, &name, &app.canvas)?;
            }
        }
    }
    if app.is_off {
        return Ok(());
    }
    app.settle()
}

impl App {
    /// Lets time pass.
    fn pass(&mut self, duration: Duration) -> io::Result<()> {
        self.set_time(self.now.saturating_add(duration));
        self.look_after_itself(&mut NoScreen)
    }

    /// Waits until nothing goes on in the background, also not what the menus want done because of it.
    fn settle(&mut self) -> io::Result<()> {
        loop {
            self.look_up(self.menus.check());
            let is_done = self.are_all_done();
            while let Ok(message) = self.messages.try_recv() {
                match message {
                    Message::Event(event) => self.event(event, &mut NoScreen)?,
                    Message::Cover(art, picture) => self.deliver_cover(&art, picture),
                    #[cfg(target_os = "linux")]
                    Message::Button(..) | Message::Picture(..) => {}
                }
            }
            if is_done && self.are_all_done() {
                return Ok(());
            }
            thread::sleep(GLANCE);
        }
    }

    fn are_all_done(&self) -> bool {
        self.errands.are_done() && self.wifi.is_done() && !self.is_checking
    }

    fn load_pictures(&mut self) {
        for art in self.missing_pictures() {
            let picture = load(&self.setup.drive, &art);
            self.put_picture(art, picture);
        }
    }
}
