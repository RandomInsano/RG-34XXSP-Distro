//! Bluetooth devices, and what the distribution's `rg-bt` says about them. Anyone nearby can give a device any name, so
//! what is read here is hostile.

use std::fmt;

use crate::levels::HIGHEST;
use crate::limits::{DEVICE_NAME_MAX_LENGTH, DEVICES_MAX};
use crate::text::{bytes_from_hex, printable};

/// The address of a device, which no other has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Address([u8; 6]);

impl Address {
    /// Reads six hexadecimal numbers with colons between.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut address = [0; 6];
        let mut parts = text.split(':');
        for (byte, part) in address.iter_mut().zip(parts.by_ref()) {
            let [one] = *bytes_from_hex(part)? else {
                return None;
            };
            *byte = one;
        }
        // An address that is too short fails here too, as splitting it again gives fewer parts.
        let is_whole = parts.next().is_none() && text.len() == 17;
        is_whole.then_some(Self(address))
    }
}

impl fmt::Display for Address {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bytes = self.0.iter().map(|byte| format!("{byte:02X}"));
        formatter.write_str(&bytes.collect::<Vec<_>>().join(":"))
    }
}

/// What a device is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Only one person hears it.
    Headphones,
    /// Everyone does.
    Speaker,
    /// It has buttons for a game.
    Controller,
}

impl Kind {
    /// How it is said to the user.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Headphones => "Headphones",
            Self::Speaker => "Speaker",
            Self::Controller => "Controller",
        }
    }

    /// Stands in for a name that a new device has not told yet.
    #[must_use]
    const fn unnamed(self) -> &'static str {
        match self {
            Self::Headphones => "New headphones",
            Self::Speaker => "New speaker",
            Self::Controller => "New controller",
        }
    }
}

/// How well the handheld knows a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// It is in use.
    Connected,
    /// It was paired, and comes back by itself.
    Saved,
    /// It was only found.
    New,
}

/// A device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Its address.
    pub address: Address,
    /// What it is.
    pub kind: Kind,
    /// How well the handheld knows it.
    pub stage: Stage,
    /// The level of its battery in percent, if it tells.
    pub battery: Option<u8>,
    /// Its name, as it can be shown.
    pub name: String,
}

/// Whether Bluetooth is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Radio {
    /// It is.
    On,
    /// It is not needed yet, as nothing was paired.
    #[default]
    Idle,
    /// The user has turned it off.
    Off,
    /// It cannot be used.
    Missing,
}

/// How things are with Bluetooth.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// Whether it is on.
    pub radio: Radio,
    /// Whether it looks for new devices.
    pub is_looking: bool,
    /// The volume of the headphones, from 0 to [`HIGHEST`], while games are heard there.
    pub volume: Option<u8>,
    /// The devices it knows of.
    pub devices: Vec<Device>,
}

impl Status {
    /// The devices in use.
    pub fn connected(&self) -> impl Iterator<Item = &Device> {
        let devices = self.devices.iter();
        devices.filter(|device| device.stage == Stage::Connected)
    }

    /// A device that is in use here, but not any more in a later status.
    #[must_use]
    pub fn lost_in(&self, later: &Self) -> Option<&Device> {
        self.connected().find(|device| {
            let mut still = later.connected();
            !still.any(|other| other.address == device.address)
        })
    }
}

/// What the user wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// Turn it on.
    TurnOn,
    /// Turn it off, until it is turned on again.
    TurnOff,
    /// Turn the radio on, which takes a second, as the user may want it soon.
    Prepare,
    /// Look for new devices, for a while.
    Look,
    /// Stop looking, but keep the radio on.
    Rest,
    /// Nobody waits for new devices any more.
    Leave,
    /// Get to know a new device, and use it.
    Pair(Address),
    /// Use a device that was paired.
    Connect(Address),
    /// Stop using it for now.
    Disconnect(Address),
    /// Never use it again.
    Forget(Address),
}

/// What there is to tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    /// How things are.
    Status(Status),
    /// This was done, or did not work, and how things are after that.
    Ended(Wish, Outcome, Status),
}

/// What became of a wish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It came true.
    Done,
    /// It did not.
    Failed,
}

