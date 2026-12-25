//! What goes when a game needs room. The order is that of `rg-cache`: see its first lines.

use std::collections::BTreeSet;

use crate::library::GameId;
use crate::library::unpacked::UnpackedGames;

/// The space for unpacked games, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Space {
    /// The most that unpacked games may take.
    pub limit: u64,
    /// What is free on the drive.
    pub free: u64,
    /// The limit is the card's size divided by this.
    pub share: u64,
}

impl Space {
    /// From what `rg-cache status` says. The share is not in it.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut space = Self::default();
        for line in text.lines() {
            let (name, bytes) = line.split_once(' ').unwrap_or_default();
            let bytes = bytes.parse().unwrap_or_default();
            match name {
                "limit" => space.limit = bytes,
                "free" => space.free = bytes,
                _ => {}
            }
        }
        space
    }
}

/// `rg-cache` leaves this free, for saves.
const SPARE: u64 = 64 << 20;
/// Files take whole clusters, so a game needs a little more than its size. `rg-cache` adds a quarter of this.
const SLACK: u64 = 4 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Played {
    Once,
    Often,
}

/// Which games were played once and which more often, oldest first, as `rg-cache` keeps it in `cache/.plays`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plays {
    /// Games played once go first while they take more than this.
    share_for_once: Option<u64>,
    games: Vec<(Played, GameId)>,
}

impl Plays {
    /// From the text of `.plays`. Lines that make no sense are left out.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut plays = Self::default();
        for line in text.lines() {
            let mut parts = line.splitn(4, '\t');
            let list = match parts.next() {
                Some("p") => {
                    let kilobytes = parts.next().and_then(|number| number.parse::<u64>().ok());
                    plays.share_for_once = kilobytes.map(|number| number.saturating_mul(1024));
                    continue;
                }
                Some("t1") => Played::Once,
                Some("t2") => Played::Often,
                _ => continue,
            };
            let game = parts.nth(2).map(|id| (list, GameId::new(id)));
            plays.games.extend(game);
        }
        plays
    }

    /// The unpacked games, those that go first at the front. New ones were played by nobody: they go last of those
    /// played once.
    pub(crate) fn in_order(&self, unpacked: &UnpackedGames) -> Vec<GameId> {
        let mut order = candidates(self, unpacked);
        order.sort_by_key(|game| game.played == Played::Often);
        order.into_iter().map(|game| game.game.clone()).collect()
    }
}

struct Candidate<'a> {
    game: &'a GameId,
    played: Played,
    size: u64,
}

fn candidates<'a>(plays: &'a Plays, unpacked: &'a UnpackedGames) -> Vec<Candidate<'a>> {
    let mut found: Vec<Candidate<'a>> = Vec::new();
    // In a fixed order, as a map has none.
    let new: BTreeSet<_> = unpacked.keys().map(GameId::as_str).collect();
    let new = new.into_iter().map(|id| (Played::Once, id));
    let known = plays.games.iter();
    let known = known.map(|(played, game)| (*played, game.as_str()));
    for (played, id) in known.chain(new) {
        let there = unpacked.get_key_value(&GameId::new(id));
        if let Some((game, about)) = there
            && found.iter().all(|other| other.game != game)
        {
            let size = about.size();
            found.push(Candidate { game, played, size });
        }
    }
    found
}

/// What has to go before something fits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    /// These games.
    pub(crate) games: Vec<GameId>,
    /// These discs of the game itself.
    pub(crate) discs: Vec<u8>,
    /// How many bytes that has to free.
    pub(crate) over: u64,
    /// Whether it fits then. If not, nothing helps but another limit.
    pub(crate) fits: bool,
}

impl Plan {
    /// Whether nothing has to go.
    pub(crate) const fn is_free(&self) -> bool {
        self.fits && self.games.is_empty() && self.discs.is_empty()
    }
}

/// What needs room, and in what.
#[derive(Clone, Debug)]
pub(crate) struct Need<'a> {
    pub(crate) unpacked: &'a UnpackedGames,
    pub(crate) plays: &'a Plays,
    pub(crate) space: Space,
    /// What is still to come from other games that are being unpacked.
    pub(crate) promised: u64,
    /// The bytes needed. Nothing: only whether everything there still fits.
    pub(crate) bytes: u64,
    /// Games that stay: the one they are for, and those that are being unpacked.
    pub(crate) keep: Vec<&'a GameId>,
    /// The game's own discs that may go, with the size of one.
    pub(crate) own: Vec<(u8, u64)>,
    /// Bytes that the game gives back by itself, when another version replaces it.
    pub(crate) returned: u64,
}

