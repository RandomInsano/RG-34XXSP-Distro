//! What happens before something is unpacked, or unpacked games get less space: nothing goes without a yes.

use super::Screen;
use super::page::{Cursor, Page, Pressed, Step, ask, minutes, plain, time_in_words};
use super::room::Plan;
use super::room_list::{RoomPage, units};
use super::unpacking::Want;
use super::versions::VersionsPage;
use super::view::{AskView, Row};
use super::world::{World, count_discs};
use crate::key::Key;
use crate::library::Game;
use crate::settings::{History, Topic};
use crate::text;

/// The card's size divided by each of these is a choice for the space, the smallest first.
pub(crate) const SHARES: [u64; 4] = [16, 8, 4, 2];

/// What the room is for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Purpose {
    Unpack(Want),
    /// Giving unpacked games another space: this share of the card.
    Share(u64),
}

/// Unpacks a disc, or asks first if anything has to go.
pub(crate) fn start(world: &mut World, want: Want) -> Step {
    if world.replaced_by(&want).is_some() {
        return Step::open(Screen::Swap(SwapPage::new(want)));
    }
    Purpose::Unpack(want).go_on(world)
}

/// Whether to offer the other versions while the best one is being unpacked: only the first time.
fn offers_versions(world: &World, want: &Want) -> bool {
    let is_new = |game: &Game| {
        let mut cleared = world.settings.list(History::Cleared);
        game.versions.len() > 1
            && !world.is_version_chosen(game)
            && !cleared.any(|id| id == game.id.as_str())
    };
    world.preferences.asks_for_version
        && want.save.is_none()
        && !world.storage.unpacked.contains_key(&want.game)
        && world.game(&want.game).is_some_and(is_new)
}

impl Purpose {
    pub(crate) fn plan(&self, world: &World) -> Plan {
        match self {
            Self::Unpack(want) => world.plan(want),
            Self::Share(share) => world.plan_to_shrink(limit_for(world, *share)),
        }
    }

    /// Does what the room is wanted for if there is enough, and leads to where that is made if not.
    pub(crate) fn go_on(self, world: &mut World) -> Step {
        let plan = self.plan(world);
        if plan.is_free() {
            return self.fulfil(world);
        }
        Step::open(match self {
            Self::Unpack(want) if !plan.fits => Screen::Short(ShortPage::new(want)),
            purpose @ (Self::Unpack(_) | Self::Share(_)) => Screen::Room(RoomPage::new(purpose)),
        })
    }

    /// Nothing has to go for it any more.
    fn fulfil(self, world: &mut World) -> Step {
        match self {
            Self::Unpack(want) => {
                let game = want.game.clone();
                let screen = offers_versions(world, &want)
                    .then(|| Screen::Versions(VersionsPage::new(&game, world)));
                world.unpack(want);
                Step::ToGame(screen.map(Box::new))
            }
            Self::Share(share) => {
                set_share(world, share);
                Step::ToSettings
            }
        }
    }
}

/// `this game` or `disc 2`, for the middle of a sentence.
fn what(world: &World, want: &Want) -> String {
    if count_of(world, want) > 1 {
        format!("disc {}", want.disc)
    } else {
        "this game".to_owned()
    }
}

pub(crate) fn title_of(world: &World, want: &Want) -> String {
    let game = world.game(&want.game);
    game.map_or_else(String::new, |game| game.title.clone())
}

pub(crate) fn count_of(world: &World, want: &Want) -> u8 {
    let game = world.game(&want.game);
    let version = game.and_then(|game| game.versions.get(game.version_named(&want.version)?));
    version.map_or(1, count_discs)
}

/// The space that a share of the card gives.
pub(crate) fn limit_for(world: &World, share: u64) -> u64 {
    let space = world.storage.space;
    let card = space.limit.saturating_mul(space.share);
    card.checked_div(share).unwrap_or(space.limit)
}

