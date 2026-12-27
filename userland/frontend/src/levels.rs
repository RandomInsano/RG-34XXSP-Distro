//! The volume and the brightness, in steps.

/// What the volume buttons turn. With Menu held it is the light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dial {
    /// How loud it is.
    Sound,
    /// How loud the headphones are, which have a volume of their own.
    Headphones,
    /// How bright the screen is.
    Light,
}

/// The highest step.
pub const HIGHEST: u8 = 10;

impl Dial {
    /// The lowest step. The screen never goes dark.
    const fn lowest(self) -> u8 {
        match self {
            Self::Sound | Self::Headphones => 0,
            Self::Light => 1,
        }
    }

    /// The step nearest to a value of the hardware, which has so many above 0.
    #[must_use]
    pub fn step(self, value: u32, most: u32) -> u8 {
        let steps = u64::from(value).saturating_mul(HIGHEST.into());
        let rounded = steps.saturating_add(u64::from(most / 2));
        let step = rounded.checked_div(most.into()).unwrap_or_default();
        self.within(u8::try_from(step).unwrap_or(HIGHEST))
    }

    /// The value of the hardware for a step.
    #[must_use]
    pub fn value(self, step: u8, most: u32) -> u32 {
        let whole = u32::from(self.within(step)).saturating_mul(most);
        let rounded = whole.saturating_add(u32::from(HIGHEST / 2));
        rounded.checked_div(HIGHEST.into()).unwrap_or_default()
    }

    /// One step further, or one back.
    #[must_use]
    pub fn turned(self, step: u8, turn: Turn) -> u8 {
        self.within(match turn {
            Turn::Up => step.saturating_add(1),
            Turn::Down => step.saturating_sub(1),
        })
    }

    fn within(self, step: u8) -> u8 {
        step.clamp(self.lowest(), HIGHEST)
    }
}

/// Which way something is changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// Further, such as louder.
    Up,
    /// Back.
    Down,
}

/// Where a dial stands now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    /// Which one.
    pub dial: Dial,
    /// Its step, from 0 to [`HIGHEST`].
    pub step: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_is_found_again() {
        for (dial, most) in [(Dial::Sound, 31), (Dial::Light, 2499), (Dial::Light, 10)] {
            for step in dial.lowest()..=HIGHEST {
                assert_eq!(dial.step(dial.value(step, most), most), step);
            }
        }
        assert_eq!(Dial::Sound.step(28, 31), 9);
        assert_eq!(
            (Dial::Sound.value(0, 31), Dial::Light.value(0, 2499)),
            (0, 250)
        );
        assert_eq!((Dial::Light.step(5, 0), Dial::Sound.step(99, 31)), (1, 10));
    }

    #[test]
    fn a_dial_stops_at_its_ends() {
        assert_eq!(Dial::Sound.turned(0, Turn::Down), 0);
        assert_eq!(Dial::Light.turned(1, Turn::Down), 1);
        assert_eq!(Dial::Light.turned(10, Turn::Up), 10);
        assert_eq!(Dial::Sound.turned(3, Turn::Up), 4);
    }
}
