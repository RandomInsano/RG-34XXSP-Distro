//! What the buttons and sticks of a controller mean. The kernel numbers them, and not every maker's in the same way.
//! These numbers are those of Linux: `input-event-codes.h`, and `gamepad.rst` in its documentation.

use crate::bluetooth::Address;
use crate::key::{Action, Change, Key};

/// The usual numbers of the buttons. X is above B here, and Y to the left, as on the handheld.
const BUTTONS: [(u16, Key); 15] = [
    (0x130, Key::B),
    (0x131, Key::A),
    (0x133, Key::X),
    (0x134, Key::Y),
    (0x136, Key::L1),
    (0x137, Key::R1),
    (0x138, Key::L2),
    (0x139, Key::R2),
    (0x13a, Key::Select),
    (0x13b, Key::Start),
    (0x13c, Key::Menu),
    (0x13d, Key::L3),
    (0x13e, Key::R3),
    // What some Xbox controllers send for View and the button with the logo.
    (0x9e, Key::Select),
    (0xac, Key::Menu),
];
const DIRECTIONS: [(u16, Key); 4] = [
    (0x220, Key::Up),
    (0x221, Key::Down),
    (0x222, Key::Left),
    (0x223, Key::Right),
];

/// The axes, of which some are the right stick or the triggers.
const LEFT_ACROSS: u16 = 0;
const LEFT_DOWN: u16 = 1;
const THIRD: u16 = 2;
const FOURTH: u16 = 3;
const FIFTH: u16 = 4;
const SIXTH: u16 = 5;
const GAS: u16 = 9;
const BRAKE: u16 = 10;
/// The direction pad, on most controllers: across, then down.
const HATS: [(u16, [Key; 2]); 2] = [
    (0x10, [Key::Left, Key::Right]),
    (0x11, [Key::Up, Key::Down]),
];

const SONY: u16 = 0x054c;
const NINTENDO: u16 = 0x057e;
/// Its controllers can also pass for one of Sony, Nintendo or Microsoft, and then number their buttons as those do.
const EIGHT_BIT_DO: u16 = 0x2dc8;

/// A stick this close to the middle has not been touched, of [`i16::MAX`].
const DEAD_ZONE: i16 = 4000;
/// A trigger that is pulled this far counts as pressed: one part in so many.
const TRIGGER: i64 = 4;

/// A controller, as opposed to all others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadId {
    /// Connected over the air. It is the same one whenever it comes back.
    Bluetooth(Address),
    /// On the USB cable. Most do not say which one they are, so they are numbered while they are here.
    Usb(u8),
}

impl PadId {
    /// Whether this says anything once the controller was away.
    #[must_use]
    pub const fn is_lasting(self) -> bool {
        matches!(self, Self::Bluetooth(_))
    }
}

impl From<Address> for PadId {
    fn from(address: Address) -> Self {
        Self::Bluetooth(address)
    }
}

/// What in the kernel gave the buttons their numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Driver {
    /// One for that kind of controller, which knows what each button is.
    Special,
    /// The one for everything, which counts them in the order of the maker.
    General,
}

/// Something that moves in a line, with its lowest and highest number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Axis {
    /// Its number.
    pub code: u16,
    /// Its lowest value.
    pub low: i32,
    /// Its highest value.
    pub high: i32,
}

impl Axis {
    /// How far a stick is from the middle, as games expect it: up to [`i16::MAX`] both ways.
    #[must_use]
    pub fn scaled(self, value: i32) -> i16 {
        let (value, low, high) = self.wide(value);
        let from_middle = value
            .saturating_mul(2)
            .saturating_sub(low.saturating_add(high));
        let far = from_middle.saturating_mul(i16::MAX.into());
        let far = far.checked_div(high.saturating_sub(low));
        let most = i64::from(i16::MAX);
        let far = far.unwrap_or_default().clamp(most.saturating_neg(), most);
        let far = i16::try_from(far).unwrap_or_default();
        if far.saturating_abs() < DEAD_ZONE {
            0
        } else {
            far
        }
    }