pub(crate) fn space_text(world: &World, share: u64) -> String {
    text::size(limit_for(world, share)).replace(".0 ", " ")
}

pub(crate) fn set_share(world: &mut World, share: u64) {
    world.storage.space.limit = limit_for(world, share);
    world.storage.space.share = share;
    world
        .requests
        .push(super::request::Request::SetShare(share));
}

/// Why it would not even fit if every other game went.
pub(crate) fn why_no_room(world: &World, want: &Want) -> String {
    let limit = world.storage.space.limit;
    let size = world.size_for(want);
    if size <= limit
        && let Some(busy) = busy_games(world, want)
    {
        return busy;
    }
    let (size, limit) = (text::size(size), text::size(limit));
    format!("It takes {size}, but unpacked games may only use {limit}.")
}

/// The other games that are being unpacked.
fn others<'a>(world: &'a World, want: &Want) -> Vec<&'a Game> {
    let jobs = world.jobs.iter().map(|job| &job.want.game);
    jobs.filter(|game| **game != want.game)
        .filter_map(|id| world.game(id))
        .collect()
}

fn busy_games(world: &World, want: &Want) -> Option<String> {
    match &*others(world, want) {
        [] => None,
        [game] => Some(format!("{} is unpacking and needs the space.", game.title)),
        _ => Some("Other games are unpacking and need the space.".to_owned()),
    }
}

/// Asks whether another version may take the place of the one that is there.
#[derive(Clone, Debug)]
pub(crate) struct SwapPage {
    want: Want,
    cursor: Cursor,
}

impl SwapPage {
    fn new(want: Want) -> Self {
        let cursor = Cursor::default();
        Self { want, cursor }
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        match self.cursor.press(key, 2) {
            Pressed::Chosen(0) | Pressed::Back => Step::Back,
            Pressed::Chosen(_) => Purpose::Unpack(self.want.clone()).go_on(world),
            Pressed::Moved | Pressed::Other(_) => Step::Stay,
        }
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let want = &self.want;
        let (now, wanted) = labels(world, want).unwrap_or_default();
        let discs = match world.unpacked_discs(&want.game).len() {
            0 | 1 => String::new(),
            count => format!(" and its {count} unpacked discs"),
        };
        let time = time_in_words(world.seconds_for(want));
        let question = AskView {
            title: "Replace the version you have?".to_owned(),
            text: format!(
                "{now}{discs} will be removed from storage. {wanted} then takes {time} to unpack. Your saves are kept."
            ),
            rows: vec![
                plain(format!("Keep {now}")),
                plain(format!("Replace with {wanted}")),
            ],
            focus: self.cursor.within(2),
        };
        ask(&title_of(world, want), question)
    }
}

/// The labels of the version that is there and of the one that is wanted.
fn labels<'a>(world: &'a World, want: &Want) -> Option<(&'a str, &'a str)> {
    let game = world.game(&want.game)?;
    let label = |place: usize| Some(&*game.versions.get(place)?.traits.label);
    let now = label(world.replaced_by(want)?.version)?;
    Some((now, label(game.version_named(&want.version)?)?))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    NotNow,
    StopOthers,
    /// Give unpacked games this share of the card.
    GiveMore(u64),
    Choose,
}

/// Not even everything that may go by itself would be enough.
#[derive(Clone, Debug)]
pub(crate) struct ShortPage {
    want: Want,
    cursor: Cursor,
}

