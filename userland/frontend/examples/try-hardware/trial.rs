//! The trials, one after the other. Each says what it found on standard output.
#![expect(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "a tool for developers, where stopping with a message is right"
)]

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use rg_front::draw::pixel::Pixel;
use rg_front::draw::{SCREEN_HEIGHT, SCREEN_WIDTH};
use rg_front::key::Key;
use rg_front::sound::{tone, whole_rate};
use rg_front::sys::buttons::{Action, Buttons, Change};
use rg_front::sys::emulator::{Emulator, Folders};
use rg_front::sys::screen::Screen;
use rg_front::sys::sound::Sound;

use crate::game;

type Outcome = Result<String, Box<dyn Error>>;

const BLACK: Pixel = [0, 0, 0, 0];
const WHITE: Pixel = [255, 255, 255, 0];
const GREY: Pixel = [70, 70, 70, 0];
const GREEN: Pixel = [60, 160, 40, 0];
const YELLOW: Pixel = [40, 210, 250, 0];

const PICTURES: usize = 300;
const RATE: u32 = 48_000;

/// Where each button is drawn: about where it is on the handheld.
const PLACES: [(Key, usize, usize); 17] = [
    (Key::L2, 60, 30),
    (Key::L1, 160, 30),
    (Key::R1, 500, 30),
    (Key::R2, 600, 30),
    (Key::Up, 130, 120),
    (Key::Left, 60, 190),
    (Key::Right, 200, 190),
    (Key::Down, 130, 260),
    (Key::X, 530, 120),
    (Key::Y, 460, 190),
    (Key::A, 600, 190),
    (Key::B, 530, 260),
    (Key::Menu, 330, 190),
    (Key::Select, 280, 380),
    (Key::Start, 380, 380),
    (Key::L3, 160, 380),
    (Key::R3, 500, 380),
];

struct Canvas(Vec<Pixel>);

impl Canvas {
    fn new() -> Self {
        Self(vec![BLACK; SCREEN_WIDTH * SCREEN_HEIGHT])
    }

    fn fill(&mut self, (x, y): (usize, usize), (w, h): (usize, usize), pixel: Pixel) {
        for row in self.0.chunks_mut(SCREEN_WIDTH).skip(y).take(h) {
            row[x..x + w].fill(pixel);
        }
    }
}

/// `try-hardware EMULATOR [SECONDS TO TRY THE BUTTONS]`
pub(crate) fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let Some(emulator) = arguments.next() else {
        eprintln!("usage: try-hardware EMULATOR.so [SECONDS]");
        return ExitCode::from(64);
    };
    let seconds = arguments.next().and_then(|text| text.parse().ok());
    let mut screen = match Screen::open() {
        Ok(screen) => screen,
        Err(error) => {
            println!("FAIL screen: {error}");
            return ExitCode::FAILURE;
        }
    };
    let outcomes = [
        report("screen", try_screen(&mut screen)),
        report("sound", try_sound()),
        report("emulator", try_emulator(&mut screen, Path::new(&emulator))),
        report("buttons", try_buttons(&mut screen, seconds.unwrap_or(60))),
    ];
    if outcomes.contains(&Outcomes::Failed) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[derive(PartialEq, Eq)]
enum Outcomes {
    Worked,
    Failed,
}

fn report(name: &str, outcome: Outcome) -> Outcomes {
    match outcome {
        Ok(found) => {
            println!("ok   {name}: {found}");
            Outcomes::Worked
        }
        Err(error) => {
            println!("FAIL {name}: {error}");
            Outcomes::Failed
        }
    }
}

/// Eight colours, with a white line all around that shows whether an edge is missing, and a moving bar.
fn try_screen(screen: &mut Screen) -> Outcome {
    let mut canvas = Canvas::new();
    let mut showing = Vec::with_capacity(PICTURES);
    let start = Instant::now();
    for i in 0..PICTURES {
        colours(&mut canvas, i * 2);
        screen.wait()?;
        let before = Instant::now();
        screen.show(&canvas.0)?;
        showing.push(before.elapsed());
    }
    screen.wait()?;
    let each = start.elapsed() / u32::try_from(PICTURES)?;
    Ok(format!(
        "{PICTURES} pictures, one every {each:?}; giving one to the screen took {}",
        spread(showing)
    ))
}

fn colours(canvas: &mut Canvas, bar: usize) {
    canvas.fill((0, 0), (SCREEN_WIDTH, SCREEN_HEIGHT), WHITE);
    for i in 0..8_u8 {
        let on = |bit: u8| if i >> bit & 1 == 0 { 0 } else { 255 };
        let x = 1 + usize::from(i) * 90;
        let w = if i == 7 { 88 } else { 90 };
        canvas.fill((x, 1), (w, SCREEN_HEIGHT - 2), [on(0), on(1), on(2), 0]);
    }
    canvas.fill((bar, 220), (20, 40), GREY);
}

