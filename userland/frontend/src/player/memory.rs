//! What a cartridge or memory card keeps, as files beside the save states: `VERSION.srm`, and `VERSION.rtc` for a
//! cartridge with a clock.

use std::io;
use std::time::Duration;

use super::keeper::Job;
use super::states::Place;
use crate::files;
use crate::sys::emulator::{Emulator, Memory};

/// How often it is looked at: the battery may run out before the game is left.
const LOOK_AGAIN: Duration = Duration::from_secs(10);

/// The memory as it is on the card.
#[derive(Debug, Default)]
pub(super) struct OnCard {
    content: [Vec<u8>; 2],
    /// What was found last, only to compare: looking happens while the game is played.
    now: Vec<u8>,
    looked_at: Duration,
}

const fn ending(kind: Memory) -> &'static str {
    match kind {
        Memory::Saves => "srm",
        Memory::Clock => "rtc",
    }
}

impl OnCard {
    /// Puts what is on the card into the console.
    pub(super) fn load(place: &Place, emulator: &mut Emulator) -> io::Result<Self> {
        let mut on_card = Self::default();
        for (kind, content) in Memory::ALL.into_iter().zip(&mut on_card.content) {
            if let Some(file) = files::load(&place.memory(ending(kind)))? {
                // Another emulator may have written a longer or shorter one.
                emulator.fill_memory(kind, &file);
            }
            emulator.copy_memory(kind, content);
        }
        Ok(on_card)
    }

    pub(super) fn is_due(&self, now: Duration) -> bool {
        now.saturating_sub(self.looked_at) >= LOOK_AGAIN
    }

    /// What has changed since it was last written.
    pub(super) fn changes(
        &mut self,
        place: &Place,
        emulator: &mut Emulator,
        now: Duration,
    ) -> Vec<Job> {
        self.looked_at = now;
        let mut jobs = Vec::new();
        for (kind, content) in Memory::ALL.into_iter().zip(&mut self.content) {
            emulator.copy_memory(kind, &mut self.now);
            if self.now != *content {
                content.clone_from(&self.now);
                jobs.push(Job::Memory(place.memory(ending(kind)), content.clone()));
            }
        }
        jobs
    }
}
