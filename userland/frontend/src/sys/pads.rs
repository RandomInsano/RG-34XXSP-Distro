//! Controllers that are connected over Bluetooth or on the USB cable, from the kernel's input events. They come and go at any time.

use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};

use evdev::{BusType, Device, EventSummary, KeyCode};

use super::folder::Folder;
use crate::bluetooth::Address;
use crate::key::Change;
use crate::pad::{Axis, Driver, Pad, PadId};

const FOLDER: &str = "/dev/input";

/// What happened to a controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happening {
    /// It is here now.
    Came,
    /// To its buttons and sticks.
    Changed(Change),
    /// It is not here any more.
    Gone,
}

#[derive(Debug)]
struct Controller {
    id: PadId,
    path: PathBuf,
    device: Device,
    pad: Pad,
}

/// All of them.
#[derive(Debug)]
pub struct Pads {
    folder: Folder,
    controllers: Vec<Controller>,
    /// The folder was never looked at.
    is_new: bool,
}

/// How something got to the handheld.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Bluetooth,
    Usb,
}

impl Way {
    /// None for what is built in.
    fn of(device: &Device) -> Option<Self> {
        match device.input_id().bus_type() {
            BusType::BUS_BLUETOOTH => Some(Self::Bluetooth),
            BusType::BUS_USB => Some(Self::Usb),
            _ => None,
        }
    }
}

/// Whether this is a part of the handheld.
pub(super) fn is_built_in(device: &Device) -> bool {
    Way::of(device).is_none()
}

/// Whether it has the buttons of a gamepad. A controller may also have a touchpad and a sensor for its movements, which
/// are devices of their own.
pub(super) fn is_gamepad(device: &Device) -> bool {
    let keys = device.supported_keys();
    keys.is_some_and(|keys| keys.contains(KeyCode::BTN_SOUTH))
}

/// What numbered its buttons. Counting does not leave out the third, which none of the controllers in question has:
/// the kernel's `xpad` knows that.
fn driver(way: Way, device: &Device) -> Driver {
    let keys = device.supported_keys();
    let has_third = keys.is_some_and(|keys| keys.contains(KeyCode::BTN_C));
    if way == Way::Bluetooth || has_third {
        Driver::General
    } else {
        Driver::Special
    }
}

impl Controller {
    /// The number is for one on the cable.
    fn open(path: PathBuf, device: Device, number: u8) -> Option<Self> {
        let way = Way::of(&device)?;
        if !is_gamepad(&device) {
            return None;
        }
        let id = match way {
            Way::Bluetooth => Address::parse(device.unique_name()?)?.into(),
            Way::Usb => PadId::Usb(number),
        };
        device.set_nonblocking(true).ok()?;
        let axes = device.get_absinfo().into_iter().flatten();
        let axes = axes.map(|(axis, info)| Axis {
            code: axis.0,
            low: info.minimum(),
            high: info.maximum(),
        });
        let pad = Pad::new(
            device.input_id().vendor(),
            driver(way, &device),
            &axes.collect::<Vec<_>>(),
        );
        Some(Self {
            id,
            path,
            device,
            pad,
        })
    }

    /// What happened to it. An error means that it is gone.
    fn changes(&mut self) -> io::Result<Vec<Change>> {
        let mut changes = Vec::new();
        let events = match self.device.fetch_events() {
            Ok(events) => events,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(changes),
            Err(error) => return Err(error),
        };
        for event in events.map(|event| event.destructure()) {
            if let EventSummary::Key(_, code, value) = event {
                self.pad.button(code.0, value, &mut changes);
            } else if let EventSummary::AbsoluteAxis(_, axis, value) = event {
                self.pad.axis(axis.0, value, &mut changes);
            }
        }
        Ok(changes)
    }
}

impl Pads {
    /// Starts watching for controllers.
    ///
    /// # Errors
    ///
    /// When the kernel has no input devices at all.
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            folder: Folder::watch(Path::new(FOLDER))?,
            controllers: Vec::new(),
            is_new: true,
        })
    }

    /// What to wait for.
    pub(super) fn sources(&self) -> impl Iterator<Item = BorrowedFd<'_>> {
        let controllers = self.controllers.iter();
        let controllers = controllers.map(|controller| controller.device.as_fd());
        std::iter::once(self.folder.as_fd()).chain(controllers)
    }

    /// What happened since the last call, oldest first for each. Does not wait.
    pub fn changes(&mut self) -> Vec<(PadId, Happening)> {
        let mut all = Vec::new();
        if self.folder.has_changed() || std::mem::take(&mut self.is_new) {
            self.find(&mut all);
        }
        self.controllers.retain_mut(|controller| {
            let id = controller.id;
            let result = controller.changes();
            let is_here = result.is_ok();
            let changes = result.unwrap_or_else(|_| {
                let mut changes = Vec::new();
                controller.pad.let_go(&mut changes);
                changes
            });
            let changes = changes.into_iter().map(Happening::Changed);
            let gone = (!is_here).then_some(Happening::Gone);
            all.extend(changes.chain(gone).map(|what| (id, what)));
            is_here
        });
        all
    }

    fn find(&mut self, all: &mut Vec<(PadId, Happening)>) {
        for (path, device) in evdev::enumerate() {
            let mut known = self.controllers.iter();
            if known.any(|known| known.path == path) {
                continue;
            }
            let Some(number) = self.free_number() else {
                return;
            };
            if let Some(controller) = Controller::open(path, device, number) {
                all.push((controller.id, Happening::Came));
                self.controllers.push(controller);
            }
        }
    }
    /// The lowest that no controller on the cable has.
    fn free_number(&self) -> Option<u8> {
        (1..=u8::MAX).find(|number| {
            let mut controllers = self.controllers.iter();
            controllers.all(|controller| controller.id != PadId::Usb(*number))
        })
    }
}