    fn wide(self, value: i32) -> (i64, i64, i64) {
        (value.into(), self.low.into(), self.high.into())
    }

    /// Whether a trigger is pulled.
    fn pull(self, value: i32) -> Action {
        let (value, low, high) = self.wide(value);
        let far = value.saturating_sub(low).saturating_mul(TRIGGER);
        Action::from(high > low && far >= high.saturating_sub(low))
    }
}

impl From<bool> for Action {
    fn from(is_down: bool) -> Self {
        if is_down {
            Self::Pressed
        } else {
            Self::Released
        }
    }
}

/// Which axes are the right stick. The triggers have the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Right {
    ThirdAndSixth,
    FourthAndFifth,
}

/// What an axis is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    /// A direction of a stick.
    Stick(usize),
    Trigger(Key),
    /// Two buttons, of which one can be pressed.
    Hat([Key; 2]),
}

/// How a maker numbers the four buttons on the right.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Numbering {
    /// As in [`BUTTONS`].
    #[default]
    Place,
    /// By the letters of an Xbox controller. There A is where B is here, and X where Y is, so A and B still have the
    /// usual numbers for their places, but X and Y do not.
    XboxLetters,
    /// By the letters printed on them, with A first.
    Letters,
}

impl Numbering {
    fn of(maker: u16, driver: Driver) -> Self {
        match (maker, driver) {
            // The kernel has drivers of its own for these, which number everything by its place.
            (SONY | NINTENDO, _) => Self::Place,
            (EIGHT_BIT_DO, Driver::General) => Self::Letters,
            _ => Self::XboxLetters,
        }
    }

    /// The button that has the number of `key` in [`BUTTONS`].
    fn button(self, key: Key) -> Key {
        match (self, key) {
            (Self::XboxLetters, Key::X) => Key::Y,
            (Self::XboxLetters, Key::Y) => Key::X,
            (Self::Letters, Key::A) => Key::B,
            (Self::Letters, Key::B) => Key::A,
            _ => key,
        }
    }
}

/// A controller, with what is held on it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pad {
    axes: Vec<(Axis, Use)>,
    held: Vec<Key>,
    numbering: Numbering,
}

impl Pad {
    /// A controller of a maker, with the axes the kernel says it has.
    #[must_use]
    pub fn new(maker: u16, driver: Driver, axes: &[Axis]) -> Self {
        let numbering = Numbering::of(maker, driver);
        let has = |code: u16| axes.iter().any(|axis| axis.code == code);
        let right = if has(GAS) || !has(FOURTH) {
            Right::ThirdAndSixth
        } else {
            Right::FourthAndFifth
        };
        let known = axes.iter().filter_map(|axis| {
            let what = purpose(axis.code, right)?;
            // These have buttons for the triggers too.
            let is_twice = numbering == Numbering::Place && matches!(what, Use::Trigger(_));
            (!is_twice).then_some((*axis, what))
        });
        Self {
            axes: known.collect(),
            held: Vec::new(),
            numbering,
        }
    }

    /// A button was pressed (1) or let go (0). The kernel may also repeat it.
    pub fn button(&mut self, code: u16, value: i32, changes: &mut Vec<Change>) {
        let mut known = BUTTONS.iter().chain(&DIRECTIONS);
        let Some((_, key)) = known.find(|(known, _)| *known == code) else {
            return;
        };
        let key = self.numbering.button(*key);
        self.hold(key, Action::from(value != 0), changes);
    }

