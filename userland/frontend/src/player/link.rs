//! What the menus and the program that plays a game say to each other while it runs, over a socket that is the game's
//! standard input. The menus read the buttons, so that a frozen emulator cannot take them away.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;

use crate::key::{Action, Key};
use crate::levels::{Dial, HIGHEST, Level};
use crate::seats::Player;

/// How long a [`Signal`] is, in bytes.
const SIZE: usize = 10;

/// What the menus tell the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signal {
    /// What happened to a button of someone who plays. When Menu or Power is pressed, the answer is [`Answer::SawPress`].
    Button(Player, Key, Action),
    /// Where their left and right stick are, across and down.
    Sticks(Player, [i16; 4]),
    /// The volume or the brightness was changed to this.
    Level(Level),
    /// A controller on the cable is not there any more. Those on Bluetooth are seen in its status.
    Unplugged,
    /// The answer is [`Answer::Here`].
    AreYouThere,
}

/// What the game tells the menus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// It still works.
    Here,
    /// It has seen that Menu or Power was pressed, and done what follows from that.
    SawPress,
}

fn to_byte(player: Player) -> u8 {
    u8::try_from(player.place()).unwrap_or_default()
}

impl Signal {
    fn to_bytes(self) -> [u8; SIZE] {
        let mut bytes = [0; SIZE];
        let [kind, who, content @ ..] = &mut bytes;
        match self {
            Self::AreYouThere => {}
            Self::Button(player, key, action) => {
                *kind = match action {
                    Action::Pressed => 1,
                    Action::Released => 2,
                };
                *who = to_byte(player);
                content[0] = key.number();
            }
            Self::Sticks(player, sticks) => {
                *kind = 3;
                *who = to_byte(player);
                for (place, stick) in content.as_chunks_mut().0.iter_mut().zip(sticks) {
                    *place = stick.to_le_bytes();
                }
            }
            Self::Level(Level { dial, step }) => {
                *kind = match dial {
                    Dial::Sound => 4,
                    Dial::Light => 5,
                    Dial::Headphones => 6,
                };
                content[0] = step;
            }
            Self::Unplugged => *kind = 7,
        }
        bytes
    }

    fn from_bytes([kind, who, content @ ..]: [u8; SIZE]) -> Option<Self> {
        let player = Player::ALL.get(usize::from(who)).copied()?;
        let key = || Key::from_number(content[0]);
        match kind {
            0 => Some(Self::AreYouThere),
            1 => Some(Self::Button(player, key()?, Action::Pressed)),
            2 => Some(Self::Button(player, key()?, Action::Released)),
            3 => {
                let mut sticks = [0; 4];
                for (stick, place) in sticks.iter_mut().zip(content.as_chunks().0) {
                    *stick = i16::from_le_bytes(*place);
                }
                Some(Self::Sticks(player, sticks))
            }
            4..=6 => {
                let dial = match kind {
                    4 => Dial::Sound,
                    5 => Dial::Light,
                    _ => Dial::Headphones,
                };
                let step = content[0];
                (step <= HIGHEST).then_some(Self::Level(Level { dial, step }))
            }
            7 => Some(Self::Unplugged),
            _ => None,
        }
    }

    /// Sends it to the game.
    pub(crate) fn send(self, mut link: &UnixStream) -> io::Result<()> {
        link.write_all(&self.to_bytes())
    }

    /// Waits for the next one. An error means that the menus are gone.
    pub(crate) fn receive(mut link: &UnixStream) -> io::Result<Self> {
        let mut bytes = [0; SIZE];
        link.read_exact(&mut bytes)?;
        Self::from_bytes(bytes).ok_or_else(|| io::ErrorKind::InvalidData.into())
    }
}

impl Answer {
    const fn to_byte(self) -> u8 {
        match self {
            Self::Here => 0,
            Self::SawPress => 1,
        }
    }

    /// Sends it to the menus.
    pub(crate) fn send(self, mut link: &UnixStream) -> io::Result<()> {
        link.write_all(&[self.to_byte()])
    }

    /// Waits for the next one. An error means that the game is gone.
    pub(crate) fn receive(mut link: &UnixStream) -> io::Result<Self> {
        let mut byte = [0];
        link.read_exact(&mut byte)?;
        let all = [Self::Here, Self::SawPress];
        let known = all.into_iter().find(|answer| [answer.to_byte()] == byte);
        known.ok_or_else(|| io::ErrorKind::InvalidData.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_arrives_as_it_was_sent() {
        let (menus, game) = UnixStream::pair().unwrap();
        let signals = [
            Signal::AreYouThere,
            Signal::Button(Player::One, Key::Up, Action::Pressed),
            Signal::Button(Player::Four, Key::R3, Action::Released),
            Signal::Sticks(Player::Two, [i16::MIN, -1, 0, i16::MAX]),
            Signal::Level(Level {
                dial: Dial::Sound,
                step: 0,
            }),
            Signal::Level(Level {
                dial: Dial::Light,
                step: 10,
            }),
            Signal::Level(Level {
                dial: Dial::Headphones,
                step: 4,
            }),
            Signal::Unplugged,
        ];
        for signal in signals {
            signal.send(&menus).unwrap();
            assert_eq!(Signal::receive(&game).unwrap(), signal);
        }
        for answer in [Answer::Here, Answer::SawPress] {
            answer.send(&game).unwrap();
            assert_eq!(Answer::receive(&menus).unwrap(), answer);
        }
    }

    #[test]
    fn nonsense_and_a_closed_link_are_errors() {
        let start = |start: [u8; 3]| {
            let mut bytes = [0; SIZE];
            bytes[..3].copy_from_slice(&start);
            Signal::from_bytes(bytes)
        };
        assert!(start([4, 0, 10]).is_some());
        for wrong in [[8, 0, 0], [4, 0, 11], [1, 0, 20], [1, 4, 0]] {
            assert_eq!(start(wrong), None, "{wrong:?}");
        }
        let (menus, game) = UnixStream::pair().unwrap();
        drop(menus);
        assert!(Signal::receive(&game).is_err());
        assert!(Answer::receive(&game).is_err());
    }
}
