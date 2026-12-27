//! What shows over a running game for a while: the button bar, and the battery when it is almost empty.

use std::time::Duration;

use crate::bluetooth::Status;
use crate::draw::canvas::Canvas;
use crate::draw::colour::{Opacity, SOLID};
use crate::draw::widgets::Gauges;

/// How long the button bar stays, and how long it takes to go.
const BAR_STAYS: Duration = Duration::from_secs(3);
const BAR_FADES: Duration = Duration::from_millis(600);
/// The battery shows from this many percent, once a game, for this long.
const ALMOST_EMPTY: u8 = 5;
const WARNING_STAYS: Duration = Duration::from_secs(8);

/// Times are counted from the start of the program.
#[derive(Debug, Default)]
pub(super) struct Notices {
    bar_since: Duration,
    gauges: Gauges,
    warned_at: Option<Duration>,
}

impl Notices {
    /// The game goes on after a pause.
    pub(super) const fn resume(&mut self, now: Duration) {
        self.bar_since = now;
    }

    /// Pausing shows the battery anyway, so the warning has been seen.
    pub(super) fn pause(&mut self) {
        if self.is_low() {
            self.warned_at = Some(Duration::ZERO);
        }
    }

    pub(super) fn set_battery(&mut self, level: u8, now: Duration) {
        self.gauges.battery = Some(level);
        if self.is_low() && self.warned_at.is_none() {
            self.warned_at = Some(now);
        }
    }

    pub(super) const fn set_signal(&mut self, bars: Option<u8>) {
        self.gauges.signal = bars;
    }

    pub(super) fn set_links(&mut self, status: &Status) {
        self.gauges.is_linked = status.connected().next().is_some();
    }

    pub(super) const fn gauges(&self) -> Gauges {
        self.gauges
    }

    fn is_low(&self) -> bool {
        self.gauges
            .battery
            .is_some_and(|level| level <= ALMOST_EMPTY)
    }

    /// The level to warn about now.
    fn warning(&self, now: Duration) -> Option<u8> {
        let since = now.saturating_sub(self.warned_at?);
        self.gauges.battery.filter(|_| since < WARNING_STAYS)
    }

    fn bar(&self, now: Duration) -> Opacity {
        let fading = now.saturating_sub(self.bar_since).checked_sub(BAR_STAYS);
        let Some(fading) = fading else {
            return SOLID;
        };
        let left = BAR_FADES.saturating_sub(fading).as_millis();
        let share = left.saturating_mul(255).checked_div(BAR_FADES.as_millis());
        share
            .and_then(|share| share.try_into().ok())
            .unwrap_or(SOLID)
    }

    /// Whether anything shows now.
    pub(super) fn show(&self, now: Duration) -> bool {
        self.bar(now) > 0 || self.warning(now).is_some()
    }

    pub(super) fn draw(&self, canvas: &mut Canvas, now: Duration) {
        let bar = self.bar(now);
        if bar > 0 {
            canvas.faded_bottom_bar(&[("MENU", "Pause")], self.gauges, bar);
        } else if let Some(level) = self.warning(now) {
            canvas.battery_notice(level);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(milliseconds: u64) -> Duration {
        Duration::from_millis(milliseconds)
    }

    #[test]
    fn the_bar_goes_after_a_while_and_comes_back_after_a_pause() {
        let mut notices = Notices::default();
        assert_eq!(notices.bar(at(2999)), SOLID);
        assert_eq!(notices.bar(at(3300)), 127);
        assert_eq!(notices.bar(at(3600)), 0);
        assert!(!notices.show(at(3600)));
        notices.resume(at(9000));
        assert!(notices.show(at(12_500)));
    }

    #[test]
    fn an_almost_empty_battery_is_told_once() {
        let mut notices = Notices::default();
        notices.set_battery(6, at(4000));
        assert_eq!(notices.warning(at(4000)), None);
        notices.set_battery(5, at(5000));
        notices.set_battery(4, at(6000));
        assert_eq!(notices.warning(at(12_999)), Some(4));
        assert_eq!(notices.warning(at(13_000)), None);
        notices.set_battery(3, at(20_000));
        assert_eq!(notices.warning(at(20_000)), None);
        let mut notices = Notices::default();
        notices.set_battery(5, at(9000));
        notices.pause();
        assert_eq!(notices.warning(at(9001)), None);
    }
}
