//! The handheld's buttons and sticks, from the kernel's input events.

use std::io;
use std::os::fd::AsFd;

use evdev::{AbsoluteAxisCode, Device, EventSummary, KeyCode};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::retry_on_intr;

use super::pads::{Pads, is_gamepad, is_wireless};
use crate::key::Key;
pub use crate::key::{Action, Change};
use crate::pad::Axis;

/// What the kernel calls each button. Its letters stand for places on another gamepad: A is on the right here.
const CODES: [(KeyCode, Key); 20] = [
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
    (KeyCode::KEY_VOLUMEUP, Key::VolumeUp),
    (KeyCode::KEY_VOLUMEDOWN, Key::VolumeDown),
];

/// The sticks: left across and down, then right.
const AXES: [AbsoluteAxisCode; 4] = [
    AbsoluteAxisCode::ABS_X,
    AbsoluteAxisCode::ABS_Y,
    AbsoluteAxisCode::ABS_RX,
    AbsoluteAxisCode::ABS_RY,
];

/// The buttons and sticks, for as long as this value lives. Other programs still see them too, but not those at the
/// sides.
#[derive(Debug)]
pub struct Buttons {
    device: Device,
    /// The directions of the sticks. Without sticks they stay in the middle.
    sticks: [Axis; 4],
    /// Power and volume. While these are open, they do nothing else, such as switching off.
    sides: Vec<Device>,
}

impl Buttons {
    /// Finds the buttons.
    ///
    /// # Errors
    ///
    /// When there is no gamepad.
    pub fn open() -> io::Result<Self> {
        let (_, device) = evdev::enumerate()
            .find(|(_, device)| is_gamepad(device) && !is_wireless(device))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "there are no buttons"))?;
        device.set_nonblocking(true)?;
        let sticks = sticks(&device);
        let sides = [KeyCode::KEY_POWER, KeyCode::KEY_VOLUMEUP];
        let sides = sides.into_iter().filter_map(side_button).collect();
        Ok(Self {
            device,
            sticks,
            sides,
        })
    }

    /// Sleeps until something happens to them or to a controller.
    ///
    /// # Errors
    ///
    /// When the buttons are gone.
    pub fn wait(&self, pads: &Pads) -> io::Result<()> {
        let devices = std::iter::once(&self.device).chain(&self.sides);
        let devices = devices.map(AsFd::as_fd).chain(pads.sources());
        let devices = devices.map(|device| PollFd::from_borrowed_fd(device, PollFlags::IN));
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
        for device in std::iter::once(&mut self.device).chain(&mut self.sides) {
            match device.fetch_events() {
                Ok(events) => {
                    changes.extend(
                        events.filter_map(|event| change(event.destructure(), self.sticks)),
                    );
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(error),
            }
        }
        Ok(changes)
    }
}

/// Takes the device with this button for this program alone. If that fails, the system goes on using it by itself.
fn side_button(code: KeyCode) -> Option<Device> {
    let (_, mut device) = evdev::enumerate().find(|(_, device)| {
        let keys = device.supported_keys();
        keys.is_some_and(|keys| keys.contains(code) && !keys.contains(KeyCode::BTN_SOUTH))
    })?;
    let result = device.set_nonblocking(true).and_then(|()| device.grab());
    result
        .map_err(|error| eprintln!("rg-front: {code:?}: {error}"))
        .ok()?;
    Some(device)
}

fn sticks(device: &Device) -> [Axis; 4] {
    let mut sticks = AXES.map(|axis| Axis {
        code: axis.0,
        low: 0,
        high: 0,
    });
    for (axis, info) in device.get_absinfo().into_iter().flatten() {
        if let Some(stick) = sticks.iter_mut().find(|stick| stick.code == axis.0) {
            (stick.low, stick.high) = (info.minimum(), info.maximum());
        }
    }
    sticks
}

fn change(event: EventSummary, sticks: [Axis; 4]) -> Option<Change> {
    if let EventSummary::AbsoluteAxis(_, axis, value) = event {
        let mut places = sticks.iter().enumerate();
        let (place, stick) = places.find(|(_, stick)| stick.code == axis.0)?;
        return Some(Change::Stick(place, stick.scaled(value)));
    }
    let EventSummary::Key(_, code, value) = event else {
        return None;
    };
    let (_, key) = CODES.iter().find(|(known, _)| *known == code)?;
    match value {
        0 => Some(Change::Button(*key, Action::Released)),
        1 => Some(Change::Button(*key, Action::Pressed)),
        // The kernel repeats a button that is held, which only the volume needs.
        _ => key.turn().map(|_| Change::Button(*key, Action::Pressed)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use evdev::{EventType, InputEvent};

    const STICKS: [Axis; 4] = [Axis {
        code: AbsoluteAxisCode::ABS_RY.0,
        low: -1800,
        high: 1800,
    }; 4];

    fn change_for(code: KeyCode, value: i32) -> Option<Change> {
        let event = InputEvent::new(EventType::KEY.0, code.0, value);
        change(event.destructure(), STICKS)
    }

    #[test]
    fn the_button_on_the_right_is_a() {
        let pressed = change_for(KeyCode::BTN_EAST, 1);
        assert_eq!(pressed, Some(Change::Button(Key::A, Action::Pressed)));
        let released = change_for(KeyCode::BTN_EAST, 0);
        assert_eq!(released, Some(Change::Button(Key::A, Action::Released)));
    }

    #[test]
    fn only_the_volume_repeats_and_other_keys_are_ignored() {
        assert_eq!(change_for(KeyCode::BTN_EAST, 2), None);
        assert_eq!(change_for(KeyCode::KEY_MUTE, 1), None);
        let louder = Some(Change::Button(Key::VolumeUp, Action::Pressed));
        assert_eq!(change_for(KeyCode::KEY_VOLUMEUP, 1), louder);
        assert_eq!(change_for(KeyCode::KEY_VOLUMEUP, 2), louder);
    }

    #[test]
    fn a_stick_says_how_far_it_is() {
        let event = InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RY.0, 1800);
        let moved = change(event.destructure(), STICKS);
        assert_eq!(moved, Some(Change::Stick(0, i16::MAX)));
    }
}
