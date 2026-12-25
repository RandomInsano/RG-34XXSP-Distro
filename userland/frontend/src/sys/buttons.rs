//! The handheld's buttons, from the kernel's input events.

use std::io;

use evdev::{Device, EventSummary, KeyCode};
use rustix::event::{PollFd, PollFlags, poll};

pub use crate::key::Action;
use crate::key::Key;

/// What the kernel calls each button. Its letters stand for places on another gamepad: A is on the right here.
const CODES: [(KeyCode, Key); 17] = [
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
];

/// The buttons, for as long as this value lives. Other programs still see them too.
#[derive(Debug)]
pub struct Buttons(Device);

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
        Ok(Self(device))
    }

    /// Sleeps until something happens to a button.
    ///
    /// # Errors
    ///
    /// When the buttons are gone.
    pub fn wait(&self) -> io::Result<()> {
        poll(&mut [PollFd::new(&self.0, PollFlags::IN)], None)?;
        Ok(())
    }

    /// What happened since the last call, oldest first. Does not wait.
    ///
    /// # Errors
    ///
    /// When the buttons are gone.
    pub fn changes(&mut self) -> io::Result<Vec<(Key, Action)>> {
        match self.0.fetch_events() {
            Ok(events) => Ok(events
                .filter_map(|event| change(event.destructure()))
                .collect()),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(Vec::new()),
            Err(error) => Err(error),
        }
    }
}

fn change(event: EventSummary) -> Option<(Key, Action)> {
    let EventSummary::Key(_, code, value) = event else {
        return None;
    };
    let (_, key) = CODES.iter().find(|(known, _)| *known == code)?;
    match value {
        0 => Some((*key, Action::Released)),
        1 => Some((*key, Action::Pressed)),
        _ => None, // the kernel repeating a held button
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use evdev::{EventType, InputEvent};

    fn change_for(code: KeyCode, value: i32) -> Option<(Key, Action)> {
        change(InputEvent::new(EventType::KEY.0, code.0, value).destructure())
    }

    #[test]
    fn the_button_on_the_right_is_a() {
        let pressed = change_for(KeyCode::BTN_EAST, 1);
        assert_eq!(pressed, Some((Key::A, Action::Pressed)));
        let released = change_for(KeyCode::BTN_EAST, 0);
        assert_eq!(released, Some((Key::A, Action::Released)));
    }

    #[test]
    fn repeats_and_other_keys_are_ignored() {
        assert_eq!(change_for(KeyCode::BTN_EAST, 2), None);
        assert_eq!(change_for(KeyCode::KEY_POWER, 1), None);
    }
}
