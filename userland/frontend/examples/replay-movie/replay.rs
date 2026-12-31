//! `replay-movie EMULATOR GAME MOVIE FIRST PICTURES MODE`: measures PICTURES from number FIRST on. MOVIE can be `-`.
#![expect(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::as_conversions,
    reason = "a tool for developers, where stopping with a message is right"
)]

use std::collections::BTreeMap;
use std::error::Error;
use std::io;
use std::ops::Range;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use rg_front::draw::canvas::Canvas;
use rg_front::draw::enlarge::Enlarger;
use rg_front::key::Key;
use rg_front::seats::Player;
use rg_front::sound::{ENOUGH, Sample, Stretcher, silence_first, speed_with_screen, steady_rate};
use rg_front::sys::emulator::{self, Emulator, Folders, hold_buttons};
use rg_front::sys::screen::Screen;
use rg_front::sys::sound::Sound;

const RATE: u32 = 48_000;
const BITS: [(u16, Key); 12] = [
    (0x8000, Key::B),
    (0x4000, Key::Y),
    (0x2000, Key::Select),
    (0x1000, Key::Start),
    (0x800, Key::Up),
    (0x400, Key::Down),
    (0x200, Key::Left),
    (0x100, Key::Right),
    (0x80, Key::A),
    (0x40, Key::X),
    (0x20, Key::L1),
    (0x10, Key::R1),
];

pub(crate) fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            println!("FAIL {error}");
            ExitCode::FAILURE
        }
    }
}

fn spread(name: &str, times: &mut [f64]) {
    if times.is_empty() {
        return;
    }
    times.sort_unstable_by(f64::total_cmp);
    let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize];
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    println!(
        "{name:<8} mean {mean:6.2}  usual {:6.2}  99% {:6.2}  99.9% {:6.2}  worst {:6.2} ms",
        at(0.5),
        at(0.99),
        at(0.999),
        at(1.0)
    );
}

/// Where the buttons come from.
enum Presses {
    /// A movie, and where its first picture is.
    Movie(Vec<u8>, usize),
    /// Start and A now and then to get past a title, and from the 900th picture on right, with B now and then.
    Usual,
}

impl Presses {
    fn read(path: &str) -> Result<Self, Box<dyn Error>> {
        if path == "-" {
            return Ok(Self::Usual);
        }
        let movie = std::fs::read(path)?;
        let start = movie.get(28..32).ok_or("this is not a movie")?;
        let start = u32::from_le_bytes(start.try_into()?) as usize;
        Ok(Self::Movie(movie, start))
    }

    /// As in a movie: a bit for each of [`BITS`].
    fn at(&self, picture: usize) -> u16 {
        match self {
            Self::Movie(movie, start) => {
                let place = start + picture * 2;
                let word = movie.get(place..place + 2);
                word.map_or(0, |bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
            }
            Self::Usual if picture >= 900 && picture % 20 < 10 => 0x8100,
            Self::Usual if picture >= 900 => 0x100,
            Self::Usual => match picture % 240 {
                60..66 => 0x1000,
                120..126 => 0x80,
                _ => 0,
            },
        }
    }

    fn hold(&self, picture: usize) {
        let word = self.at(picture);
        let held = BITS.iter().filter(|(bit, _)| word & bit != 0);
        let held: Vec<Key> = held.map(|(_, key)| *key).collect();
        hold_buttons(Player::One, &held, [0; 4]);
    }
}

/// What sets the pace.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Nothing: only the emulator runs, without screen or sound.
    Fast,
    /// The sound card, as for a game with a speed of its own.
    Sound,
    /// The screen, as for most games.
    Screen,
}

#[derive(Default)]
struct Times {
    waiting: Vec<f64>,
    enlarging: Vec<f64>,
    showing: Vec<f64>,
    playing: Vec<f64>,
    turn: Vec<f64>,
    /// Per cent of the sound card's room, not a time.
    filled: Vec<f64>,
}

struct Trial {
    mode: Mode,
    screen: Screen,
    sound: Sound,
    canvas: Canvas,
    enlarger: Enlarger,
    stretcher: Stretcher,
    samples: Vec<Sample>,
    times: Times,
    /// The refresh at which the last picture appeared.
    last: Option<u32>,
    /// How often so many refreshes lay between two pictures.
    distances: BTreeMap<u32, u32>,
    left_out: u32,
    gaps: u32,
}

