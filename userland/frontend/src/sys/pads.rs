//! Controllers that are connected over Bluetooth, from the kernel's input events. They come and go at any time.

use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};

use evdev::{BusType, Device, EventSummary, KeyCode};

use super::folder::Folder;
use crate::bluetooth::Address;
use crate::key::Change;
use crate::pad::{Axis, Pad};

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
    address: Address,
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

/// Whether the handheld got this over the air.
pub(super) fn is_wireless(device: &Device) -> bool {
    device.input_id().bus_type() == BusType::BUS_BLUETOOTH
}

/// Whether it has the buttons of a gamepad. A controller may also have a touchpad and a sensor for its movements, which
/// are devices of their own.
pub(super) fn is_gamepad(device: &Device) -> bool {
    let keys = device.supported_keys();
    keys.is_some_and(|keys| keys.contains(KeyCode::BTN_SOUTH))
}

impl Controller {
    fn open(path: PathBuf, device: Device) -> Option<Self> {
        if !is_wireless(&device) || !is_gamepad(&device) {
            return None;
        }
        let address = Address::parse(device.unique_name()?)?;
        device.set_nonblocking(true).ok()?;
        let axes = device.get_absinfo().into_iter().flatten();
        let axes = axes.map(|(axis, info)| Axis {
            code: axis.0,
            low: info.minimum(),
            high: info.maximum(),
        });
        let pad = Pad::new(device.input_id().vendor(), &axes.collect::<Vec<_>>());
        Some(Self {
            address,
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
    pub fn changes(&mut self) -> Vec<(Address, Happening)> {
        let mut all = Vec::new();
        if self.folder.has_changed() || std::mem::take(&mut self.is_new) {
            self.find(&mut all);
        }
        self.controllers.retain_mut(|controller| {
            let address = controller.address;
            let result = controller.changes();
            let is_here = result.is_ok();
            let changes = result.unwrap_or_else(|_| {
                let mut changes = Vec::new();
                controller.pad.let_go(&mut changes);
                changes
            });
            let changes = changes.into_iter().map(Happening::Changed);
            let gone = (!is_here).then_some(Happening::Gone);
            all.extend(changes.chain(gone).map(|what| (address, what)));
            is_here
        });
        all
    }

    fn find(&mut self, all: &mut Vec<(Address, Happening)>) {
        for (path, device) in evdev::enumerate() {
            let mut known = self.controllers.iter();
            if known.any(|known| known.path == path) {
                continue;
            }
            if let Some(controller) = Controller::open(path, device) {
                all.push((controller.address, Happening::Came));
                self.controllers.push(controller);
            }
        }
    }
}
