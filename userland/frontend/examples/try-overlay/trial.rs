//! Plays the same game with and without the notice, and says how long each picture stayed.
#![expect(
    clippy::arithmetic_side_effects,
    reason = "a tool for developers, where stopping with a message is right"
)]

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::thread::sleep;
use std::time::{Duration, Instant};

use rg_front::consoles::NINTENDO_64;
use rg_front::emulator_settings;
use rg_front::sys::emulator::{Emulator, Folders};
use rg_front::sys::screen::{Overlay, Screen};

use crate::notice::{HEIGHT, WIDTH, below_squares, draw, squares};

const PLACE: (u16, u16) = (80, 310);
/// What Mupen64Plus keeps for itself, as in the script `frontend`.
const SYSTEM: &str = "/root/.n64";
const REFRESH: Duration = Duration::from_micros(16_667);

/// What happens to the notice meanwhile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Without,
    Still,
    /// A new picture at every refresh of the screen: more than any notice needs.
    Fading,
    /// Shown or hidden four times a second.
    Blinking,
}

const PHASES: [Phase; 8] = [
    Phase::Without,
    Phase::Still,
    Phase::Fading,
    Phase::Blinking,
    Phase::Without,
    Phase::Still,
    Phase::Fading,
    Phase::Blinking,
];

struct Trial {
    screen: Screen,
    game: Emulator,
    overlay: Overlay,
    /// Drawn beforehand, from invisible to full strength.
    notices: Vec<Vec<[u8; 4]>>,
}

/// `try-overlay EMULATOR GAME FOLDER-FOR-SAVES SECONDS [look|squares]`
pub(crate) fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [emulator, game, saves, seconds, rest @ ..] = arguments.as_slice() else {
        eprintln!("usage: try-overlay EMULATOR GAME FOLDER SECONDS [look|squares]");
        return ExitCode::from(64);
    };
    let files = [emulator, game, saves].map(Path::new);
    let time = Duration::from_secs(seconds.parse().unwrap_or(5));
    let outcome = match rest.first().map(String::as_str) {
        Some("squares") => show_squares(time),
        Some(_) => run(files, &[Phase::Still], time),
        None => run(files, &PHASES, time),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            println!("FAIL: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Without a game: which way to store see-through colours is right?
fn show_squares(time: Duration) -> Result<(), Box<dyn Error>> {
    let mut screen = Screen::open()?;
    let mut overlay = Overlay::new(&screen, (WIDTH, HEIGHT))?;
    screen.show(below_squares(PLACE).pixels())?;
    overlay.show(&mut screen, &squares(), PLACE)?;
    screen.wait()?;
    sleep(time);
    Ok(())
}

fn run(
    [emulator, game, saves]: [&Path; 3],
    phases: &[Phase],
    time: Duration,
) -> Result<(), Box<dyn Error>> {
    let screen = Screen::open()?;
    let overlay = Overlay::new(&screen, (WIDTH, HEIGHT))?;
    let notices = (0..=15).map(|step| draw(step * 17)).collect();
    let folders = Folders::new(Path::new(SYSTEM), saves);
    let mut game = Emulator::start(
        emulator,
        game,
        (folders, emulator_settings::of(NINTENDO_64)),
    )?;
    game.give_chip(Some(screen.descriptor()))?;
    let mut trial = Trial {
        screen,
        game,
        overlay,
        notices,
    };
    // The game shows a logo first.
    let logo = Duration::from_secs(if phases.len() == 1 { 0 } else { 12 });
    let start = Instant::now();
    while start.elapsed() < logo {
        trial.step()?;
    }
    let outcome = phases
        .iter()
        .try_for_each(|&phase| trial.measure(phase, time));
    trial.game.stop();
    outcome
}

impl Trial {
    /// Lets the game go on for one picture, at its speed, and gives the time that it was busy.
    fn step(&mut self) -> Result<Duration, Box<dyn Error>> {
        let before = Instant::now();
        let pictures_a_second = {
            let mut output = self.game.step();
            output.samples.clear();
            output.pictures_a_second
        };
        if self.screen.is_ready()? {
            self.game.show(&mut self.screen)?;
        }
        let busy = before.elapsed();
        let step = Duration::try_from_secs_f64(1.0 / pictures_a_second).unwrap_or(REFRESH);
        sleep(step.saturating_sub(busy));
        Ok(busy)
    }

    fn measure(&mut self, phase: Phase, time: Duration) -> Result<(), Box<dyn Error>> {
        let (start, busy) = (Instant::now(), busy_ticks()?);
        let mut stays = BTreeMap::new();
        let mut last = None;
        let mut step = None;
        let mut slowest = Duration::ZERO;
        let mut steps = Vec::new();
        while start.elapsed() < time {
            let now = step_at(phase, start.elapsed());
            if step != Some(now) {
                step = Some(now);
                slowest = slowest.max(self.change(now)?);
            }
            steps.push(self.step()?);
            let appeared = self.screen.appeared();
            if let (Some(last), Some(now)) = (last, appeared)
                && last != now
            {
                *stays.entry(now.wrapping_sub(last)).or_insert(0_u32) += 1;
            }
            last = appeared;
        }
        let share = (busy_ticks()? - busy) * 1000 / u64::try_from(start.elapsed().as_millis())?;
        let pictures: u32 = stays.values().sum();
        println!(
            "{phase:?}: {pictures} pictures, refreshes each stayed: {stays:?}; {}; processor {share}% of a core; slowest change {slowest:?}",
            describe(steps),
        );
        Ok(())
    }

    /// Shows this notice, or none, and gives the time it took.
    fn change(&mut self, step: Option<usize>) -> Result<Duration, Box<dyn Error>> {
        let before = Instant::now();
        match step.and_then(|step| self.notices.get(step)) {
            Some(notice) => self.overlay.show(&mut self.screen, notice, PLACE)?,
            None => self.overlay.hide(&mut self.screen)?,
        }
        Ok(before.elapsed())
    }
}

/// How long steps took: a game is too slow when they often take longer than a refresh.
fn describe(mut steps: Vec<Duration>) -> String {
    steps.sort();
    let place = |share: usize| steps.get(steps.len() * share / 100).copied();
    let late = steps.iter().filter(|step| **step > REFRESH).count();
    let (usual, slow) = (place(50).unwrap_or_default(), place(95).unwrap_or_default());
    format!(
        "{} steps, usually {usual:?}, one in twenty over {slow:?}, {late} longer than a refresh",
        steps.len()
    )
}

/// Which notice to show this long after the start of a phase.
fn step_at(phase: Phase, time: Duration) -> Option<usize> {
    let refresh = usize::try_from(time.as_micros() / REFRESH.as_micros()).unwrap_or(0);
    match phase {
        Phase::Without => None,
        Phase::Still => Some(15),
        Phase::Fading => Some((refresh % 30).abs_diff(15)),
        Phase::Blinking => (refresh / 15).is_multiple_of(2).then_some(15),
    }
}

/// Hundredths of a second that this program has used the processor, on all cores together.
fn busy_ticks() -> Result<u64, Box<dyn Error>> {
    let stat = std::fs::read_to_string("/proc/self/stat")?;
    // The program's name comes before the bracket and may contain spaces.
    let numbers = stat.rsplit(')').next().unwrap_or_default();
    let used = numbers.split_whitespace().skip(11).take(2);
    used.map(|ticks| Ok(ticks.parse::<u64>()?)).sum()
}