/// Reads what `rg-bluetooth state` says, or the file it says it from. Lines that make no sense are left out.
#[must_use]
pub fn read_status(text: &str) -> Status {
    let mut status = Status {
        radio: Radio::Missing,
        ..Status::default()
    };
    for line in text.lines() {
        let (what, value) = line.split_once(' ').unwrap_or((line, ""));
        match what {
            "radio" => {
                status.radio = match value {
                    "on" => Radio::On,
                    "off" => Radio::Off,
                    "idle" => Radio::Idle,
                    _ => Radio::Missing,
                }
            }
            "looking" => status.is_looking = true,
            "volume" => status.volume = value.parse().ok().filter(|volume| *volume <= HIGHEST),
            "device" if status.devices.len() < DEVICES_MAX => {
                status.devices.extend(read_device(value));
            }
            _ => {}
        }
    }
    status
}

/// `address, kind, stage, battery, name`, with spaces between.
fn read_device(text: &str) -> Option<Device> {
    let mut parts = text.split(' ');
    let address = Address::parse(parts.next()?)?;
    let kind = match parts.next()? {
        "headphones" => Kind::Headphones,
        "speaker" => Kind::Speaker,
        "controller" => Kind::Controller,
        _ => return None,
    };
    let stage = match parts.next()? {
        "connected" => Stage::Connected,
        "saved" => Stage::Saved,
        "new" => Stage::New,
        _ => return None,
    };
    let battery = parts.next()?.parse().ok().filter(|level| *level <= 100);
    let name = match parts.next()? {
        "-" => kind.unnamed().to_owned(),
        name => read_name(name)?,
    };
    Some(Device {
        address,
        kind,
        stage,
        battery,
        name: if name.is_empty() {
            address.to_string()
        } else {
            name
        },
    })
}

fn read_name(text: &str) -> Option<String> {
    let mut name = bytes_from_hex(text)?;
    name.truncate(DEVICE_NAME_MAX_LENGTH);
    Some(printable(&name).trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_six_numbers() {
        let address = Address::parse("00:aa:01:01:00:43").unwrap();
        assert_eq!(address.to_string(), "00:AA:01:01:00:43");
        for bad in [
            "",
            "00:AA:01:01:00",
            "00:AA:01:01:00:43:00",
            "0:AA:01:01:00:043",
        ] {
            assert_eq!(Address::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_state_is_read_line_by_line() {
        let text = "radio on\nlooking\nvolume 4\n\
            device 00:AA:01:01:00:43 headphones connected 60 5748\n\
            device 00:AA:01:01:00:44 controller new - 0a20\n\
            device 00:AA:01:01:00:45 toaster new - 41\n\
            device nonsense\nmore to come\n";
        let status = read_status(text);
        assert_eq!((status.radio, status.volume), (Radio::On, Some(4)));
        assert!(status.is_looking);
        let short = status.devices.iter();
        let short = short.map(|device| (&*device.name, device.kind, device.battery));
        let expected = [
            ("WH", Kind::Headphones, Some(60)),
            ("\u{fffd}", Kind::Controller, None),
        ];
        assert_eq!(short.collect::<Vec<_>>(), expected);
        assert_eq!(read_status("").radio, Radio::Missing);
        assert_eq!(read_status("radio idle\nvolume 11").volume, None);
    }

    #[test]
    fn a_device_without_a_name_has_its_address() {
        let status = read_status("device 00:AA:01:01:00:43 speaker saved 101 20\n");
        assert_eq!(status.devices[0].name, "00:AA:01:01:00:43");
        assert_eq!(status.devices[0].battery, None);
    }

    #[test]
    fn a_device_that_has_not_told_its_name_yet_is_listed() {
        let status = read_status("device 00:AA:01:01:00:43 controller new - -\n");
        assert_eq!(status.devices[0].name, "New controller");
    }

    #[test]
    fn a_device_is_lost_when_it_is_in_use_no_more() {
        let status =
            |stage| read_status(&format!("device 00:AA:01:01:00:43 controller {stage} - 41"));
        let (connected, saved) = (status("connected"), status("saved"));
        assert_eq!(connected.lost_in(&saved), Some(&connected.devices[0]));
        assert_eq!(connected.lost_in(&connected), None);
        assert_eq!(saved.lost_in(&Status::default()), None);
    }

    #[test]
    fn a_crowd_does_not_fill_the_memory() {
        let line = "device 00:AA:01:01:00:43 speaker new - 41\n";
        assert_eq!(read_status(&line.repeat(999)).devices.len(), DEVICES_MAX);
    }
}
