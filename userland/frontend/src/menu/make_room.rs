//! Asking before anything goes: other games to make room, or the version that is there now.

use super::Screen;
use super::page::{
    Cursor, Page, Pressed, Step, and, ask, capital, hint, hints, minutes, plain, time_in_words,
};
use super::room::Plan;
use super::storage::StoragePage;
use super::unpacking::Want;
use super::versions::VersionsPage;
use super::view::{AskView, Body, ListRow, Row, RowsView};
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
    /// Giving unpacked games less space: this share of the card.
    Shrink(u64),
}

/// Unpacks a disc, or asks first if anything has to go.
pub(crate) fn start(world: &mut World, want: Want) -> Step {
    if world.plan(&want).is_free() && world.replaced_by(&want).is_none() {
        Purpose::Unpack(want).fulfil(world)
    } else {
        Step::open(Screen::Room(RoomPage::new(Purpose::Unpack(want))))
    }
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
            Self::Shrink(share) => world.plan_to_shrink(limit_for(world, *share)),
        }
    }

    /// Does what the room was wanted for. Whatever has to go for it goes now.
    pub(crate) fn fulfil(self, world: &mut World) -> Step {
        match self {
            Self::Unpack(want) => {
                let game = want.game.clone();
                let screen = offers_versions(world, &want)
                    .then(|| Screen::Versions(VersionsPage::new(&game, world)));
                world.unpack(want);
                Step::ToGame(screen.map(Box::new))
            }
            Self::Shrink(share) => {
                for game in self.plan(world).games {
                    world.remove(&game, None);
                }
                set_share(world, share);
                Step::ToSettings
            }
        }
    }

    /// `this game` or `disc 2`, for the middle of a sentence.
    pub(crate) fn what(&self, world: &World) -> String {
        match self {
            Self::Unpack(want) if count_of(world, want) > 1 => format!("disc {}", want.disc),
            Self::Unpack(_) => "this game".to_owned(),
            Self::Shrink(share) => space_text(world, *share),
        }
    }

    fn title(&self, world: &World) -> String {
        match self {
            Self::Unpack(want) => {
                let game = world.game(&want.game);
                game.map_or_else(String::new, |game| game.title.clone())
            }
            Self::Shrink(_) => "Settings".to_owned(),
        }
    }
}

fn count_of(world: &World, want: &Want) -> u8 {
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
    text::size(limit_for(world, share))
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
        && let Some(busy) = busy_games(world, Some(want))
    {
        return busy;
    }
    let (size, limit) = (text::size(size), text::size(limit));
    format!("It takes {size}, but unpacked games may only use {limit}.")
}

/// Says which games are being unpacked, apart from the one that needs room.
fn busy_games(world: &World, want: Option<&Want>) -> Option<String> {
    let jobs = world.jobs.iter().map(|job| &job.want.game);
    let others: Vec<_> = jobs
        .filter(|game| Some(*game) != want.map(|want| &want.game))
        .filter_map(|id| world.game(id))
        .collect();
    match &*others {
        [] => None,
        [game] => Some(format!("{} is unpacking and needs the space.", game.title)),
        _ => Some("Other games are unpacking and need the space.".to_owned()),
    }
}

/// The names of what goes. More than fit in a sentence are only counted.
fn leaving(world: &World, plan: &Plan) -> String {
    let mut parts = Vec::new();
    if is_long(world, plan) {
        parts.push(text::games(plan.games.len()));
    } else {
        parts.extend(names(world, plan));
    }
    let discs: Vec<_> = plan.discs.iter().map(u8::to_string).collect();
    match &*discs {
        [] => {}
        [disc] => parts.push(format!("disc {disc}")),
        discs => parts.push(format!("discs {}", and(discs))),
    }
    and(&parts)
}

fn names(world: &World, plan: &Plan) -> Vec<String> {
    let games = plan.games.iter().filter_map(|id| world.game(id));
    games.map(|game| game.title.clone()).collect()
}

/// Whether there are too many names for a sentence. A list has them then.
fn is_long(world: &World, plan: &Plan) -> bool {
    plan.games.len() > 2 || and(&names(world, plan)).chars().count() > 45
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    No,
    Yes,
    StopOthers,
    /// Give unpacked games this share of the card.
    GiveMore(u64),
    Choose,
}

