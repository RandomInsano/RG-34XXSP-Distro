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
    fn a_strange_rate_is_no_rate() {
        assert_eq!(whole_rate(32_040.5), 32_041);
        assert_eq!(whole_rate(-1.0), 0);
        assert_eq!(whole_rate(f64::NAN), 0);
    }
}
