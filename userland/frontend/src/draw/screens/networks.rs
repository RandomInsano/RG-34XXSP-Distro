//! The Wi-Fi networks, or in their place why there are none.

use std::time::Duration;

use super::super::area::Area;
use super::super::colour::{BACKGROUND, DIM, LIT, TAKEN, WARNING, tint};
use super::super::marks::Fan;
use super::super::motion::{Curve, Highlight, Part, SLOW_STEP, Topic};
use super::super::pixel::Pixel;
use super::super::text::Style;
use super::super::widgets::{MARGIN, PADDING, ROW_GAP, Value, WEAK};
use super::list::EDGE;
use super::{MAIN, Tools, WIDTH, rise};
use crate::menu::view::{NetworkRow, NetworkState, NetworksShown, NetworksView, Signal};

const ROW_HEIGHT: i32 = 50;
const FAN: i32 = 28;
const LOCK: i32 = 14;
const GAP: i32 = 12;

/// The large signal in place of the list, and the text below it.
const LARGE: i32 = 84;
const TEXT_BELOW: i32 = 14 + 12;
/// Not the place of a network.
const STATUS: usize = usize::MAX;

/// The list, or what is in its place, comes in.
const STATUS_COMES: Duration = Duration::from_millis(260);
const ROW_COMES: Duration = Duration::from_millis(240);
const NEXT_ROW: Duration = Duration::from_millis(35);
/// How far below its place a row comes from.
const BELOW: f32 = 14.0;

/// A signal sweeps from its lowest part to its highest while something goes on.
const SWEEP: Duration = Duration::from_millis(1300);
const NEXT_PART: Duration = Duration::from_millis(150);
/// Then its parts settle, one after another.
const SETTLES: Duration = Duration::from_millis(220);
const NEXT_SETTLES: Duration = Duration::from_millis(60);

/// What a signal shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Strength {
    Bars(u8),
    /// It sweeps.
    Unknown,
}

/// How well a part of a sweeping signal can be seen, this part of a sweep after its start.
fn sweep(far: f32) -> f32 {
    let far = Curve::Both.at(far);
    let lit = if far < 0.25 {
        far / 0.25
    } else {
        ((0.7 - far) / 0.45).max(0.0)
    };
    WEAK + (1.0 - WEAK) * lit
}

