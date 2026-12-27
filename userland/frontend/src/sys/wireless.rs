//! How strong the Wi-Fi network in use is, from the kernel: asking it takes no other program.

use std::fs;

use crate::wifi::read_strength;

/// A signal wavers all the time, so its bars only count at every tenth look.
const LOOKS: u8 = 10;

/// Watches the signal.
#[derive(Clone, Copy, Debug, Default)]
pub struct Strength {
    told: Option<Option<u8>>,
    looks: u8,
}

impl Strength {
    /// Looks at the signal. Gives its bars from 1 to 4, or that there is no network, if there is news.
    pub fn look(&mut self) -> Option<Option<u8>> {
        let text = fs::read_to_string("/proc/net/wireless").unwrap_or_default();
        let bars = read_strength(&text);
        self.looks = self.looks.saturating_add(1);
        let is_same_network = self.told.map(|told| told.is_some()) == Some(bars.is_some());
        if self.told == Some(bars) || (is_same_network && self.looks < LOOKS) {
            return None;
        }
        self.looks = 0;
        self.told = Some(bars);
        Some(bars)
    }
}
