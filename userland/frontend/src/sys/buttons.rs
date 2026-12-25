//! The handheld's buttons and sticks, from the kernel's input events.

use std::io;

use evdev::{AbsoluteAxisCode, Device, EventSummary, KeyCode};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::retry_on_intr;

pub use crate::key::Action;
use crate::key::Key;

/// What the kernel calls each button. Its letters stand for places on another gamepad: A is on the right here.
const CODES: [(KeyCode, Key); 18] = [
    (KeyCode::BTN_DPAD_UP, Key::Up),
    (KeyCode::BTN_DPAD_DOWN, Key::Down),
    (KeyCode::BTN_DPAD_LEFT, Key::Left),
    (KeyCode::BTN_DPAD_RIGHT, Key::Right),
    (KeyCode::BTN_EAST, Key::A),
    (KeyCode::BTN_SOUTH, Key::B),
    (KeyCode::BTN_NORTH, Key::X),
    (KeyCode::BTN_WEST, Key::Y),
    (KeyCode::BTN_TL, Key::L1),
    (KeyCode::BTN_TR, Key::R1),
    (KeyCode::BTN_TL2, Key::L2),
    (KeyCode::BTN_TR2, Key::R2),
    (KeyCode::BTN_SELECT, Key::Select),
    (KeyCode::BTN_START, Key::Start),
    (KeyCode::BTN_MODE, Key::Menu),
    (KeyCode::BTN_THUMBL, Key::L3),
    (KeyCode::BTN_THUMBR, Key::R3),
    (KeyCode::KEY_POWER, Key::Power),
];

/// The sticks: left across and down, then right.
const AXES: [AbsoluteAxisCode; 4] = [
    AbsoluteAxisCode::ABS_X,
    AbsoluteAxisCode::ABS_Y,
    AbsoluteAxisCode::ABS_RX,
    AbsoluteAxisCode::ABS_RY,
];

/// A stick this close to the middle has not been touched, of [`i16::MAX`].
const DEAD_ZONE: i16 = 4000;

/// What happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// To a button.
    Button(Key, Action),
    /// To a stick: which direction, as in `AXES`, and how far it is now.
    Stick(usize, i16),
}

/// The buttons and sticks, for as long as this value lives. Other programs still see them too, but not the power button.
#[derive(Debug)]
pub struct Buttons {
    device: Device,
    /// The lowest and highest number of each direction of the sticks.
    ranges: [(i32, i32); 4],
    /// While this is open, the power button does nothing else, such as switching off.
    power: Option<Device>,
}

impl Buttons {
    /// Finds the buttons.
    ///
    /// # Errors
    ///
    /// When there is no gamepad.
    pub fn open() -> io::Result<Self> {
        let (_, device) = evdev::enumerate()
            .find(|(_, device)| {
                device
                    .supported_keys()
                    .is_some_and(|keys| keys.contains(KeyCode::BTN_SOUTH))
            })
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "there are no buttons"))?;
        device.set_nonblocking(true)?;
        let ranges = ranges(&device);
        let power = power_button();
        Ok(Self {
            device,
            ranges,
            power,
        })
    }

    /// Sleeps until something happens to them.
    ///
    /// # Errors
    ///
    /// When the buttons are gone.
    pub fn wait(&self) -> io::Result<()> {
        let devices = [Some(&self.device), self.power.as_ref()].into_iter();
        let devices = devices
            .flatten()
            .map(|device| PollFd::new(device, PollFlags::IN));
        let mut devices: Vec<_> = devices.collect();
        retry_on_intr(|| poll(&mut devices, None))?;
        Ok(())
    }

    /// What happened since the last call, oldest first. Does not wait.
    ///
    /// # Errors
    ///
    /// When the buttons are gone.
    pub fn changes(&mut self) -> io::Result<Vec<Change>> {
        let mut changes = Vec::new();
        for device in [Some(&mut self.device), self.power.as_mut()]
            .into_iter()
            .flatten()
        {
            match device.fetch_events() {
                Ok(events) => {
                    changes.extend(
                        events.filter_map(|event| change(event.destructure(), self.ranges)),
                    );
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(error),
            }
        }
        Ok(changes)
    }
}

