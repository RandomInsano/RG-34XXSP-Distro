//! Plays a game from the commands on standard input that the menus have left. Time only passes when a command says so,
//! and always the same number of steps with it.

use std::io::{self, Read};
use std::sync::mpsc::Receiver;
use std::time::Duration;

use super::Message;
use super::game::Game;
use super::session::Left;
use crate::idle::Due;
use crate::key::Action;
use crate::script::{Command, Commands, save_screenshot, turned};
use crate::seats::Player;
use crate::setup::Setup;
use crate::sys::{links, stopping};

/// How long a button is down when a command does not say.
const PRESS: Duration = Duration::from_millis(50);
/// Whatever the emulator says, the pictures of a script come at this rate.
const STEP: Duration = Duration::from_millis(16);

pub(super) fn run(setup: &Setup, game: Game, messages: &Receiver<Message>) -> io::Result<Left> {
    let mut stop = stopping::listen()?;
    stop.set_nonblocking(true)?;
    let mut script = Script {
        game,
        messages,
        now: Duration::ZERO,
    };
    if let Some(level) = setup.battery {
        script.game.take(Message::Battery(level));
    }
    script.game.take(Message::Signal(setup.signal));
    script.pass(STEP);
    for command in Commands::from_standard_input()? {
        let command = command?;
        if stop.read(&mut [0]).is_ok() {
            script.game.take(Message::SwitchOff);
            script.settle()?;
        }
        script.obey(setup, command)?;
        if script.game.is_over() {
            break;
        }
    }
    let left = script.game.left();
    script.game.finish();
    Ok(left)
}

struct Script<'a> {
    game: Game,
    messages: &'a Receiver<Message>,
    now: Duration,
}

impl Script<'_> {
    fn obey(&mut self, setup: &Setup, command: Command) -> io::Result<()> {
        match command {
            Command::Press(key) => return self.obey(setup, Command::Hold(key, PRESS)),
            Command::Hold(key, duration) => {
                self.game
                    .take(Message::Button(Player::One, key, Action::Pressed));
                if let Some(level) = turned(key) {
                    self.game.take(Message::Level(level));
                }
                self.pass(duration);
                self.game
                    .take(Message::Button(Player::One, key, Action::Released));
            }
            Command::Wait(duration) => self.pass(duration),
            Command::Settle => {
                let status = links::look(&setup.bluetooth_state);
                self.game.take(Message::Bluetooth(status));
            }
            Command::TakeScreenshot(name) => save_screenshot(setup, &name, self.game.paint())?,
        }
        self.settle()
    }

    fn pass(&mut self, duration: Duration) {
        let end = self.now.saturating_add(duration);
        while self.now < end {
            self.now = self.now.saturating_add(STEP).min(end);
            self.game.set_time(self.now);
            if self.game.look_after_itself() == Some(Due::Sleep) {
                self.game.fall_asleep();
            }
            if self.game.moves() {
                self.game.step();
            }
        }
    }

    /// Waits until everything is on the card.
    fn settle(&mut self) -> io::Result<()> {
        while self.game.is_keeping() {
            let message = self.messages.recv().map_err(io::Error::other)?;
            self.game.take(message);
        }
        if self.game.is_asleep() {
            self.game.wake();
        }
        Ok(())
    }
}
