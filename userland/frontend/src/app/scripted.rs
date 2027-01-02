//! Runs the menus from commands on standard input, without screen and buttons. Time only passes when a command says so,
//! and what happens in the background is only seen on `settle`: so the same script always gives the same pictures.

use std::io;
use std::process;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use super::drive_tool::DriveTool;
use super::pictures::load;
use super::{App, Display, Ending, Light, Message, lock};
use crate::bluetooth::{Address, Kind, News, Status};
use crate::draw::canvas::Canvas;
use crate::key::Key;
use crate::menu::request::{DriveState, Event};
use crate::script::{Command, Commands, save_screenshot, turned};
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

    fn set_light(&mut self, _: u8) {}

    fn set_clock(&mut self, _: u64) {}

    fn may_sleep(&self) -> bool {
        true
    }

    fn sleep(&mut self) {}

    fn switch_off(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// How bright the screen is that is not there.
const LIGHT: u8 = 7;
/// Between two looks at whether the background work is done.
const GLANCE: Duration = Duration::from_millis(1);

pub(super) fn run(setup: Setup) -> io::Result<()> {
    let mut app = begin(setup)?;
    for command in Commands::from_standard_input()? {
        match command? {
            Command::TakeScreenshot(name) if app.is_off => {
                save_screenshot(&app.setup, &name, &app.canvas)?;
            }
            _ if app.is_off => break,
            Command::Press(key) => app.press_in_script(key)?,
            Command::Hold(key, duration) => {
                app.press_in_script(key)?;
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

/// What is known at the start on the handheld too.
fn begin(setup: Setup) -> io::Result<App> {
    let mut app = App::new(setup, channel());
    for event in [
        Event::Battery(app.setup.battery),
        Event::Signal(app.setup.signal),
        Event::Light(Some(LIGHT)),
    ] {
        app.event(event, &mut NoScreen)?;
    }
    app.look_at_drive()?;
    app.bluetooth.look();
    app.settle()?;
    Ok(app)
}

fn controllers(status: &Status) -> impl Iterator<Item = Address> {
    let devices = status.connected();
    let devices = devices.filter(|device| device.kind == Kind::Controller);
    devices.map(|device| device.address)
}

impl App {
    fn press_in_script(&mut self, key: Key) -> io::Result<()> {
        self.press(key, &mut NoScreen)?;
        if let Some(level) = turned(key) {
            self.note_level(level);
        }
        Ok(())
    }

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
                    Message::Event(event) => {
                        self.seat(&event);
                        self.event(event, &mut NoScreen)?;
                    }
                    Message::Cover(art, picture) => self.deliver_cover(&art, picture),
                    #[cfg(target_os = "linux")]
                    Message::Button(..)
                    | Message::Picture(..)
                    | Message::Level(..)
                    | Message::GamesChanged
                    | Message::SplashEnded => {}
                }
            }
            if is_done && self.are_all_done() {
                if !self.menus.is_setting_up() {
                    return Ok(());
                }
                self.look_at_drive()?;
            }
            thread::sleep(GLANCE);
        }
    }

    /// On the handheld a thread does this all the time.
    fn look_at_drive(&mut self) -> io::Result<()> {
        let tool = DriveTool(self.setup.games_tool.clone());
        let state = tool.state(&self.setup.drive);
        if state == DriveState::Here {
            self.event(Event::Format(tool.format()), &mut NoScreen)?;
        }
        self.event(Event::Drive(state), &mut NoScreen)
    }

    fn are_all_done(&self) -> bool {
        self.errands.are_done()
            && self.wifi.is_done()
            && self.bluetooth.is_done()
            && !self.is_checking
    }

    /// There are no controllers here to say that they came, so this goes by what Bluetooth says.
    fn seat(&mut self, event: &Event) {
        let Event::Bluetooth(News::Status(status) | News::Ended(_, _, status)) = event else {
            return;
        };
        let mut seats = lock(&self.seats);
        for device in &status.devices {
            seats.leave(device.address.into());
        }
        for device in controllers(status) {
            seats.sit(device.into());
        }
        let seats = seats.clone();
        self.menus.handle(Event::Seats(seats));
    }

    fn load_pictures(&mut self) {
        for art in self.missing_pictures() {
            let picture = load(&self.setup.drive, &art);
            self.put_picture(art, picture);
        }
    }
}