fn spread(mut times: Vec<Duration>) -> String {
    times.sort();
    let middle = times[times.len() / 2];
    format!("{middle:?}, at worst {:?}", times[times.len() - 1])
}

fn try_sound() -> Outcome {
    let mut sound = Sound::open(RATE)?;
    let samples: Vec<_> = tone(440.0, RATE, 48_000).collect();
    let start = Instant::now();
    sound.play(&samples)?;
    sound.finish()?;
    Ok(format!("one second of tone took {:?}", start.elapsed()))
}

fn try_emulator(screen: &mut Screen, path: &Path) -> Outcome {
    let file = std::env::temp_dir().join("try-hardware.nes");
    std::fs::write(&file, game::cartridge())?;
    let mut emulator = Emulator::start(
        path,
        &file,
        (
            Folders::new(&std::env::temp_dir(), &std::env::temp_dir()),
            &[],
        ),
    )?;
    let (pictures, samples) = {
        let output = rg_front::sys::emulator::output();
        (output.pictures_a_second, output.samples_a_second)
    };
    let mut sound = Sound::open(whole_rate(samples))?;
    let start = Instant::now();
    let thinking = play(&mut emulator, screen, &mut sound)?;
    let took = start.elapsed();
    Ok(format!(
        "{} made {PICTURES} red pictures with sound in {took:?}; one took it {}; it says {pictures} pictures and {samples} samples a second",
        emulator.name,
        spread(thinking),
    ))
}

/// Gives the time the emulator took for each picture.
fn play(
    emulator: &mut Emulator,
    screen: &mut Screen,
    sound: &mut Sound,
) -> Result<Vec<Duration>, Box<dyn Error>> {
    let mut canvas = Canvas::new();
    let mut thinking = Vec::with_capacity(PICTURES);
    let mut heard = 0;
    for _ in 0..PICTURES {
        let before = Instant::now();
        let mut output = emulator.step();
        thinking.push(before.elapsed());
        enlarge(&output.pixels, output.width, &mut canvas);
        heard += output.samples.iter().filter(|[left, _]| *left != 0).count();
        sound.play(&output.samples)?;
        output.samples.clear();
        drop(output);
        screen.show(&canvas.0)?;
    }
    let middle = canvas.0[SCREEN_WIDTH * SCREEN_HEIGHT / 2 + SCREEN_WIDTH / 2];
    check_red(middle, heard)?;
    Ok(thinking)
}

fn check_red(middle: Pixel, heard: usize) -> Result<(), String> {
    let [blue, green, red, _] = middle;
    if red < 100 || blue > 100 || green > 100 || heard == 0 {
        return Err(format!(
            "not a red picture with sound: {middle:?}, {heard} samples"
        ));
    }
    Ok(())
}

/// Twice the size, in the middle.
fn enlarge(pixels: &[Pixel], width: usize, canvas: &mut Canvas) {
    if width == 0 || width * 2 > SCREEN_WIDTH {
        return;
    }
    let left = (SCREEN_WIDTH - width * 2) / 2;
    let rows = pixels.chunks_exact(width).flat_map(|row| [row, row]);
    for (row, place) in rows.zip(canvas.0.chunks_mut(SCREEN_WIDTH)) {
        for (pixel, pair) in row.iter().zip(place[left..].chunks_mut(2)) {
            pair.fill(*pixel);
        }
    }
}

/// Grey: not pressed yet. Yellow: held. Green: was pressed.
fn try_buttons(screen: &mut Screen, seconds: u64) -> Outcome {
    let mut buttons = Buttons::open()?;
    let mut canvas = Canvas::new();
    let mut missing: Vec<Key> = PLACES.iter().map(|(key, _, _)| *key).collect();
    for (_, x, y) in PLACES {
        canvas.fill((x, y), (60, 60), GREY);
    }
    let end = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < end && !missing.is_empty() {
        for change in buttons.changes()? {
            let Change::Button(key, action) = change else {
                println!("     {change:?}");
                continue;
            };
            println!("     {key:?} {action:?}");
            let is_down = action == Action::Pressed;
            let pixel = if is_down { YELLOW } else { GREEN };
            for (_, x, y) in PLACES.iter().filter(|(place, _, _)| *place == key) {
                canvas.fill((*x, *y), (60, 60), pixel);
            }
            missing.retain(|other| *other != key || is_down);
        }
        screen.show(&canvas.0)?;
    }
    if missing.is_empty() {
        Ok("all 17 were pressed and let go".into())
    } else {
        Err(format!("never pressed: {missing:?}").into())
    }
}
