//! Plays the same game with and without the notice, and says how long each picture stayed.
#![expect(
    clippy::arithmetic_side_effects,
    reason = "a tool for developers, where stopping with a message is right"
)]

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use rg_front::sys::nintendo64::{Drawing, Nintendo64, SharedScreen, lock, show_on};
use rg_front::sys::screen::{Overlay, Screen};

use crate::notice::{HEIGHT, WIDTH, below_squares, draw, squares};

const PLACE: (u16, u16) = (80, 310);
/// Often enough to see every picture of the game.
const TICK: Duration = Duration::from_millis(4);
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
    screen: SharedScreen,
    overlay: Overlay,
    /// Drawn beforehand, from invisible to full strength.
    notices: Vec<Vec<[u8; 4]>>,
}

/// `try-overlay GAME FOLDER-FOR-SAVES SECONDS [look|squares]`
pub(crate) fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [game, saves, seconds, rest @ ..] = arguments.as_slice() else {
        eprintln!("usage: try-overlay GAME FOLDER SECONDS [look|squares]");
        return ExitCode::from(64);
    };
    let files = (Path::new(game), Path::new(saves));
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
    (game, saves): (&Path, &Path),
    phases: &[Phase],
    time: Duration,
) -> Result<(), Box<dyn Error>> {
    let screen = Screen::open()?;
    let overlay = Overlay::new(&screen, (WIDTH, HEIGHT))?;
    let screen = Arc::new(Mutex::new(screen));
    show_on(Arc::clone(&screen));
    let notices = (0..=15).map(|step| draw(step * 17)).collect();
    let mut trial = Trial {
        screen,
        overlay,
        notices,
    };
    let mut game = Nintendo64::start(Drawing::Gliden64, game, saves)?;
    game.resume();
    // The game shows a logo first.
    sleep(Duration::from_secs(if phases.len() == 1 { 0 } else { 12 }));
    let outcome = phases
        .iter()
        .try_for_each(|&phase| trial.measure(phase, time));
    game.stop();
    outcome
}

impl Trial {
    fn measure(&mut self, phase: Phase, time: Duration) -> Result<(), Box<dyn Error>> {
        let (start, busy) = (Instant::now(), busy_ticks()?);
        let mut stays = BTreeMap::new();
        let mut last = None;
        let mut step = None;
        let mut slowest = Duration::ZERO;
        while start.elapsed() < time {
            let now = step_at(phase, start.elapsed());
            if step != Some(now) {
                step = Some(now);
                slowest = slowest.max(self.change(now)?);
            }
            let appeared = {
                let mut screen = lock(&self.screen);
                screen.is_ready()?;
                screen.appeared()
            };
            if let (Some(last), Some(now)) = (last, appeared)
                && last != now
            {
                *stays.entry(now.wrapping_sub(last)).or_insert(0_u32) += 1;
            }
            last = appeared;
            sleep(TICK);
        }
        let share = (busy_ticks()? - busy) * 1000 / u64::try_from(start.elapsed().as_millis())?;
        let pictures: u32 = stays.values().sum();
        println!(
            "{phase:?}: {pictures} pictures, refreshes each stayed: {stays:?}; processor {share}% of a core; slowest change {slowest:?}"
        );
        Ok(())
    }

    /// Shows this notice, or none, and gives the time it took.
    fn change(&mut self, step: Option<usize>) -> Result<Duration, Box<dyn Error>> {
        let before = Instant::now();
        let mut screen = lock(&self.screen);
        match step.and_then(|step| self.notices.get(step)) {
            Some(notice) => self.overlay.show(&mut screen, notice, PLACE)?,
            None => self.overlay.hide(&mut screen)?,
        }
        Ok(before.elapsed())
    }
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
