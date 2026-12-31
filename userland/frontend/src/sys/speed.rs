//! The lowest clock of the processor. The system lowers and raises the clock with the work there is (`S20hardware`), but
//! needs some pictures to notice: menus that start moving at the lowest clock would stutter. Games work all the time, and
//! sound waits in reserve while the clock goes up.

use std::fs;

const LOWEST: &str = "/sys/devices/system/cpu/cpufreq/policy0/scaling_min_freq";

/// Who has the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    /// They stand still most of the time, and then move at once.
    Menus,
    /// It works all the time.
    Game,
}

impl Busy {
    /// In kilohertz. The fastest clock with the processor's lowest voltage is 1008 MHz, so the menus cost little more
    /// than at 480 MHz, and draw a picture in about half the time.
    const fn lowest(self) -> &'static str {
        match self {
            Self::Menus => "1008000",
            Self::Game => "480000",
        }
    }
}

/// Sets the lowest clock for it. Without that, all still works.
pub fn keep_up_with(busy: Busy) {
    if let Err(error) = fs::write(LOWEST, busy.lowest()) {
        eprintln!("rg-front: the processor's clock: {error}");
    }
}
