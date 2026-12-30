//! Sound in memory: making it, and fitting an emulator's sound to the sound card.
#![expect(
    clippy::as_conversions,
    reason = "from decimals to whole numbers `as` keeps to the range, which is what is wanted"
)]

use std::f32::consts::TAU;

/// One moment of sound: left and right.
pub type Sample = [i16; 2];

/// A tone of `pitch` waves a second, at a tenth of full loudness, `length` samples long.
pub fn tone(pitch: f32, rate: u32, length: u16) -> impl Iterator<Item = Sample> {
    let step = pitch * TAU / rate as f32;
    (0..length).map(move |i| {
        let level = ((f32::from(i) * step).sin() * 3276.0) as i16;
        [level, level]
    })
}

/// Samples a second that make sense for an emulator.
const SENSIBLE_RATES: std::ops::RangeInclusive<f64> = 4_000.0..=400_000.0;

/// Changes how many samples make a second, by drawing straight lines between them.
#[derive(Debug, Default)]
pub struct Stretcher {
    /// The last sample of the sound before.
    last: Sample,
    /// Where the next sample to make lies, counted in samples from `last`.
    place: f64,
}

impl Stretcher {
    /// Adds `samples` to `output`, made for `to` samples a second instead of `from`.
    pub fn stretch(
        &mut self,
        samples: &[Sample],
        (from, to): (f64, u32),
        output: &mut Vec<Sample>,
    ) {
        let from = if SENSIBLE_RATES.contains(&from) {
            from
        } else {
            f64::from(to)
        };
        let step = from / f64::from(to.max(1));
        let mut before = self.last;
        for sample in samples {
            while self.place < 1.0 {
                output.push(between(before, *sample, self.place));
                self.place += step;
            }
            self.place -= 1.0;
            before = *sample;
        }
        self.last = before;
    }
}

/// How far the speeds of a game and the screen may lie apart for the game to follow the screen. Nobody hears so little.
const NEAR: f64 = 0.01;
/// The most that the sound is stretched or squeezed to keep the same length of it waiting.
const NUDGE: f64 = 0.005;
/// The share of the sound card's room that is kept filled.
const FILLED: f64 = 0.5;
/// With less than this share filled, waiting for the screen could leave a gap in the sound.
pub const ENOUGH: f64 = 0.3;

/// How much faster than usual a game runs when it makes one picture for every refresh of the screen. `None` if that
/// would be noticed, as with a game made for 50 or 75 pictures a second.
#[must_use]
pub fn speed_with_screen(refreshes: f64, pictures: f64) -> Option<f64> {
    let speed = refreshes / pictures;
    ((speed - 1.0).abs() <= NEAR).then_some(speed)
}

/// The rate to take an emulator's sound for, so that it lasts as long as the screen needs. `filled` is the share of the
/// sound card's room that is filled: the clocks of the two never agree quite.
#[must_use]
pub fn steady_rate(rate: f64, speed: f64, filled: f64) -> f64 {
    let nudge = (filled - FILLED) / FILLED.max(1.0 - FILLED);
    rate * speed * (1.0 + nudge.clamp(-1.0, 1.0) * NUDGE)
}

/// How much silence to begin with, so that the usual share of the sound card's `room` is filled.
#[must_use]
pub fn silence_first(room: usize) -> usize {
    (room as f64 * FILLED) as usize
}

fn between(one: Sample, other: Sample, place: f64) -> Sample {
    let side = |one: i16, other: i16| {
        let (one, other) = (f64::from(one), f64::from(other));
        (one + (other - one) * place) as i16
    };
    [side(one[0], other[0]), side(one[1], other[1])]
}

/// The nearest whole number of samples a second. Nonsense becomes 0.
#[must_use]
pub fn whole_rate(rate: f64) -> u32 {
    rate.round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_has_the_pitch_asked_for() {
        let samples: Vec<_> = tone(440.0, 48_000, 48_000).collect();
        let starts = samples
            .windows(2)
            .filter(|pair| pair[0][0] < 0 && pair[1][0] >= 0)
            .count();
        assert!((439..=440).contains(&starts), "{starts}");
    }

    #[test]
    fn a_stretched_tone_keeps_its_pitch_and_has_no_steps() {
        let tone: Vec<_> = tone(441.0, 32_040, 32_040).collect();
        let mut stretcher = Stretcher::default();
        let mut output = Vec::new();
        // In uneven pieces, as emulators do.
        for part in tone.chunks(533) {
            stretcher.stretch(part, (32_040.0, 48_000), &mut output);
        }
        assert!(
            (47_990..=48_010).contains(&output.len()),
            "{}",
            output.len()
        );
        let pairs = output.windows(2);
        let step = pairs.map(|pair| pair[0][0].abs_diff(pair[1][0])).max();
        assert!(step.unwrap() < 250, "{step:?}");
        let crossings = output
            .windows(2)
            .filter(|pair| pair[0][0] < 0 && pair[1][0] >= 0);
        assert!((439..=441).contains(&crossings.count()));
    }

    #[test]
    fn sound_with_a_strange_rate_stays_as_it_is() {
        let mut output = Vec::new();
        let samples = [[5, -5]; 10];
        for rate in [0.0, f64::NAN, 1e300] {
            Stretcher::default().stretch(&samples, (rate, 48_000), &mut output);
        }
        assert_eq!(output.len(), 30);
    }

    #[test]
    fn only_games_about_as_fast_as_the_screen_follow_it() {
        for near in [59.73, 60.0, 60.0988, 60.25] {
            assert!(speed_with_screen(60.0, near).is_some(), "{near}");
        }
        for other in [50.0, 50.27, 75.47, 0.0, -60.0, f64::NAN, f64::INFINITY] {
            assert_eq!(speed_with_screen(60.0, other), None, "{other}");
        }
    }

    #[test]
    fn the_sound_that_waits_settles_in_the_middle() {
        // The clocks of real screens and sound cards differ by less than this 0.1 %, and the sound starts nearly used up or nearly full.
        let (room, turn) = (3360.0, 1.0 / 59.94);
        for start in [0.1, 0.9] {
            let mut stretcher = Stretcher::default();
            let (mut waiting, mut output) = (start * room, Vec::new());
            for _ in 0..3000 {
                waiting -= 48_000.0 * turn;
                let rate = steady_rate(32_040.0, 60.0 / 60.0988, waiting / room);
                output.clear();
                stretcher.stretch(&[[0; 2]; 533], (rate, 48_000), &mut output);
                waiting += output.len() as f64;
            }
            let filled = (waiting - 48_000.0 * turn) / room;
            assert!((ENOUGH + 0.05..0.75).contains(&filled), "{filled}");
        }
    }

    #[test]
    fn a_strange_rate_is_no_rate() {
        assert_eq!(whole_rate(32_040.5), 32_041);
        assert_eq!(whole_rate(-1.0), 0);
        assert_eq!(whole_rate(f64::NAN), 0);
    }
}
