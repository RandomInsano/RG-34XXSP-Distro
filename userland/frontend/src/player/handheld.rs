//! Plays a game on the handheld: its screen, sound and battery, and the buttons that the menus pass on. The screen sets the pace of a game
//! that is about as fast as it, and the sound card that of others.

use std::io::{self, Read};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use super::game::Game;
use super::link::{Answer, Signal};
use super::session::{Left, Session};
use super::{Error, Message};
use crate::app::early::Notes;
use crate::app::{open_screen, patiently, sleep};
use crate::draw::level::PLACE;
use crate::draw::pixel::Pixel;
use crate::idle::Due;
use crate::key::{Action, Key};
use crate::levels::Level;
use crate::setup::Setup;
use crate::sound::{ENOUGH, Sample, Stretcher, silence_first, speed_with_screen, steady_rate};
use crate::sys::screen::{Overlay, Screen};
use crate::sys::sound::Sound;
use crate::sys::wireless::Strength;
use crate::sys::{backlight, battery, emulator, links, stopping};

const RATE: u32 = 48_000;
/// Between two looks at the battery.
const GLANCE: Duration = Duration::from_secs(2);
/// How long a step takes when the emulator does not say.
const USUAL_STEP: Duration = Duration::from_micros(16_667);

pub(super) fn run(
    setup: &Setup,
    session: Session,
    (sender, messages): (Sender<Message>, &Receiver<Message>),
) -> Result<Left, Error> {
    // Before the emulator, which may have things to say: until now, text shows on the screen.
    let film = Notes::current();
    let screen = film
        .as_ref()
        .map_or_else(open_screen, |_| Screen::open_behind())?;
    let card = Some(screen.descriptor());
    let game = Game::start(setup, session, (sender.clone(), card))?;
    let link = UnixStream::from(io::stdin().as_fd().try_clone_to_owned()?);
    listen(link.try_clone()?, sender.clone());
    let (state, linked) = (setup.bluetooth_state.clone(), sender.clone());
    links::watch(&setup.bluetooth_state, move || {
        linked.send(Message::Bluetooth(links::look(&state))).is_ok()
    });
    start_watching(setup.battery, sender)?;
    let pace = Pace::new(open_sound(), &game, &screen);
    let mut player = Player {
        screen,
        film,
        pace,
        game,
        link,
        owed: Vec::new(),
        is_dark: false,
        above: Above::default(),
    };
    player.play(messages)?;
    player.show()?;
    let left = player.game.left();
    player.game.finish();
    player.screen.wait()?;
    Ok(left)
}

fn open_sound() -> Option<Sound> {
    let sound = Sound::open(RATE);
    sound
        .map_err(|error| eprintln!("rg-front: no sound: {error}"))
        .ok()
}

struct Player {
    game: Game,
    screen: Screen,
    /// The film at the start, which has the screen until the game's first picture.
    film: Option<Notes>,
    pace: Pace,
    /// To the menus.
    link: UnixStream,
    /// What to tell them once this turn is done.
    owed: Vec<Answer>,
    /// The screen rests, and its light is low.
    is_dark: bool,
    /// For the volume and the brightness, over a game that paints its own pictures.
    above: Above,
}

/// A layer above the game's pictures, and what it shows.
#[derive(Default)]
struct Above {
    layer: Option<Overlay>,
    shown: Option<Level>,
    /// It could not be made or shown, so that is not tried again.
    is_broken: bool,
}

impl Player {
    fn play(&mut self, messages: &Receiver<Message>) -> io::Result<()> {
        let start = Instant::now();
        while !self.game.is_over() {
            if self.game.moves() {
                messages.try_iter().for_each(|message| self.take(message));
            } else {
                // Sleeps until something happens: a thread of this program has a sender, so it is never the last.
                self.wait(messages, start)?;
            }
            self.game.set_time(start.elapsed());
            if self.game.look_after_itself() == Some(Due::Sleep) && !battery::is_on_cable() {
                self.game.fall_asleep();
            }
            self.show_above();
            self.go_on()?;
            if self.game.is_asleep() {
                // Dark at once: the last picture may stay for a moment while everything is written.
                self.screen.wait()?;
                sleep();
                self.game.wake();
                self.go_on()?;
            }
            for answer in self.owed.drain(..) {
                // When the menus are gone, that arrives as a message.
                let _ = answer.send(&self.link);
            }
        }
        Ok(())
    }

