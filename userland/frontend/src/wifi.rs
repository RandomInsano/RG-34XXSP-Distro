//! Wi-Fi networks, and what the distribution's `rg-wifi` says about them. Anyone nearby can give a network any name, so
//! what is read here is hostile.

use std::fmt;

use crate::limits::{NETWORK_NAME_MAX_LENGTH, NETWORKS_MAX};
use crate::text::{bytes_from_hex, printable};

/// The name of a network: any bytes at all.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Name(Vec<u8>);

impl Name {
    /// The name someone typed.
    #[must_use]
    pub fn new(text: &str) -> Self {
        Self(text.as_bytes().to_vec())
    }

    /// Reads it from hexadecimal numbers.
    #[must_use]
    pub fn from_hex(text: &str) -> Option<Self> {
        bytes_from_hex(text).and_then(Self::checked)
    }

    /// Reads it the way `wpa_cli` writes it, with signs such as `\"` and `\xc3`.
    #[must_use]
    pub fn from_escaped(text: &str) -> Option<Self> {
        let mut bytes = Vec::new();
        let mut letters = text.bytes();
        while let Some(letter) = letters.next() {
            bytes.push(if letter != b'\\' {
                letter
            } else {
                match letters.next()? {
                    b'n' => b'\n',
                    b'r' => b'\r',
                    b't' => b'\t',
                    b'e' => 0x1b,
                    b'x' => {
                        let digits = [letters.next()?, letters.next()?];
                        let byte = Self::from_hex(std::str::from_utf8(&digits).ok()?)?;
                        *byte.0.first()?
                    }
                    other => other,
                }
            });
        }
        Self::checked(bytes)
    }

    fn checked(bytes: Vec<u8>) -> Option<Self> {
        let is_possible = (1..=NETWORK_NAME_MAX_LENGTH).contains(&bytes.len());
        is_possible.then_some(Self(bytes))
    }

    /// The name in hexadecimal numbers.
    #[must_use]
    pub fn to_hex(&self) -> String {
        let bytes = self.0.iter().map(|byte| format!("{byte:02x}"));
        bytes.collect()
    }

    /// Hidden networks have a name of zeros, or none.
    fn is_hidden(&self) -> bool {
        self.0.iter().all(|byte| *byte == 0)
    }
}

/// What can be shown of it.
impl fmt::Display for Name {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&printable(&self.0))
    }
}

/// A password. It never ends up in a message by accident.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Password(pub String);

impl fmt::Debug for Password {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Password(…)")
    }
}

/// A network that is on the air.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    /// Its name.
    pub name: Name,
    /// How strong it is, from 1 to 4.
    pub bars: u8,
    /// Whether it has a password.
    pub is_locked: bool,
}

/// Whether Wi-Fi is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Radio {
    /// It is.
    On,
    /// The user has turned it off.
    Off,
    /// It cannot be used.
    #[default]
    Missing,
}

/// How things are with Wi-Fi.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// Whether it is on.
    pub radio: Radio,
    /// The network in use.
    pub now: Option<Name>,
    /// The network that is about to be.
    pub next: Option<Name>,
    /// Those that are joined by themselves.
    pub saved: Vec<Name>,
    /// Whether the password that is being tried is wrong.
    pub is_refused: bool,
}

/// What the user wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wish {
    /// Turn it on.
    TurnOn,
    /// Turn it off, until it is turned on again.
    TurnOff,
    /// Find out what is on the air.
    Look,
    /// Join a network. Without a password: with the one that worked before, if there is one.
    Join(Name, Password),
    /// Never join it again.
    Forget(Name),
}

/// What came of that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    /// How things are, after the wish with this number.
    Status(u32, Status),
    /// What is on the air.
    Heard(Vec<Heard>),
    /// This network is in use now.
    Joined(Name),
    /// Its password is wrong.
    Refused(Name),
    /// It did not answer.
    Failed(Name),
}

/// How many bars this many dBm are.
const fn bars(level: i32) -> u8 {
    match level {
        -55.. => 4,
        -67..=-56 => 3,
        -78..=-68 => 2,
        _ => 1,
    }
}

/// Reads what is on the air, strongest first. A network with several stations counts once, and those that take more than
/// a password are left out.
#[must_use]
pub fn read_heard(text: &str) -> Vec<Heard> {
    let mut found: Vec<(i32, Heard)> = Vec::new();
    for line in text.lines() {
        let Some((level, heard)) = read_station(line) else {
            continue;
        };
        let has_room = found.len() < NETWORKS_MAX;
        let known = found.iter_mut().find(|(_, other)| other.name == heard.name);
        match known {
            Some(known) if known.0 < level => *known = (level, heard),
            None if has_room => found.push((level, heard)),
            Some(_) | None => {}
        }
    }
    found.sort_by_key(|(level, _)| std::cmp::Reverse(*level));
    found.into_iter().map(|(_, heard)| heard).collect()
}

/// `address, frequency, level, flags, name`, with tabs between.
fn read_station(line: &str) -> Option<(i32, Heard)> {
    let mut parts = line.splitn(5, '\t').skip(2);
    let level = parts.next()?.parse().ok()?;
    let flags = parts.next()?;
    let name = Name::from_escaped(parts.next()?)?;
    let has = |kind: &str| flags.contains(kind);
    let is_locked = has("PSK") || has("SAE");
    let is_strange = !is_locked && ["EAP", "WEP", "OWE", "WPA", "RSN"].into_iter().any(has);
    if is_strange || name.is_hidden() {
        return None;
    }
    let bars = bars(level);
    Some((
        level,
        Heard {
            name,
            bars,
            is_locked,
        },
    ))
}

