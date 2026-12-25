//! What a cartridge or memory card keeps, as files beside the save states: `VERSION.srm`, and `VERSION.rtc` for a
//! cartridge with a clock.

use std::io;
use std::time::Duration;

use super::keeper::Job;
use super::machine::Machine;
use super::states::Place;
use crate::files;
use crate::sys::emulator::Memory;

/// How often it is looked at: the battery may run out before the game is left.
const LOOK_AGAIN: Duration = Duration::from_secs(10);

/// The memory as it is on the card.
#[derive(Debug, Default)]
pub(super) struct OnCard {
    content: [Vec<u8>; 2],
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
    pub(super) fn load(place: &Place, machine: &mut Machine) -> io::Result<Self> {
        let mut on_card = Self::default();
        for (kind, content) in Memory::ALL.into_iter().zip(&mut on_card.content) {
            let memory = machine.memory(kind);
            if let Some(file) = files::load(&place.memory(ending(kind)))? {
                // Another emulator may have written a longer or shorter one.
                memory
                    .iter_mut()
                    .zip(file)
                    .for_each(|(to, from)| *to = from);
            }
            *content = memory.to_vec();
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
        machine: &mut Machine,
        now: Duration,
    ) -> Vec<Job> {
        self.looked_at = now;
        let mut jobs = Vec::new();
        for (kind, content) in Memory::ALL.into_iter().zip(&mut self.content) {
            let memory = machine.memory(kind);
            if memory != content.as_slice() {
                *content = memory.to_vec();
                jobs.push(Job::Memory(place.memory(ending(kind)), content.clone()));
            }
        }
        jobs
    }
}
