//! Plays a game on the handheld: its screen, buttons, sound and battery. The sound card sets the pace.

use std::convert::Infallible;
use std::io::{self, Read};
use std::sync::mpsc::{Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use super::Message;
use super::game::Game;
use crate::app::open_screen;
use crate::setup::Setup;
use crate::sound::{Sample, Stretcher};
use crate::sys::buttons::{Buttons, Change};
use crate::sys::screen::Screen;
use crate::sys::sound::Sound;
use crate::sys::{battery, stopping};

const RATE: u32 = 48_000;
/// Between two looks at the battery.
const GLANCE: Duration = Duration::from_secs(2);
/// How long a step takes when the emulator does not say.
const USUAL_STEP: Duration = Duration::from_micros(16_667);

pub(super) fn run(
    setup: &Setup,
    game: Game,
    (sender, messages): (Sender<Message>, &Receiver<Message>),
) -> io::Result<()> {
    let screen = open_screen()?;
    start_watching(setup.battery, sender)?;
    let sound = Sound::open(RATE).map_err(|error| eprintln!("rg-front: no sound: {error}"));
    let mut player = Player {
        game,
        screen,
        pace: Pace {
            sound: sound.ok(),
            stretcher: Stretcher::default(),
            samples: Vec::new(),
            last_step: Instant::now(),
        },
    };
    let start = Instant::now();
    while !player.game.is_over() {
        if player.game.moves() {
            messages
                .try_iter()
                .for_each(|message| player.game.take(message));
        } else {
            // Sleeps until something happens: this thread has a sender itself, so it is never the last.
            player.game.take(messages.recv().map_err(io::Error::other)?);
        }
        player.game.set_time(start.elapsed());
        player.go_on()?;
    }
    player.screen.show(player.game.paint().pixels())?;
    player.game.finish();
    player.screen.wait()
}

struct Player {
    game: Game,
    screen: Screen,
    pace: Pace,
}

impl Player {
    fn go_on(&mut self) -> io::Result<()> {
        if !self.game.moves() {
            return self.screen.show(self.game.paint().pixels());
        }
        self.game.step();
        // When the screen is still busy with the last picture, this one is left out: waiting would hold up the sound.
        if self.screen.is_ready()? {
            self.screen.show(self.game.paint().pixels())?;
        }
        self.pace.keep(&mut self.game);
        Ok(())
    }
}

/// Keeps the game at its speed.
struct Pace {
    sound: Option<Sound>,
    stretcher: Stretcher,
    samples: Vec<Sample>,
    last_step: Instant,
}

impl Pace {
    /// Plays the sound of a step, which takes as long as the sound card needs, or else just waits.
    fn keep(&mut self, game: &mut Game) {
        self.samples.clear();
        let output = game.output();
        let rates = (output.samples_a_second, RATE);
        self.stretcher
            .stretch(&output.samples, rates, &mut self.samples);
        let step = Duration::try_from_secs_f64(1.0 / output.pictures_a_second);
        drop(output);
        let step = step.ok().filter(|step| *step <= GLANCE);
        let is_silent = self.samples.is_empty();
        if let Some(sound) = self.sound.as_mut().filter(|_| !is_silent) {
            if let Err(error) = sound.play(&self.samples) {
                eprintln!("rg-front: sound: {error}");
                self.sound = None;
            }
        } else {
            let taken = self.last_step.elapsed();
            thread::sleep(step.unwrap_or(USUAL_STEP).saturating_sub(taken));
        }
        self.last_step = Instant::now();
    }
}

fn start_watching(fixed_battery: Option<u8>, messages: Sender<Message>) -> io::Result<()> {
    let mut stop = stopping::listen()?;
    let told = messages.clone();
    thread::spawn(move || {
        if stop.read(&mut [0]).is_ok() {
            let _ = told.send(Message::SwitchOff);
        }
    });
    let level = messages.clone();
    thread::spawn(move || {
        let mut last = None;
        loop {
            let now = fixed_battery.or_else(battery::level);
            if now != last
                && let Some(now) = now
                && level.send(Message::Battery(now)).is_err()
            {
                return;
            }
            last = now;
            thread::sleep(GLANCE);
        }
    });
    thread::spawn(move || {
        loop {
            // They may be gone for a moment, and come back.
            let Err(error) = pass_on_buttons(&messages);
            eprintln!("rg-front: buttons: {error}");
            thread::sleep(GLANCE);
        }
    });
    Ok(())
}

/// Passes on what happens to the buttons and sticks, until they are gone.
fn pass_on_buttons(messages: &Sender<Message>) -> io::Result<Infallible> {
    let mut buttons = Buttons::open()?;
    let mut sticks = [0; 4];
    loop {
        buttons.wait()?;
        let before = sticks;
        for change in buttons.changes()? {
            match change {
                Change::Button(key, action) => {
                    let message = Message::Button(key, action);
                    messages.send(message).map_err(io::Error::other)?;
                }
                Change::Stick(place, far) => {
                    if let Some(stick) = sticks.get_mut(place) {
                        *stick = far;
                    }
                }
            }
        }
        if sticks != before {
            let message = Message::Sticks(sticks);
            messages.send(message).map_err(io::Error::other)?;
        }
    }
}
