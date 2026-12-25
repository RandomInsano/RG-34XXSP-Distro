//! Sound in memory: making it and, later, fitting an emulator's sound to the sound card.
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
    fn a_strange_rate_is_no_rate() {
        assert_eq!(whole_rate(32_040.5), 32_041);
        assert_eq!(whole_rate(-1.0), 0);
        assert_eq!(whole_rate(f64::NAN), 0);
    }
}