/// The question itself.
#[derive(Clone, Debug)]
pub(crate) struct RoomPage {
    purpose: Purpose,
    cursor: Cursor,
}

impl RoomPage {
    pub(crate) fn new(purpose: Purpose) -> Self {
        let cursor = Cursor::default();
        Self { purpose, cursor }
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let answers = self.answers(world);
        match self.cursor.press(key, answers.len()) {
            Pressed::Back => Step::Back,
            Pressed::Moved => Step::Stay,
            Pressed::Other(key) => {
                let plan = self.purpose.plan(world);
                if key == Key::Y && plan.fits && is_long(world, &plan) {
                    let list = LeavingPage::new(&self.purpose);
                    return Step::open(Screen::Leaving(list));
                }
                Step::Stay
            }
            Pressed::Chosen(place) => match answers.get(place) {
                Some((answer, _)) => self.answered(*answer, world),
                None => Step::Stay,
            },
        }
    }

    fn answered(&self, answer: Answer, world: &mut World) -> Step {
        match answer {
            Answer::No => return Step::Back,
            Answer::Yes => {}
            Answer::Choose => {
                let page = StoragePage::to_make_room(self.purpose.clone(), world);
                return Step::open(Screen::Storage(page));
            }
            Answer::StopOthers => {
                let Purpose::Unpack(want) = &self.purpose else {
                    return Step::Stay;
                };
                let jobs = world.jobs.iter().map(|job| job.want.game.clone());
                let others: Vec<_> = jobs.filter(|game| *game != want.game).collect();
                others.iter().for_each(|game| world.stop(game));
            }
            Answer::GiveMore(share) => set_share(world, share),
        }
        self.purpose.clone().fulfil(world)
    }

    fn answers(&self, world: &World) -> Vec<(Answer, Row)> {
        let plan = self.purpose.plan(world);
        let mut answers = match &self.purpose {
            Purpose::Unpack(want) => for_game(world, want, &plan),
            Purpose::Shrink(share) => for_space(world, *share, &plan),
        };
        if StoragePage::has_choice(&self.purpose, world) {
            answers.push((Answer::Choose, plain("Choose what to remove")));
        }
        answers
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let plan = self.purpose.plan(world);
        let (title, text) = match &self.purpose {
            Purpose::Unpack(want) => self.about_game(world, want, &plan),
            Purpose::Shrink(share) => about_space(world, *share, &plan),
        };
        let rows: Vec<_> = self
            .answers(world)
            .into_iter()
            .map(|(_, row)| row)
            .collect();
        let question = AskView {
            title,
            text,
            focus: self.cursor.within(rows.len()),
            rows,
        };
        let mut page = ask(&self.purpose.title(world), question);
        if plan.fits && is_long(world, &plan) {
            page.hints.push(hint("Y", "See games"));
        }
        page
    }

    fn about_game(&self, world: &World, want: &Want, plan: &Plan) -> (String, String) {
        let what = self.purpose.what(world);
        if !plan.fits {
            let mut text = why_no_room(world, want);
            if self.answers(world).len() < 2 {
                text += " This card is too small for it.";
            }
            return (format!("Not enough room for {what}"), text);
        }
        let leaving = capital(&leaving(world, plan));
        if world.replaced_by(want).is_some() {
            let text = about_replacing(world, want, &leaving);
            return ("Replace the version you have?".to_owned(), text);
        }
        let text = if leaving.is_empty() {
            "There is room for it now.".to_owned()
        } else {
            format!("{leaving} will go back to the archive. Your saves are kept.")
        };
        (format!("Make room for {what}?"), text)
    }
}

fn about_space(world: &World, share: u64, plan: &Plan) -> (String, String) {
    let space = space_text(world, share);
    if !plan.fits {
        let text = busy_games(world, None).unwrap_or_default();
        return (format!("{space} isn’t enough right now"), text);
    }
    let leaving = capital(&leaving(world, plan));
    let text = if leaving.is_empty() {
        "Everything fits.".to_owned()
    } else {
        format!("{leaving} will go back to the archive.")
    };
    (
        format!("Use {space} for unpacked games?"),
        text + " Your saves are kept.",
    )
}