impl ShortPage {
    fn new(want: Want) -> Self {
        let cursor = Cursor::default();
        Self { want, cursor }
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let ways = self.ways(world);
        let way = match self.cursor.press(key, ways.len()) {
            Pressed::Back => return Step::Back,
            Pressed::Moved | Pressed::Other(_) => return Step::Stay,
            Pressed::Chosen(place) => ways.get(place).map(|(way, _)| *way),
        };
        let purpose = Purpose::Unpack(self.want.clone());
        match way {
            None | Some(Way::NotNow) => return Step::Back,
            Some(Way::Choose) => return Step::open(Screen::Room(RoomPage::new(purpose))),
            Some(Way::StopOthers) => {
                let others = others(world, &self.want).into_iter();
                let others: Vec<_> = others.map(|game| game.id.clone()).collect();
                others.iter().for_each(|game| world.stop(game));
            }
            Some(Way::GiveMore(share)) => set_share(world, share),
        }
        purpose.go_on(world)
    }

    fn ways(&self, world: &World) -> Vec<(Way, Row)> {
        let want = &self.want;
        let mut ways = vec![(Way::NotNow, plain("Not now"))];
        let others = others(world, want);
        if !others.is_empty() && world.plan_alone(want).fits {
            let label = match &*others {
                [game] => format!("Stop unpacking {}", game.title),
                _ => "Stop unpacking the other games".to_owned(),
            };
            ways.push((Way::StopOthers, plain(label)));
        }
        let now = world.storage.space.share;
        let mut larger = SHARES.into_iter().filter(|share| *share < now);
        if let Some(share) =
            larger.find(|share| world.plan_within(want, limit_for(world, *share)).fits)
        {
            let label = format!("Give unpacked games {}", space_text(world, share));
            let row = Row::new(label, format!("1/{share} of the card"));
            ways.push((Way::GiveMore(share), row));
        }
        let purpose = Purpose::Unpack(want.clone());
        let all = units(world, &purpose);
        let all = all
            .iter()
            .fold(0_u64, |sum, unit| sum.saturating_add(unit.size));
        if all >= purpose.plan(world).over {
            ways.push((Way::Choose, plain("Choose what to remove")));
        }
        ways
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let ways = self.ways(world);
        let mut text = why_no_room(world, &self.want);
        if ways.len() < 2 {
            text += " This card is too small for it.";
        }
        let question = AskView {
            title: format!("Not enough room for {}", what(world, &self.want)),
            text,
            focus: self.cursor.within(ways.len()),
            rows: ways.into_iter().map(|(_, row)| row).collect(),
        };
        ask(&title_of(world, &self.want), question)
    }
}

/// Remembers which version of a game the user wants.
pub(crate) fn choose_version(world: &mut World, game: &Game, version: &str) {
    world
        .settings
        .set(Topic::Version, game.id.as_str(), version);
}

/// What the row to unpack a disc says about the time until it is there.
pub(crate) fn unpacking_time(world: &World, want: &Want) -> String {
    minutes(world.seconds_until_ready(want), "Ready in seconds")
}

#[cfg(test)]
mod tests {
    use super::super::try_out::TryOut;

    const TO_ALPHA: &str = "DOWN A A";
    const TO_TRIP: &str = "DOWN RIGHT A A";

    #[test]
    fn more_space_helps_when_nothing_else_does() {
        let mut menus = TryOut::new(60, &[]);
        menus.press(TO_TRIP).shows(&[
            "There isn’t enough room yet. It takes 100 MB, but unpacked games may only use 60 MB.",
        ]);
        menus.press("A").shows(&[
            "Not enough room for disc 1",
            "Give unpacked games 120 MB | 1/4 of the card",
        ]);
        menus.press("DOWN A");
        assert_eq!(
            menus.asked(),
            ["share 4", "unpack psx/Trip Trip (USA) disc 1"]
        );
    }

    #[test]
    fn another_game_can_be_stopped() {
        let mut menus = TryOut::new(110, &[]);
        menus.press(TO_ALPHA).press("A B B RIGHT A A A");
        menus.shows(&[
            "Alpha is unpacking and needs the space.",
            "Stop unpacking Alpha",
            "Choose what to remove",
        ]);
        menus.press("DOWN A");
        assert_eq!(menus.asked(), ["stop", "unpack psx/Trip Trip (USA) disc 1"]);
    }
}