    /// Something moved.
    pub fn axis(&mut self, code: u16, value: i32, changes: &mut Vec<Change>) {
        let known = self.axes.iter().find(|(axis, _)| axis.code == code);
        let Some((axis, what)) = known.copied() else {
            return;
        };
        match what {
            Use::Stick(place) => changes.push(Change::Stick(place, axis.scaled(value))),
            Use::Trigger(key) => self.hold(key, axis.pull(value), changes),
            Use::Hat([low, high]) => {
                self.hold(low, Action::from(value < 0), changes);
                self.hold(high, Action::from(value > 0), changes);
            }
        }
    }

    /// The controller is gone, so nothing is held any more.
    pub fn let_go(&mut self, changes: &mut Vec<Change>) {
        for key in std::mem::take(&mut self.held) {
            changes.push(Change::Button(key, Action::Released));
        }
        changes.extend((0..4).map(|place| Change::Stick(place, 0)));
    }

    fn hold(&mut self, key: Key, action: Action, changes: &mut Vec<Change>) {
        let was = Action::from(self.held.contains(&key));
        if action == was {
            return;
        }
        match action {
            Action::Pressed => self.held.push(key),
            Action::Released => self.held.retain(|held| *held != key),
        }
        changes.push(Change::Button(key, action));
    }
}