impl Tools<'_> {
    pub(super) fn networks(&mut self, view: &NetworksView) {
        let name = match view.shown {
            NetworksShown::All => "all",
            NetworksShown::Looking => "looking",
            NetworksShown::Off => "off",
            NetworksShown::Missing => "missing",
        };
        let fresh = self.motion.fresh(Topic::Networks, ("", name), STATUS_COMES);
        let (text, colour, strength) = match view.shown {
            NetworksShown::All => return self.network_list(view),
            NetworksShown::Looking => ("Looking for networks", LIT, Strength::Unknown),
            NetworksShown::Off => ("Wi-Fi is off", TAKEN, Strength::Bars(0)),
            NetworksShown::Missing => (
                "Wi-Fi isn’t answering. Restarting may help.",
                TAKEN,
                Strength::Bars(0),
            ),
        };
        let y = MAIN.y + (MAIN.h - LARGE - TEXT_BELOW - 12) / 2;
        let parts = self.fan_parts(STATUS, strength);
        let fan = Fan {
            at: ((MAIN.w - LARGE) / 2, y),
            size: LARGE,
            parts,
        };
        self.canvas.fan(&fan, tint(BACKGROUND, colour, fresh));
        let style = Style::regular(20, tint(BACKGROUND, DIM, fresh));
        let x = (MAIN.w - self.canvas.text_width(style, text)) / 2;
        self.canvas.text((x, y + LARGE + TEXT_BELOW), style, text);
    }

    fn network_list(&mut self, view: &NetworksView) {
        let area = Area::new(MARGIN, MAIN.y - EDGE, WIDTH, MAIN.h + EDGE).wider(PADDING);
        let sizes = (0..view.rows.len()).map(|place| {
            let gap = if place == 0 { 0 } else { ROW_GAP };
            (gap, ROW_HEIGHT)
        });
        let list = self.list(area, sizes, view.focus);
        let highlight = self.highlight(Part::Rows, (&list, view.rows.len()), view.focus);
        let since = self.motion.changed(Topic::Networks);
        for (place, item) in list.seen() {
            let Some(row) = view.rows.get(place) else {
                continue;
            };
            let start = since.map(|since| since + NEXT_ROW * place as u32);
            let far = start.map_or(1.0, |start| {
                Curve::Swift.at(self.motion.since(start, ROW_COMES))
            });
            let below = ((1.0 - far) * BELOW).round() as i32;
            let aside = self.news_of((place, row), &highlight);
            let item = Area::new(item.x + aside, item.y + below, item.w, item.h);
            if highlight.is_at(place) {
                let cards = std::iter::empty();
                highlight
                    .moved(aside, below)
                    .draw_with(self.canvas, cards, |_| None);
            }
            self.network((place, row), item, &highlight);
            self.cover(item, Some(&far));
        }
        list.fade(self.canvas);
    }

    /// A network that was joined brightens the highlight. One that was not shakes: how far it is to the side.
    fn news_of(&mut self, (place, row): (usize, &NetworkRow), highlight: &Highlight) -> i32 {
        let topic = Topic::Value(place);
        let before = self.motion.changed(topic);
        self.motion.words(topic, (&row.row.label, &row.row.value));
        let since = self.motion.changed(topic);
        match row.state {
            NetworkState::Connected if since != before && highlight.is_at(place) => {
                self.motion.flash();
                0
            }
            NetworkState::Trouble => since.map_or(0, |since| self.motion.shake(since)),
            NetworkState::Connected | NetworkState::Connecting | NetworkState::Other => 0,
        }
    }

    fn network(&mut self, (place, row): (usize, &NetworkRow), area: Area, highlight: &Highlight) {
        let colours = highlight.colours(place);
        let label = if row.state == NetworkState::Connected {
            Style::bold(20, colours.text)
        } else {
            Style::regular(20, colours.text)
        };
        let is_trouble = row.state == NetworkState::Trouble;
        let plain = if is_trouble { WARNING } else { DIM };
        let colour = highlight.ink(place, plain);
        let (name, value) = (&row.row.label, &row.row.value);
        let fresh = self.motion.words(Topic::Value(place), (name, value));
        let value = Value {
            text: value,
            style: Style::regular(20, tint(colours.card, colour, fresh)),
            below: rise(fresh),
        };
        let mut texts = area;
        if let Some(signal) = row.signal {
            texts.w -= LOCK + FAN + 2 * GAP;
            let left = texts.right() - PADDING + GAP;
            let colours = (colour, colours.text);
            self.signal((place, row.state), signal, (left, area.middle()), colours);
        }
        self.canvas.label_and_value(texts, name, label, &value);
    }

    /// The lock and the strength of a network, from this point to the right.
    fn signal(
        &mut self,
        (place, state): (usize, NetworkState),
        signal: Signal,
        (x, middle): (i32, i32),
        (lock, fan): (Pixel, Pixel),
    ) {
        if signal.is_locked {
            self.canvas.lock((x, middle - 9), lock);
        }
        let strength = if state == NetworkState::Connecting {
            Strength::Unknown
        } else {
            Strength::Bars(signal.bars)
        };
        let parts = self.fan_parts(place, strength);
        let at = (x + LOCK + GAP, middle - FAN / 2);
        self.canvas.fan(
            &Fan {
                at,
                size: FAN,
                parts,
            },
            fan,
        );
    }

    /// How well each of a row of parts can be seen while something goes on.
    pub(super) fn sweeping(&mut self, place: usize) -> [f32; 4] {
        self.fan_parts(place, Strength::Unknown)
    }

    /// How well each part of a signal can be seen.
    fn fan_parts(&mut self, place: usize, strength: Strength) -> [f32; 4] {
        let topic = Topic::Fan(place);
        let (name, bars) = match strength {
            Strength::Unknown => ("sweeps", 4),
            Strength::Bars(bars) => ("stands", bars),
        };
        let length = SETTLES + NEXT_SETTLES * 3;
        self.motion.fresh(topic, ("", name), length);
        let start = self.motion.changed(topic);
        let is_sweeping = strength == Strength::Unknown && self.motion.moves();
        if is_sweeping {
            self.motion.wake(SLOW_STEP);
        }
        let now = self.motion.now();
        [0_u8, 1, 2, 3].map(|part| {
            let rest = if part < bars { 1.0 } else { WEAK };
            if is_sweeping {
                let start = start.unwrap_or_default() + NEXT_PART * u32::from(part);
                let passed = now.saturating_sub(start).as_secs_f32();
                return sweep(passed / SWEEP.as_secs_f32() % 1.0);
            }
            let start = start.map(|start| start + NEXT_SETTLES * u32::from(part));
            let far = start.map_or(1.0, |start| self.motion.since(start, SETTLES));
            WEAK + (rest - WEAK) * far
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sweep_starts_and_ends_weak_and_is_strong_between() {
        assert!((sweep(0.0) - WEAK).abs() < 0.01);
        assert!((sweep(1.0) - WEAK).abs() < 0.01);
        let most = (0..100).map(|part| sweep(part as f32 / 100.0));
        assert!(most.fold(0.0, f32::max) > 0.95);
    }
}