fn milliseconds(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

impl Trial {
    fn new(mode: Mode) -> Result<Self, Box<dyn Error>> {
        Ok(Self {
            mode,
            screen: Screen::open()?,
            sound: Sound::open(RATE)?,
            canvas: Canvas::default(),
            enlarger: Enlarger::default(),
            stretcher: Stretcher::default(),
            samples: Vec::new(),
            times: Times::default(),
            last: None,
            distances: BTreeMap::new(),
            left_out: 0,
            gaps: 0,
        })
    }

    fn speed(&self, pictures: f64) -> Option<f64> {
        let speed = speed_with_screen(self.screen.refreshes_a_second(), pictures);
        speed.filter(|_| self.mode == Mode::Screen)
    }

    /// As in `src/player/handheld.rs`.
    fn show(&mut self) -> io::Result<()> {
        if !self.screen.is_ready()? {
            self.left_out += 1;
            return Ok(());
        }
        self.note_distance();
        let before = Instant::now();
        let output = emulator::output();
        if let Some(height) = output.pixels.len().checked_div(output.width) {
            self.enlarger.fit((output.width, height), output.shape);
            self.enlarger.draw(&output.pixels, &mut self.canvas);
        }
        drop(output);
        self.times.enlarging.push(milliseconds(before));
        let before = Instant::now();
        self.screen.show(self.canvas.pixels())?;
        self.times.showing.push(milliseconds(before));
        Ok(())
    }

    /// As in `src/player/handheld.rs`.
    fn wait(&mut self) -> io::Result<()> {
        let pictures = emulator::output().pictures_a_second;
        if self.speed(pictures).is_some() && self.sound.filled() >= ENOUGH {
            let before = Instant::now();
            self.screen.wait()?;
            self.times.waiting.push(milliseconds(before));
        }
        Ok(())
    }

    fn note_distance(&mut self) {
        if let Some(now) = self.screen.appeared()
            && let Some(last) = self.last.replace(now)
        {
            *self.distances.entry(now.wrapping_sub(last)).or_default() += 1;
        }
    }

    /// As in `src/player/handheld.rs`.
    fn play(&mut self) -> Result<(), Box<dyn Error>> {
        self.samples.clear();
        let output = emulator::output();
        let mut rate = output.samples_a_second;
        if let Some(speed) = self.speed(output.pictures_a_second) {
            let filled = self.sound.filled();
            if filled <= 0.0 {
                self.gaps += 1;
                let silence = silence_first(self.sound.room());
                self.samples.resize(silence, Sample::default());
            }
            rate = steady_rate(rate, speed, filled);
            self.times.filled.push(filled * 100.0);
        }
        self.stretcher
            .stretch(&output.samples, (rate, RATE), &mut self.samples);
        drop(output);
        let before = Instant::now();
        self.sound.play(&self.samples)?;
        self.times.playing.push(milliseconds(before));
        Ok(())
    }

    fn report(&mut self) {
        let times = &mut self.times;
        spread("wait", &mut times.waiting);
        spread("enlarge", &mut times.enlarging);
        spread("show", &mut times.showing);
        spread("sound", &mut times.playing);
        spread("turn", &mut times.turn);
        spread("filled %", &mut times.filled);
        println!("sound began {} times (once is right)", self.gaps);
        println!("refreshes between pictures: {:?}", self.distances);
        println!("left out {} pictures", self.left_out);
    }
}

fn run(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let [core, game, movie, first, pictures, mode] = arguments else {
        return Err("usage: replay-movie EMULATOR GAME MOVIE FIRST PICTURES MODE".into());
    };
    let mode = match mode.as_str() {
        "fast" => Mode::Fast,
        "sound" => Mode::Sound,
        "screen" => Mode::Screen,
        _ => return Err("the mode is fast, sound or screen".into()),
    };
    let presses = Presses::read(movie)?;
    let (first, pictures): (usize, usize) = (first.parse()?, pictures.parse()?);
    let folder = std::env::temp_dir();
    let folders = Folders::new(&folder, &folder);
    let mut emulator = Emulator::start(Path::new(core), Path::new(game), (folders, &[]))?;
    for picture in 0..first {
        presses.hold(picture);
        drop(emulator.step());
    }
    replay(&mut emulator, mode, &presses, first..first + pictures)
}

fn replay(
    emulator: &mut Emulator,
    mode: Mode,
    presses: &Presses,
    pictures: Range<usize>,
) -> Result<(), Box<dyn Error>> {
    let mut trial = match mode {
        Mode::Fast => None,
        Mode::Sound | Mode::Screen => Some(Trial::new(mode)?),
    };
    let (mut steps, begin) = (Vec::new(), Instant::now());
    for picture in pictures {
        let turn = Instant::now();
        presses.hold(picture);
        emulator.begin_step();
        if let Some(trial) = &mut trial {
            trial.show()?;
            trial.play()?;
        }
        emulator.finish_step();
        steps.push(milliseconds(turn));
        if let Some(trial) = &mut trial {
            trial.wait()?;
            trial.times.turn.push(milliseconds(turn));
        }
    }
    let speed = steps.len() as f64 / begin.elapsed().as_secs_f64();
    println!("{}: {speed:.2} pictures a second", emulator.name);
    spread("work", &mut steps);
    if let Some(trial) = &mut trial {
        trial.report();
    }
    Ok(())
}