fn purpose(code: u16, right: Right) -> Option<Use> {
    let hat = HATS.iter().find(|(known, _)| *known == code);
    if let Some((_, keys)) = hat {
        return Some(Use::Hat(*keys));
    }
    Some(match (code, right) {
        (LEFT_ACROSS, _) => Use::Stick(0),
        (LEFT_DOWN, _) => Use::Stick(1),
        (FOURTH, Right::FourthAndFifth) | (THIRD, Right::ThirdAndSixth) => Use::Stick(2),
        (FIFTH, Right::FourthAndFifth) | (SIXTH, Right::ThirdAndSixth) => Use::Stick(3),
        (THIRD, Right::FourthAndFifth) | (BRAKE, Right::ThirdAndSixth) => Use::Trigger(Key::L2),
        (SIXTH, Right::FourthAndFifth) | (GAS, Right::ThirdAndSixth) => Use::Trigger(Key::R2),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn axis(code: u16, low: i32, high: i32) -> Axis {
        Axis { code, low, high }
    }

    fn pressed(pad: &mut Pad, code: u16) -> Vec<Change> {
        let mut changes = Vec::new();
        pad.button(code, 1, &mut changes);
        changes
    }

    fn moved(pad: &mut Pad, code: u16, value: i32) -> Vec<Change> {
        let mut changes = Vec::new();
        pad.axis(code, value, &mut changes);
        changes
    }

    const fn press(key: Key) -> Change {
        Change::Button(key, Action::Pressed)
    }

    const fn release(key: Key) -> Change {
        Change::Button(key, Action::Released)
    }

    #[test]
    fn a_playstation_controller_is_numbered_by_place() {
        let axes =
            [LEFT_ACROSS, LEFT_DOWN, THIRD, FOURTH, FIFTH, SIXTH].map(|code| axis(code, 0, 255));
        let mut pad = Pad::new(SONY, Driver::Special, &axes);
        assert_eq!(pressed(&mut pad, 0x133), [press(Key::X)]);
        assert_eq!(pressed(&mut pad, 0x138), [press(Key::L2)]);
        assert_eq!(pressed(&mut pad, 0x138), []);
        // The button above says the same.
        assert_eq!(moved(&mut pad, THIRD, 255), []);
        assert_eq!(moved(&mut pad, FOURTH, 255), [Change::Stick(2, i16::MAX)]);
        assert_eq!(moved(&mut pad, LEFT_DOWN, 128), [Change::Stick(1, 0)]);
    }

    #[test]
    fn an_xbox_controller_is_numbered_by_letter() {
        let axes =
            [LEFT_ACROSS, LEFT_DOWN, THIRD, SIXTH, GAS, BRAKE].map(|code| axis(code, 0, 1023));
        let mut pad = Pad::new(0x045e, Driver::General, &axes);
        assert_eq!(pressed(&mut pad, 0x133), [press(Key::Y)]);
        assert_eq!(pressed(&mut pad, 0x134), [press(Key::X)]);
        assert_eq!(moved(&mut pad, THIRD, 0), [Change::Stick(2, -i16::MAX)]);
        assert_eq!(moved(&mut pad, BRAKE, 200), []);
        assert_eq!(moved(&mut pad, BRAKE, 300), [press(Key::L2)]);
        assert_eq!(moved(&mut pad, BRAKE, 900), []);
        assert_eq!(moved(&mut pad, BRAKE, 0), [release(Key::L2)]);
    }

    #[test]
    fn an_8bitdo_controller_does_what_its_letters_say() {
        let mut pad = Pad::new(EIGHT_BIT_DO, Driver::General, &[]);
        assert_eq!(pressed(&mut pad, 0x130), [press(Key::A)]);
        assert_eq!(pressed(&mut pad, 0x131), [press(Key::B)]);
        assert_eq!(pressed(&mut pad, 0x133), [press(Key::X)]);
        assert_eq!(pressed(&mut pad, 0x134), [press(Key::Y)]);
    }

    #[test]
    fn an_8bitdo_controller_that_passes_for_an_xbox_one_goes_by_place() {
        // What the kernel's `xpad` says of an Xbox 360 controller.
        let axes = [LEFT_ACROSS, LEFT_DOWN, FOURTH, FIFTH].map(|code| axis(code, -32768, 32767));
        let triggers = [THIRD, SIXTH].map(|code| axis(code, 0, 255));
        let axes = [&axes[..], &triggers].concat();
        let mut pad = Pad::new(EIGHT_BIT_DO, Driver::Special, &axes);
        // The button on the right, which has an A on it here and a B on an Xbox controller.
        assert_eq!(pressed(&mut pad, 0x131), [press(Key::A)]);
        assert_eq!(pressed(&mut pad, 0x130), [press(Key::B)]);
        assert_eq!(pressed(&mut pad, 0x133), [press(Key::Y)]);
        assert_eq!(pressed(&mut pad, 0x134), [press(Key::X)]);
        assert_eq!(moved(&mut pad, THIRD, 255), [press(Key::L2)]);
        assert_eq!(moved(&mut pad, SIXTH, 255), [press(Key::R2)]);
        assert_eq!(
            moved(&mut pad, FIFTH, -32768),
            [Change::Stick(3, -i16::MAX)]
        );
    }

    #[test]
    fn a_direction_pad_goes_from_one_side_to_the_other() {
        let mut pad = Pad::new(
            NINTENDO,
            Driver::Special,
            &[axis(0x10, -1, 1), axis(0x11, -1, 1)],
        );
        assert_eq!(moved(&mut pad, 0x10, -1), [press(Key::Left)]);
        let turned = [release(Key::Left), press(Key::Right)];
        assert_eq!(moved(&mut pad, 0x10, 1), turned);
        assert_eq!(moved(&mut pad, 0x11, -1), [press(Key::Up)]);
        assert_eq!(pressed(&mut pad, 0x220), []);
        let mut changes = Vec::new();
        pad.let_go(&mut changes);
        assert_eq!(changes[..2], [release(Key::Right), release(Key::Up)]);
        assert_eq!(changes.len(), 6);
    }

    #[test]
    fn a_stick_goes_all_the_way_and_rests_in_the_middle() {
        let stick = axis(LEFT_ACROSS, -1800, 1800);
        assert_eq!(stick.scaled(1800), i16::MAX);
        assert_eq!(stick.scaled(-5000), -i16::MAX);
        let stick = axis(LEFT_ACROSS, 0, 4095);
        assert_eq!((stick.scaled(0), stick.scaled(2100)), (-i16::MAX, 0));
        assert_eq!(axis(LEFT_ACROSS, 0, 0).scaled(5), 0);
        assert_eq!(axis(THIRD, 0, 0).pull(0), Action::Released);
    }
}