    /// Sleeps until something happens or a menu has to be painted on its way.
    fn wait(&mut self, messages: &Receiver<Message>, start: Instant) -> io::Result<()> {
        self.game.set_time(start.elapsed());
        let message = match self.game.wait() {
            // The screen sets the pace.
            Some(wait) => match messages.recv_timeout(wait) {
                Err(RecvTimeoutError::Timeout) => None,
                message => Some(message.map_err(io::Error::other)?),
            },
            None => Some(messages.recv().map_err(io::Error::other)?),
        };
        self.game.set_time(start.elapsed());
        if let Some(message) = message {
            self.take(message);
        }
        Ok(())
    }

    fn take(&mut self, message: Message) {
        match message {
            Message::AreYouThere => self.owed.push(Answer::Here),
            Message::Button(_, Key::Menu | Key::Power, Action::Pressed) => {
                self.owed.push(Answer::SawPress)
            }
            Message::Button(..)
            | Message::Sticks(..)
            | Message::Bluetooth(_)
            | Message::Unplugged
            | Message::Battery(_)
            | Message::Signal(_)
            | Message::Level(_)
            | Message::Kept(_)
            | Message::SwitchOff => {}
        }
        self.game.take(message);
    }

    fn show(&mut self) -> io::Result<()> {
        self.screen.show(self.game.paint().pixels())
    }

    /// Shows the game while it moves.
    fn show_game(&mut self) -> io::Result<()> {
        if self.game.paints_itself() {
            self.game.show(&mut self.screen)
        } else {
            self.show()
        }
    }

    /// Ends the film, if there still is one. Its last picture is there until the game's is.
    fn end_film(&mut self) -> io::Result<()> {
        let Some(film) = self.film.take() else {
            return Ok(());
        };
        film.end()?;
        patiently(|| self.screen.take_over())?;
        if self.game.moves() {
            self.show_game()?;
        } else {
            self.show()?;
        }
        self.screen.wait()?;
        film.take()
    }

    /// Without it the game goes on all the same.
    fn show_above(&mut self) {
        let level = self.game.level_above();
        if level == self.above.shown || self.above.is_broken || self.film.is_some() {
            return;
        }
        self.above.shown = level;
        let picture = level.map(|level| self.game.level_picture(level));
        if let Err(error) = self.above.put(&mut self.screen, picture.as_deref()) {
            eprintln!("rg-front: the layer above the game: {error}");
            self.above.is_broken = true;
        }
    }

    /// The game stands still. The resting screen only changes with the minute.
    fn show_still(&mut self) -> io::Result<()> {
        if self.is_dark && self.game.is_dark() {
            return Ok(());
        }
        self.show()?;
        let is_dark = self.game.is_dark();
        if is_dark != self.is_dark {
            self.is_dark = is_dark;
            let result = if is_dark {
                backlight::dim()
            } else {
                backlight::restore()
            };
            // Without it, all still works.
            result.unwrap_or_else(|error| eprintln!("rg-front: the light: {error}"));
        }
        Ok(())
    }

    fn go_on(&mut self) -> io::Result<()> {
        if !self.game.moves() {
            self.end_film()?;
            return self.show_still();
        }
        // The next picture is made on another core while the last one is painted and its sound is played.
        self.game.begin_step();
        if self.game.can_be_seen() {
            self.end_film()?;
            // When the screen is still busy with the last picture, this one is left out: waiting would hold up the sound.
            if self.screen.is_ready()? {
                self.show_game()?;
            }
        }
        self.pace.keep();
        self.game.finish_step();
        if self.pace.has_time() {
            self.screen.wait()?;
        }
        Ok(())
    }
}

