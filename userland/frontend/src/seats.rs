//! Who plays with which controller. Player 1 also has the handheld's own buttons.

use crate::limits::DEVICES_MAX;
use crate::pad::PadId;

/// One of the people who play.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Player {
    /// Has the handheld in hand, and perhaps a controller too.
    #[default]
    One,
    /// Needs a controller, like the rest.
    Two,
    /// The third.
    Three,
    /// The fourth.
    Four,
}

impl Player {
    /// Everyone, in order.
    pub const ALL: [Self; 4] = [Self::One, Self::Two, Self::Three, Self::Four];

    /// From 0.
    #[must_use]
    pub const fn place(self) -> usize {
        match self {
            Self::One => 0,
            Self::Two => 1,
            Self::Three => 2,
            Self::Four => 3,
        }
    }

    /// The one whose number, from 1, is this text.
    #[must_use]
    pub fn named(text: &str) -> Option<Self> {
        let place = text.parse::<usize>().ok()?.checked_sub(1)?;
        Self::ALL.get(place).copied()
    }

    /// The number, from 1.
    #[must_use]
    pub const fn number(self) -> usize {
        self.place().saturating_add(1)
    }

    /// The one after this. After the last comes the first.
    #[must_use]
    pub fn next(self) -> Self {
        Self::ALL.get(self.number()).copied().unwrap_or_default()
    }
}

/// Which player each controller belongs to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seats {
    /// Also those of controllers that are not there. The one that came last is last.
    kept: Vec<(PadId, Player)>,
    present: Vec<PadId>,
}

impl Seats {
    /// The players of controllers that were here before.
    pub fn remember(&mut self, kept: impl IntoIterator<Item = (PadId, Player)>) {
        let kept = kept.into_iter();
        let kept = kept.filter(|(pad, _)| pad.is_lasting() || self.present.contains(pad));
        self.kept = kept.take(DEVICES_MAX).collect();
        for pad in std::mem::take(&mut self.present) {
            self.sit(pad);
        }
    }

    /// What to remember.
    #[must_use]
    pub fn kept(&self) -> &[(PadId, Player)] {
        &self.kept
    }

    /// The player of a controller, if it was ever here.
    #[must_use]
    pub fn of(&self, pad: PadId) -> Option<Player> {
        let mut kept = self.kept.iter();
        let (_, player) = kept.find(|(other, _)| *other == pad)?;
        Some(*player)
    }

    /// Who has a controller that is here.
    #[must_use]
    fn holder(&self, player: Player) -> Option<PadId> {
        let mut present = self.present.iter().copied();
        present.find(|pad| self.of(*pad) == Some(player))
    }

    /// Everyone with something to play with.
    #[must_use]
    pub fn players(&self) -> Vec<Player> {
        let mut all = Player::ALL.to_vec();
        all.retain(|player| *player == Player::One || self.holder(*player).is_some());
        all
    }

    fn give(&mut self, pad: PadId, player: Player) {
        self.kept.retain(|(other, _)| *other != pad);
        if self.kept.len() >= DEVICES_MAX {
            self.kept.remove(0);
        }
        self.kept.push((pad, player));
    }

    /// A controller is here. It gets the player it had, or the first without one.
    pub fn sit(&mut self, pad: PadId) -> Player {
        if !self.present.contains(&pad) {
            let had = self.of(pad);
            let had = had.filter(|player| self.holder(*player).is_none());
            let mut all = Player::ALL.into_iter();
            let free = had.or_else(|| all.find(|player| self.holder(*player).is_none()));
            self.give(pad, free.unwrap_or_default());
            self.present.push(pad);
        }
        self.of(pad).unwrap_or_default()
    }

    /// A controller is gone. Its player waits for it, unless nobody could tell that it is the same one.
    pub fn leave(&mut self, pad: PadId) {
        self.present.retain(|other| *other != pad);
        if !pad.is_lasting() {
            self.kept.retain(|(other, _)| *other != pad);
        }
    }

    /// Gives a controller to the next player. Whoever has another one gives theirs in return.
    pub fn move_on(&mut self, pad: PadId) {
        let before = self.sit(pad);
        let after = before.next();
        if let Some(other) = self.holder(after) {
            self.give(other, before);
        }
        self.give(pad, after);
    }

    /// A controller will not come back.
    pub fn forget(&mut self, pad: PadId) {
        self.leave(pad);
        self.kept.retain(|(other, _)| *other != pad);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bluetooth::Address;

    fn address(number: u8) -> PadId {
        let address = Address::parse(&format!("00:00:00:00:00:{number:02}"));
        address.unwrap().into()
    }

    #[test]
    fn everyone_gets_the_first_free_player_and_later_the_same_again() {
        let mut seats = Seats::default();
        let [first, second, third] = [1, 2, 3].map(address);
        assert_eq!(seats.sit(first), Player::One);
        assert_eq!(seats.sit(second), Player::Two);
        assert_eq!(seats.sit(second), Player::Two);
        seats.leave(first);
        assert_eq!(seats.sit(third), Player::One);
        // Someone else has it now.
        assert_eq!(seats.sit(first), Player::Three);
        seats.leave(second);
        assert_eq!(seats.sit(second), Player::Two);
    }

    #[test]
    fn two_controllers_never_have_the_same_player() {
        let mut seats = Seats::default();
        let [first, second] = [1, 2].map(address);
        seats.sit(first);
        seats.sit(second);
        seats.move_on(first);
        let players = |seats: &Seats| [first, second].map(|address| seats.of(address).unwrap());
        assert_eq!(players(&seats), [Player::Two, Player::One]);
        seats.move_on(first);
        assert_eq!(players(&seats), [Player::Three, Player::One]);
        seats.move_on(first);
        seats.move_on(first);
        assert_eq!(players(&seats), [Player::One, Player::Four]);
    }

    #[test]
    fn players_are_remembered_and_forgotten() {
        let mut seats = Seats::default();
        seats.sit(address(1));
        seats.remember([(address(1), Player::Three), (address(2), Player::Three)]);
        assert_eq!(seats.of(address(1)), Some(Player::Three));
        assert_eq!(seats.sit(address(2)), Player::One);
        seats.forget(address(1));
        assert_eq!(seats.kept(), [(address(2), Player::One)]);
        let five = (10..15).map(|number| seats.sit(address(number)));
        assert_eq!(five.last(), Some(Player::One));
    }

    #[test]
    fn a_controller_on_the_cable_gets_the_first_free_player_every_time() {
        let mut seats = Seats::default();
        let cable = PadId::Usb(1);
        seats.sit(address(1));
        assert_eq!(seats.sit(cable), Player::Two);
        seats.remember(seats.kept().to_vec());
        assert_eq!(seats.of(cable), Some(Player::Two));
        seats.leave(cable);
        seats.leave(address(1));
        assert_eq!(seats.of(cable), None);
        assert_eq!(seats.sit(cable), Player::One);
        seats.leave(cable);
        seats.remember([(cable, Player::Four)]);
        assert_eq!(seats.kept(), []);
    }

    #[test]
    fn players_have_numbers() {
        for player in Player::ALL {
            assert_eq!(Player::named(&player.number().to_string()), Some(player));
        }
        assert_eq!([Player::named("0"), Player::named("5")], [None; 2]);
    }
}