/// The labels of the version that is there and of the one that is wanted.
fn labels<'a>(world: &'a World, want: &Want) -> Option<(&'a str, &'a str)> {
    let game = world.game(&want.game)?;
    let label = |place: usize| Some(&*game.versions.get(place)?.traits.label);
    let now = label(world.replaced_by(want)?.version)?;
    Some((now, label(game.version_named(&want.version)?)?))
}

fn about_replacing(world: &World, want: &Want, leaving: &str) -> String {
    let (now, wanted) = labels(world, want).unwrap_or_default();
    let discs = match world.unpacked_discs(&want.game).len() {
        0 | 1 => String::new(),
        count => format!(" and its {count} unpacked discs"),
    };
    let time = time_in_words(world.seconds_for(want));
    let others = if leaving.is_empty() {
        String::new()
    } else {
        format!(" {leaving} will go back to the archive to make room.")
    };
    format!(
        "{now}{discs} will be removed from storage. {wanted} then takes {time} to unpack.{others} Your saves are kept."
    )
}

fn for_game(world: &World, want: &Want, plan: &Plan) -> Vec<(Answer, Row)> {
    if let Some((now, wanted)) = labels(world, want).filter(|_| plan.fits) {
        return vec![
            (Answer::No, plain(format!("Keep {now}"))),
            (Answer::Yes, plain(format!("Replace with {wanted}"))),
        ];
    }
    let mut answers = vec![(Answer::No, plain("Not now"))];
    if plan.fits {
        answers.push((Answer::Yes, plain("Make room and unpack")));
        return answers;
    }
    let jobs = world.jobs.iter().filter(|job| job.want.game != want.game);
    let others: Vec<_> = jobs.collect();
    if !others.is_empty() && world.plan_alone(want).fits {
        let label = match (&*others, busy_name(world, want)) {
            ([_], Some(name)) => format!("Stop unpacking {name}"),
            _ => "Stop unpacking the other games".to_owned(),
        };
        answers.push((Answer::StopOthers, plain(label)));
    }
    let larger = SHARES
        .iter()
        .filter(|share| **share < world.storage.space.share);
    let fits = |share: &&u64| world.plan_within(want, limit_for(world, **share)).fits;
    if let Some(share) = larger.copied().collect::<Vec<_>>().iter().find(fits) {
        let label = format!("Give unpacked games {}", space_text(world, *share));
        let row = Row::new(label, format!("1/{share} of the card"));
        answers.push((Answer::GiveMore(*share), row));
    }
    answers
}

fn busy_name(world: &World, want: &Want) -> Option<String> {
    let mut jobs = world.jobs.iter().map(|job| &job.want.game);
    let other = jobs.find(|game| **game != want.game)?;
    Some(world.game(other)?.title.clone())
}

fn for_space(world: &World, share: u64, plan: &Plan) -> Vec<(Answer, Row)> {
    if !plan.fits {
        return vec![(Answer::No, plain("Not now"))];
    }
    let now = text::size(world.storage.space.limit);
    vec![
        (Answer::No, plain(format!("Keep {now}"))),
        (
            Answer::Yes,
            plain(format!("Change to {}", space_text(world, share))),
        ),
    ]
}

/// The list of games that would go.
#[derive(Clone, Debug)]
pub(crate) struct LeavingPage {
    purpose: Purpose,
    cursor: Cursor,
}

impl LeavingPage {
    fn new(purpose: &Purpose) -> Self {
        let (purpose, cursor) = (purpose.clone(), Cursor::default());
        Self { purpose, cursor }
    }

    pub(crate) fn press(&mut self, key: Key, world: &World) -> Step {
        let count = self.rows(world).len();
        match self.cursor.press(key, count) {
            Pressed::Back => Step::Back,
            Pressed::Chosen(_) | Pressed::Moved | Pressed::Other(_) => Step::Stay,
        }
    }

    fn rows(&self, world: &World) -> Vec<ListRow> {
        let plan = self.purpose.plan(world);
        let size = |id| {
            let unpacked = world.storage.unpacked.get(id);
            text::size(unpacked.map_or(0, crate::library::unpacked::Unpacked::size))
        };
        let games = plan.games.iter().filter_map(|id| world.game(id));
        let games = games.map(|game| ListRow::new(game.title.clone(), size(&game.id)));
        let discs = plan.discs.iter();
        games
            .chain(discs.map(|disc| ListRow::new(format!("Disc {disc}"), "")))
            .collect()
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let rows = self.rows(world);
        let hints = hints("").split_off(1);
        Page {
            title: "Making room".to_owned(),
            aside: Some(self.purpose.title(world)),
            body: Body::Rows(RowsView {
                focus: self.cursor.within(rows.len()),
                rows,
                note: "Back to the archive. Your saves are kept.".to_owned(),
                bar: None,
            }),
            hints,
        }
    }
}

