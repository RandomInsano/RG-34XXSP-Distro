//! What a player holds, as a Nintendo 64 knows it. The numbers are those of `BUTTONS` in Mupen64Plus's `m64p_plugin.h`.

use crate::key::Key;

const RIGHT_C: u32 = 1 << 8;
const LEFT_C: u32 = 1 << 9;
const DOWN_C: u32 = 1 << 10;
const UP_C: u32 = 1 << 11;

/// There is no room for two of the four small yellow buttons: those are on the right stick only.
const BUTTONS: [(Key, u32); 12] = [
    (Key::Right, 1),
    (Key::Left, 1 << 1),
    (Key::Down, 1 << 2),
    (Key::Up, 1 << 3),
    (Key::Start, 1 << 4),
    (Key::L2, 1 << 5),
    (Key::B, 1 << 6),
    (Key::A, 1 << 7),
    (Key::Y, LEFT_C),
    (Key::X, UP_C),
    (Key::R1, 1 << 12),
    (Key::L1, 1 << 13),
];

/// How far the stick of a Nintendo 64 goes.
const FARTHEST: i32 = 80;
/// Closer to the middle than this, a stick does nothing.
const DEAD_ZONE: i32 = 2048;
/// From here on, the right stick presses a button.
const PRESSES: i16 = 16_384;

/// How far the stick is, from -80 to 80.
fn along(far: i16) -> i8 {
    let range = i32::from(i16::MAX).saturating_sub(DEAD_ZONE);
    let beyond = i32::from(far).saturating_abs().saturating_sub(DEAD_ZONE);
    let steps = beyond.max(0).saturating_mul(FARTHEST).checked_div(range);
    let steps = steps.unwrap_or_default().min(FARTHEST);
    let steps = i8::try_from(steps).unwrap_or_default();
    if far < 0 {
        steps.saturating_neg()
    } else {
        steps
    }
}

/// The buttons and the stick in one number. `sticks` are left across and down, then right.
pub(super) fn held(keys: &[Key], [across, down, right_across, right_down]: [i16; 4]) -> u32 {
    let buttons = BUTTONS.iter().filter(|(key, _)| keys.contains(key));
    let buttons = buttons.fold(0, |all, (_, bit)| all | bit);
    let small = [
        (right_across >= PRESSES, RIGHT_C),
        (right_across <= -PRESSES, LEFT_C),
        (right_down >= PRESSES, DOWN_C),
        (right_down <= -PRESSES, UP_C),
    ];
    let small = small.iter().filter(|(is_pressed, _)| *is_pressed);
    let small = small.fold(0, |all, (_, bit)| all | bit);
    // Up is more there, and less here.
    let up = along(down).saturating_neg();
    let stick = u32::from_le_bytes([0, 0, along(across).cast_unsigned(), up.cast_unsigned()]);
    buttons | small | stick
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_and_sticks_arrive_where_the_game_looks_for_them() {
        assert_eq!(held(&[], [0; 4]), 0);
        assert_eq!(held(&[Key::A, Key::L2, Key::Menu], [0; 4]), 0xa0);
        assert_eq!(held(&[Key::X], [0; 4]), held(&[], [0, 0, 0, i16::MIN]));
        assert_eq!(held(&[Key::Y], [0; 4]), held(&[], [0, 0, i16::MIN, 0]));
        assert_eq!(held(&[], [0, 0, 20_000, 20_000]), RIGHT_C | DOWN_C);
    }

    #[test]
    fn the_stick_goes_as_far_as_a_real_one() {
        assert_eq!([i16::MIN, -2048, 0, i16::MAX].map(along), [-80, 0, 0, 80]);
        // Right and up are both 80.
        assert_eq!(held(&[], [i16::MAX, i16::MIN, 0, 0]), 0x5050_0000);
        assert_eq!(held(&[], [i16::MIN, 0, 0, 0]), 0x00b0_0000);
    }
}