impl Need<'_> {
    pub(crate) fn plan(&self) -> Plan {
        let over = self.over();
        let mut plan = Plan {
            over,
            ..Plan::default()
        };
        let mut left = candidates(self.plays, self.unpacked);
        let mut still_over = over;
        let for_once = self.plays.share_for_once.unwrap_or(self.space.limit / 4);
        while still_over > 0
            && let Some(place) = next_to_go(&left, for_once, &self.keep)
        {
            let next = left.remove(place);
            still_over = still_over.saturating_sub(next.size);
            plan.games.push(next.game.clone());
        }
        for (disc, size) in &self.own {
            if still_over == 0 {
                break;
            }
            still_over = still_over.saturating_sub(*size);
            plan.discs.push(*disc);
        }
        plan.fits = still_over == 0;
        plan
    }

    fn over(&self) -> u64 {
        let used = self.unpacked.values();
        let used = used.fold(0_u64, |sum, other| sum.saturating_add(other.size()));
        let slack = if self.bytes == 0 { 0 } else { SLACK };
        let coming = self
            .promised
            .saturating_add(self.bytes)
            .saturating_add(slack);
        let limit = self.space.limit.saturating_add(self.returned);
        let free = self.space.free.saturating_add(self.returned);
        let over = used.saturating_add(coming).saturating_sub(limit);
        if self.bytes == 0 {
            return over;
        }
        over.max(coming.saturating_add(SPARE).saturating_sub(free))
    }
}

fn next_to_go(left: &[Candidate<'_>], for_once: u64, keep: &[&GameId]) -> Option<usize> {
    let once = left.iter().filter(|other| other.played == Played::Once);
    let once = once.fold(0_u64, |sum, other| sum.saturating_add(other.size));
    let order = if once > for_once {
        [Played::Once, Played::Often]
    } else {
        [Played::Often, Played::Once]
    };
    order.into_iter().find_map(|played| {
        let mut left = left.iter();
        left.position(|other| other.played == played && !keep.contains(&other.game))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::unpacked::Unpacked;

    const MB: u64 = 1 << 20;

    fn unpacked() -> UnpackedGames {
        let size = |id: &str, size| (GameId::new(id), Unpacked::new(0, [(1, size)]));
        let games = [
            size("gb/A", 100 * MB),
            size("gb/B", 50 * MB),
            size("gb/C", 50 * MB),
        ];
        games.into()
    }

    fn plan(plays: &str, free: u64, bytes: u64, own: &str) -> Plan {
        let game = GameId::new(own);
        let need = Need {
            unpacked: &unpacked(),
            plays: &Plays::from_text(plays),
            space: Space {
                limit: 300 * MB,
                free,
                share: 8,
            },
            promised: 0,
            bytes,
            keep: vec![&game],
            own: Vec::new(),
            returned: 0,
        };
        need.plan()
    }

    fn names(plan: &Plan) -> Vec<&str> {
        plan.games.iter().map(GameId::as_str).collect()
    }

    const PLAYS: &str = "p\t51200\nt2\t0\t1\tgb/A\nt1\t0\t1\tgb/C\nt1\t0\t1\tgb/B\n";

    #[test]
    fn nothing_goes_while_there_is_room() {
        assert!(plan("", 999 * MB, 96 * MB, "").is_free());
        assert!(plan("", 164 * MB, 96 * MB, "").is_free());
    }

    #[test]
    fn games_played_once_go_before_favourites() {
        assert_eq!(names(&plan(PLAYS, 999 * MB, 120 * MB, "")), ["gb/C"]);
        // Those left take no more than their share, so the favourite is next.
        let more = plan(PLAYS, 999 * MB, 160 * MB, "");
        assert_eq!(names(&more), ["gb/C", "gb/A"]);
        assert_eq!(more.over, 64 * MB);
        // A game does not make way for itself.
        assert_eq!(names(&plan(PLAYS, 999 * MB, 120 * MB, "gb/C")), ["gb/B"]);
    }

    #[test]
    fn a_full_drive_counts_as_well_as_the_limit() {
        assert_eq!(names(&plan("", 64 * MB, 90 * MB, "")), ["gb/A"]);
        assert!(!plan("", 999 * MB, 400 * MB, "").fits);
    }

    #[test]
    fn the_games_own_discs_go_last() {
        let own = GameId::new("gb/A");
        let mut need = Need {
            unpacked: &unpacked(),
            plays: &Plays::default(),
            space: Space {
                limit: 300 * MB,
                free: 999 * MB,
                share: 8,
            },
            promised: 0,
            bytes: 216 * MB,
            keep: vec![&own],
            own: vec![(1, 100 * MB)],
            returned: 0,
        };
        let plan = need.plan();
        assert_eq!((names(&plan).len(), plan.discs.len()), (2, 1));
        assert!(plan.fits);
        need.own.clear();
        assert!(!need.plan().fits);
        need.returned = 100 * MB;
        assert!(need.plan().fits, "another version takes its place");
    }

    #[test]
    fn favourites_are_last_in_order() {
        let plays = Plays::from_text(PLAYS);
        let order = plays.in_order(&unpacked());
        assert_eq!(
            order.iter().map(GameId::as_str).collect::<Vec<_>>(),
            ["gb/C", "gb/B", "gb/A"]
        );
    }
}