/// Remembers which version of a game the user wants.
pub(crate) fn choose_version(world: &mut World, game: &Game, version: &str) {
    world
        .settings
        .set(Topic::Version, game.id.as_str(), version);
}

/// What the row to unpack a disc says about the time.
pub(crate) fn unpacking_time(world: &World, want: &Want) -> String {
    minutes(world.seconds_for(want), "Ready in seconds")
}

#[cfg(test)]
mod tests {
    use super::super::try_out::TryOut;

    const TO_ALPHA: &str = "DOWN A A";
    const TO_TRIP: &str = "DOWN RIGHT A A";

    #[test]
    fn nothing_goes_without_a_yes() {
        let mut menus = TryOut::new(100, &[("snes/Beta", 1, 90)]);
        menus.press(TO_ALPHA).press("A").shows(&[
            "Make room for this game?",
            "Beta will go back to the archive. Your saves are kept.",
            "> Not now",
        ]);
        assert!(menus.asked().is_empty());
        menus.press("A").shows(&["> Unpack"]);
        menus.press("A DOWN A").shows(&["Unpacking, 0%"]);
        assert_eq!(
            menus.asked(),
            ["remove snes/Beta", "unpack snes/Alpha Alpha (U) [!] disc 1"]
        );
        assert!(menus.task.as_ref().unwrap().keep.is_empty());
    }

    #[test]
    fn what_goes_can_be_chosen() {
        let unpacked = [("snes/Beta", 1, 40), ("gb/Card", 1, 50)];
        let mut menus = TryOut::new(100, &unpacked);
        menus.press(TO_ALPHA).press("A DOWN DOWN A").shows(&[
            "Make room for this game | 24 MB to clear",
            "> Card | 50 MB",
            "  Beta | 40 MB",
        ]);
        menus.press("DOWN A").shows(&[
            "Remove this game from storage?",
            "This frees 40 MB, enough for this game.",
            "Remove it and unpack",
        ]);
        menus.press("DOWN A").shows(&["Alpha", "Unpacking, 0%"]);
        assert_eq!(
            menus.asked(),
            ["remove snes/Beta", "unpack snes/Alpha Alpha (U) [!] disc 1"]
        );
        assert_eq!(menus.task.as_ref().unwrap().keep.len(), 1);
    }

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
        ]);
        menus.press("DOWN A");
        assert_eq!(menus.asked(), ["stop", "unpack psx/Trip Trip (USA) disc 1"]);
    }

    #[test]
    fn the_games_own_discs_go_last() {
        let mut menus = TryOut::new(210, &[("psx/Trip", 2, 100)]);
        menus.press(TO_TRIP).press("DOWN A DOWN DOWN A");
        menus.shows(&[
            "Make room for disc 3?",
            "Disc 1 will go back to the archive.",
        ]);
        menus.press("DOWN A");
        assert_eq!(
            menus.asked(),
            [
                "remove psx/Trip disc 1",
                "unpack psx/Trip Trip (USA) disc 3"
            ]
        );
    }

    #[test]
    fn less_space_is_asked_if_games_have_to_go() {
        let mut menus = TryOut::new(100, &[("snes/Beta", 1, 80)]);
        menus
            .press("Y DOWN DOWN DOWN DOWN")
            .shows(&["> Space for unpacked games | 100 MB, 1/8 of the card"]);
        menus.press("LEFT").shows(&[
            "Use 50 MB for unpacked games?",
            "Beta will go back to the archive.",
        ]);
        menus
            .press("DOWN A")
            .shows(&["> Space for unpacked games | 50 MB, 1/16 of the card"]);
        assert_eq!(menus.asked(), ["remove snes/Beta", "share 16"]);
        menus.press("A").shows(&["100 MB, 1/8"]);
        assert_eq!(menus.asked(), ["share 8"]);
    }
}
