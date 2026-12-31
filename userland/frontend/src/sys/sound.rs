//! The sound card, through ALSA.

use std::fmt;

use alsa::pcm::{Access, Format, HwParams, PCM};
use alsa::{Direction, Error, ValueOr};

use crate::sound::Sample;

/// How much sound waits for the card, in microseconds. More is safer against gaps, less answers a button sooner.
const WAITING: u32 = 70_000;
/// How often the card reports how far it is, in microseconds. Left to itself, it does so 3000 times a second.
const REPORTING: u32 = 5_000;

/// The sound card, for as long as this value lives.
pub struct Sound {
    card: PCM,
    /// How many samples can wait for the card.
    room: usize,
}

impl fmt::Debug for Sound {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Sound").finish_non_exhaustive()
    }
}

impl Sound {
    /// Opens the sound card for `rate` samples a second.
    ///
    /// # Errors
    ///
    /// When there is no sound card, or it cannot do this.
    pub fn open(rate: u32) -> Result<Self, Error> {
        let card = PCM::new("default", Direction::Playback, false)?;
        {
            let wanted = HwParams::any(&card)?;
            wanted.set_access(Access::RWInterleaved)?;
            wanted.set_format(Format::s16())?;
            wanted.set_channels(2)?;
            wanted.set_rate(rate, ValueOr::Nearest)?;
            wanted.set_period_time_near(REPORTING, ValueOr::Nearest)?;
            wanted.set_buffer_time_near(WAITING, ValueOr::Nearest)?;
            card.hw_params(&wanted)?;
        }
        let room = card.hw_params_current()?.get_buffer_size()?;
        let room = usize::try_from(room).unwrap_or_default();
        Ok(Self { card, room })
    }

    /// How many samples can wait for the card.
    #[must_use]
    pub const fn room(&self) -> usize {
        self.room
    }

    /// The share of that room that is filled. Nothing is after a gap in the sound.
    #[must_use]
    pub fn filled(&self) -> f64 {
        let free = self.card.avail_update().ok();
        let free = free.and_then(|free| u32::try_from(free).ok());
        match (free, u32::try_from(self.room)) {
            (Some(free), Ok(room)) if room > 0 => 1.0 - f64::from(free.min(room)) / f64::from(room),
            _ => 0.0,
        }
    }

    /// Plays these samples after the ones before. Waits while the card has enough.
    ///
    /// # Errors
    ///
    /// When the sound card stops working. A gap in the sound is not an error.
    pub fn play(&mut self, mut samples: &[Sample]) -> Result<(), Error> {
        let card = self.card.io_i16()?;
        while !samples.is_empty() {
            match card.writei(samples.as_flattened()) {
                Ok(count) => samples = samples.get(count..).unwrap_or_default(),
                Err(error) => self.card.try_recover(error, true)?,
            }
        }
        Ok(())
    }

    /// Waits until everything has been heard.
    ///
    /// # Errors
    ///
    /// When the sound card stops working.
    pub fn finish(self) -> Result<(), Error> {
        self.card.drain()
    }
}