impl Above {
    fn put(&mut self, screen: &mut Screen, picture: Option<&[Pixel]>) -> io::Result<()> {
        let number = |place: i32| u16::try_from(place).map_err(io::Error::other);
        let layer = match &mut self.layer {
            Some(layer) => layer,
            None => {
                let size = (number(PLACE.w)?, number(PLACE.h)?);
                self.layer.insert(Overlay::new(screen, size)?)
            }
        };
        match picture {
            Some(picture) => layer.show(screen, picture, (number(PLACE.x)?, number(PLACE.y)?)),
            None => layer.hide(screen),
        }
    }
}

/// Keeps the game at its speed.
struct Pace {
    sound: Option<Sound>,
    /// How many pictures the screen shows a second. 0 if the game does not follow it.
    refreshes: f64,
    stretcher: Stretcher,
    samples: Vec<Sample>,
    last_step: Instant,
}

impl Pace {
    fn new(sound: Option<Sound>, game: &Game, screen: &Screen) -> Self {
        // When the graphics chip draws, a picture can reach the screen a refresh late, and waiting for it would slow the
        // game.
        let refreshes = if game.paints_itself() {
            0.0
        } else {
            screen.refreshes_a_second()
        };
        Self {
            sound,
            refreshes,
            stretcher: Stretcher::default(),
            samples: Vec::new(),
            last_step: Instant::now(),
        }
    }

    /// Whether the game follows the screen, and enough sound waits to go on while the screen is busy. A game that is too
    /// slow for the screen runs out of it, and then leaves out pictures in place of sound.
    fn has_time(&self) -> bool {
        let pictures = emulator::output().pictures_a_second;
        let is_near = speed_with_screen(self.refreshes, pictures).is_some();
        let sound = self.sound.as_ref().filter(|_| is_near);
        sound.is_some_and(|sound| sound.filled() >= ENOUGH)
    }

    /// Whether some sound waits, but not enough. A step that made none does not sleep then: the Nintendo 64 makes its sound
    /// in pieces longer than a step, and must catch up before the last one ends.
    fn is_behind(&self) -> bool {
        let sound = self.sound.as_ref();
        sound.is_some_and(|sound| (f64::MIN_POSITIVE..ENOUGH).contains(&sound.filled()))
    }

    /// Plays the sound of a step. Unless the game follows the screen, that takes as long as the sound card needs. Without
    /// sound this just waits.
    fn keep(&mut self) {
        self.samples.clear();
        let output = emulator::output();
        let mut rate = output.samples_a_second;
        let speed = speed_with_screen(self.refreshes, output.pictures_a_second);
        let sound = self.sound.as_ref().filter(|_| !output.samples.is_empty());
        if let (Some(speed), Some(sound)) = (speed, sound) {
            let filled = sound.filled();
            if filled <= 0.0 {
                // The start, or a gap: silence first, so that some sound waits from now on.
                self.samples
                    .resize(silence_first(sound.room()), Sample::default());
            }
            rate = steady_rate(rate, speed, filled);
        }
        let rates = (rate, RATE);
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
        } else if !self.is_behind() {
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
    thread::spawn(move || {
        let mut last = None;
        let mut strength = Strength::default();
        loop {
            if let Some(bars) = strength.look()
                && messages.send(Message::Signal(bars)).is_err()
            {
                return;
            }
            let now = fixed_battery.or_else(battery::level);
            if now != last
                && let Some(now) = now
                && messages.send(Message::Battery(now)).is_err()
            {
                return;
            }
            last = now;
            thread::sleep(GLANCE);
        }
    });
    Ok(())
}

/// Brings what the menus say to the game's loop.
fn listen(link: UnixStream, messages: Sender<Message>) {
    thread::spawn(move || {
        loop {
            let message = match Signal::receive(&link) {
                Ok(Signal::Button(player, key, action)) => Message::Button(player, key, action),
                Ok(Signal::Sticks(player, sticks)) => Message::Sticks(player, sticks),
                Ok(Signal::Level(level)) => Message::Level(level),
                Ok(Signal::Unplugged) => Message::Unplugged,
                Ok(Signal::AreYouThere) => Message::AreYouThere,
                // Without the menus there are no buttons any more, so save and leave.
                Err(_) => Message::SwitchOff,
            };
            let is_last = matches!(message, Message::SwitchOff);
            if messages.send(message).is_err() || is_last {
                return;
            }
        }
    });
}