/// Reads what `rg-wifi state` says.
#[must_use]
pub fn read_status(text: &str) -> Status {
    let mut status = Status::default();
    let (mut name, mut has_address, mut state) = (None, false, "");
    for line in text.lines() {
        let (what, value) = line.split_once(' ').unwrap_or((line, ""));
        match what {
            "radio" => {
                status.radio = match value {
                    "on" => Radio::On,
                    "off" => Radio::Off,
                    _ => Radio::Missing,
                }
            }
            "saved" if status.saved.len() < NETWORKS_MAX => {
                status.saved.extend(Name::from_hex(value));
            }
            "refused" => status.is_refused = true,
            "ssid" => name = Name::from_escaped(value),
            "wpa_state" => state = value,
            "ip_address" => has_address = true,
            _ => {}
        }
    }
    if state == "COMPLETED" && has_address {
        status.now = name;
    } else if !["", "DISCONNECTED", "INACTIVE", "SCANNING"].contains(&state) {
        status.next = name;
    }
    status
}

/// Reads how strong the network in use is, from 1 to 4, in the kernel's list of radios (`/proc/net/wireless`). None: there
/// is no such network.
#[must_use]
pub fn read_strength(text: &str) -> Option<u8> {
    let mut lines = text.lines().skip(2).filter_map(|line| {
        // Name, state, quality, level, and more.
        let level = line.split_whitespace().nth(3)?;
        level.trim_end_matches('.').parse().ok()
    });
    lines.find(|level| (-200..0).contains(level)).map(bars)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_may_hold_anything() {
        let name = Name::from_escaped(r#"Caf\xc3\xa9 \"1\" \\ \e"#).unwrap();
        assert_eq!(name.to_string(), "Café \"1\" \\ \u{fffd}");
        assert_eq!(Name::from_hex(&name.to_hex()), Some(name));
        for bad in ["", "4", "4g", "é1"] {
            assert_eq!(Name::from_hex(bad), None, "{bad}");
        }
        for bad in ["", "\\", r"\x4", r"\xzz", &"a".repeat(33)] {
            assert_eq!(Name::from_escaped(bad), None, "{bad}");
        }
    }

    #[test]
    fn each_network_is_listed_once_with_its_strongest_station() {
        let text = "02:00\t2412\t-80\t[WPA2-PSK-CCMP][ESS]\tHome\n\
            02:01\t5180\t-50\t[WPA2-PSK+SAE-CCMP][ESS]\tHome\n\
            02:02\t2412\t-60\t[ESS]\tCafe\n\
            02:03\t2412\t-40\t[WPA2-EAP-CCMP][ESS]\tOffice\n\
            02:04\t2412\t-40\t[WEP][ESS]\tOld\n\
            02:05\t2412\t-40\t[ESS]\t\\x00\\x00\n\
            02:06\t2412\t-40\t[ESS]\t\nnonsense\n";
        let heard = read_heard(text);
        let short = heard
            .iter()
            .map(|heard| (heard.name.to_string(), heard.bars, heard.is_locked));
        let expected = [("Home".to_owned(), 4, true), ("Cafe".to_owned(), 3, false)];
        assert_eq!(short.collect::<Vec<_>>(), expected);
        let many = (0..999).map(|number| format!("a\t1\t-50\t[ESS]\tn{number}\n"));
        assert_eq!(read_heard(&many.collect::<String>()).len(), NETWORKS_MAX);
    }

    #[test]
    fn a_network_is_in_use_once_it_gave_an_address() {
        let status = |text: &str| read_status(&format!("radio on\nsaved 486f6d65\n{text}"));
        let home = Some(Name::new("Home"));
        let joining = status("ssid Home\nwpa_state COMPLETED\n");
        assert_eq!((joining.now, joining.next), (None, home.clone()));
        let joined = status("ssid Home\nwpa_state COMPLETED\nip_address 10.0.0.2\n");
        assert_eq!((joined.now, joined.next), (home, None));
        assert_eq!(joined.saved, [Name::new("Home")]);
        assert_eq!(read_status("").radio, Radio::Missing);
        assert_eq!(read_status("radio off\n").radio, Radio::Off);
        assert!(status("refused\nwpa_state SCANNING\n").is_refused);
    }

    #[test]
    fn the_kernel_says_how_strong_the_network_in_use_is() {
        let head = "Inter-| sta-|   Quality        |   Discarded packets\n face | tus | link level noise |\n";
        let strength = |line: &str| read_strength(&format!("{head}{line}"));
        assert_eq!(
            strength(" wlan0: 0000   48.  -62.  -256        0\n"),
            Some(3)
        );
        assert_eq!(
            strength(" wlan0: 0000   70   -40   -256        0\n"),
            Some(4)
        );
        assert_eq!(strength(" wlan0: 0000    0     0     0        0\n"), None);
        assert_eq!(strength(""), None);
    }

    #[test]
    fn a_password_is_never_written_out() {
        let wish = Wish::Join(Name::new("Home"), Password("secret".to_owned()));
        assert!(!format!("{wish:?}").contains("secret"));
    }
}