/// Takes the power button for this program alone. If that fails, the system goes on switching off with it.
fn power_button() -> Option<Device> {
    let (_, mut device) = evdev::enumerate().find(|(_, device)| {
        let keys = device.supported_keys();
        keys.is_some_and(|keys| {
            keys.contains(KeyCode::KEY_POWER) && !keys.contains(KeyCode::BTN_SOUTH)
        })
    })?;
    let result = device.set_nonblocking(true).and_then(|()| device.grab());
    result
        .map_err(|error| eprintln!("rg-front: the power button: {error}"))
        .ok()?;
    Some(device)
}

fn ranges(device: &Device) -> [(i32, i32); 4] {
    let mut ranges = [(0, 0); 4];
    // Without sticks they stay in the middle.
    for (axis, info) in device.get_absinfo().into_iter().flatten() {
        if let Some(place) = AXES.iter().position(|known| *known == axis)
            && let Some(range) = ranges.get_mut(place)
        {
            *range = (info.minimum(), info.maximum());
        }
    }
    ranges
}

fn change(event: EventSummary, ranges: [(i32, i32); 4]) -> Option<Change> {
    if let EventSummary::AbsoluteAxis(_, axis, value) = event {
        let place = AXES.iter().position(|known| *known == axis)?;
        return Some(Change::Stick(place, scaled(value, *ranges.get(place)?)));
    }
    let EventSummary::Key(_, code, value) = event else {
        return None;
    };
    let (_, key) = CODES.iter().find(|(known, _)| *known == code)?;
    match value {
        0 => Some(Change::Button(*key, Action::Released)),
        1 => Some(Change::Button(*key, Action::Pressed)),
        _ => None, // the kernel repeating a held button
    }
}

/// How far a stick is from the middle, as games expect it: up to [`i16::MAX`] both ways.
fn scaled(value: i32, (low, high): (i32, i32)) -> i16 {
    let (value, low, high) = (i64::from(value), i64::from(low), i64::from(high));
    let width = high.saturating_sub(low);
    let from_middle = value
        .saturating_mul(2)
        .saturating_sub(low.saturating_add(high));
    let far = from_middle.saturating_mul(i16::MAX.into());
    let far = far.checked_div(width).unwrap_or_default();
    let most = i64::from(i16::MAX);
    let far = i16::try_from(far.clamp(most.saturating_neg(), most)).unwrap_or_default();
    if far.saturating_abs() < DEAD_ZONE {
        0
    } else {
        far
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use evdev::{EventType, InputEvent};

    const RANGES: [(i32, i32); 4] = [(-1800, 1800); 4];

    fn change_for(code: KeyCode, value: i32) -> Option<Change> {
        let event = InputEvent::new(EventType::KEY.0, code.0, value);
        change(event.destructure(), RANGES)
    }

    #[test]
    fn the_button_on_the_right_is_a() {
        let pressed = change_for(KeyCode::BTN_EAST, 1);
        assert_eq!(pressed, Some(Change::Button(Key::A, Action::Pressed)));
        let released = change_for(KeyCode::BTN_EAST, 0);
        assert_eq!(released, Some(Change::Button(Key::A, Action::Released)));
    }

    #[test]
    fn repeats_and_other_keys_are_ignored() {
        assert_eq!(change_for(KeyCode::BTN_EAST, 2), None);
        assert_eq!(change_for(KeyCode::KEY_VOLUMEUP, 1), None);
    }

    #[test]
    fn a_stick_goes_all_the_way_and_rests_in_the_middle() {
        let event = InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RY.0, 1800);
        let moved = change(event.destructure(), RANGES);
        assert_eq!(moved, Some(Change::Stick(3, i16::MAX)));
        assert_eq!(scaled(-5000, (-1800, 1800)), -i16::MAX);
        assert_eq!(scaled(0, (0, 4095)), -i16::MAX);
        assert_eq!(scaled(2100, (0, 4095)), 0);
        assert_eq!(scaled(5, (0, 0)), 0);
    }
}
