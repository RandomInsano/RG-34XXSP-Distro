//! The versions of a game, by kind, with what the tags in their names mean.

use super::make_room::{choose_version, start};
use super::page::{Cursor, Page, Pressed, Step, hint, hints};
use super::unpacking::{Stage, Want};
use super::view::{Body, Hint, Row, VersionsView};
use super::world::{World, count_discs};
use crate::key::Key;
use crate::library::choice::is_hidden;
use crate::library::{Game, GameId, Initial, Version};
use crate::names::{Kind, read_notes};
use crate::text;

/// Versions given to be drawn, above the one with the focus and in all.
const ROWS_ABOVE: usize = 10;
const ROWS: usize = 30;
/// The most versions that L2 and R2 skip. Thousands may start with the same letter.
const SKIP: usize = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Hidden {
    #[default]
    Left,
    Shown,
}

#[derive(Clone, Debug)]
pub(crate) struct VersionsPage {
    game: GameId,
    hidden: Hidden,
    /// The place in the game's list of the version the buttons act on.
    at: usize,
}

/// The versions of one kind, by their places in the game's list.
struct Tab {
    kind: Kind,
    versions: Vec<usize>,
}

/// Those of one tab, or none if there is no such tab.
fn versions_of(tabs: &[Tab], tab: usize) -> &[usize] {
    tabs.get(tab).map_or(&[], |tab| &tab.versions)
}

const fn tab_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Release => "Releases",
        Kind::Translation => "Translations",
        Kind::Modified => "Modified",
        Kind::Problem => "Problems",
    }
}

impl VersionsPage {
    pub(crate) fn new(id: &GameId, world: &World) -> Self {
        let game = world.game(id);
        Self {
            game: id.clone(),
            hidden: Hidden::default(),
            at: game.map_or(0, |game| world.version_of(game)),
        }
    }

    pub(crate) fn place(&self) -> String {
        self.game.to_string()
    }

    fn tabs(&self, world: &World, game: &Game) -> Vec<Tab> {
        let used = world.version_of(game);
        let is_shown = |place: usize, version: &Version| {
            self.hidden == Hidden::Shown
                || place == used
                || !is_hidden(&version.traits, &world.preferences)
        };
        let mut tabs = Kind::ALL.map(|kind| Tab {
            kind,
            versions: Vec::new(),
        });
        // Popular games have thousands of versions, so they are gone through only once.
        for (place, version) in game.versions.iter().enumerate() {
            if is_shown(place, version)
                && let Some(tab) = tabs.iter_mut().find(|tab| tab.kind == version.traits.kind)
            {
                tab.versions.push(place);
            }
        }
        let tabs = tabs.into_iter();
        tabs.filter(|tab| !tab.versions.is_empty()).collect()
    }

    /// The tab and the place in it that the buttons act on.
    fn places(&self, tabs: &[Tab]) -> (usize, usize) {
        let mut found = tabs.iter().enumerate().filter_map(|(tab, versions)| {
            let mut versions = versions.versions.iter();
            Some((tab, versions.position(|place| *place == self.at)?))
        });
        found.next().unwrap_or_default()
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let library = world.library.clone();
        let Some(game) = library.game(&self.game) else {
            return Step::Back;
        };
        let tabs = self.tabs(world, game);
        let (tab, place) = self.places(&tabs);
        let versions = versions_of(&tabs, tab);
        let mut cursor = Cursor(place);
        match cursor.press(key, versions.len()) {
            Pressed::Back => return Step::Back,
            Pressed::Moved => {
                self.at = versions.get(cursor.0).copied().unwrap_or(self.at);
            }
            Pressed::Chosen(place) => {
                let version = versions
                    .get(place)
                    .and_then(|place| game.versions.get(*place));
                return version.map_or(Step::Stay, |version| choose(world, game, version));
            }
            Pressed::Other(Key::Y) => self.show_others(world, game),
            Pressed::Other(key @ (Key::L2 | Key::R2)) => {
                cursor.0 = skip(game, versions, place, key);
                self.at = versions.get(cursor.0).copied().unwrap_or(self.at);
            }
            Pressed::Other(key) => {
                let next = versions_of(&tabs, next_tab(key, tab, tabs.len()));
                self.at = next.first().copied().unwrap_or(self.at);
            }
        }
        Step::Stay
    }

    fn show_others(&mut self, world: &World, game: &Game) {
        self.hidden = match self.hidden {
            Hidden::Left => Hidden::Shown,
            Hidden::Shown => Hidden::Left,
        };
        let is_listed = |tab: &Tab| tab.versions.contains(&self.at);
        if !self.tabs(world, game).iter().any(is_listed) {
            self.at = world.version_of(game);
        }
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let Some(game) = world.game(&self.game) else {
            return super::game::GamePage::new(&self.game).page(world);
        };
        let hidden = game.versions.iter();
        let hidden = hidden.filter(|version| is_hidden(&version.traits, &world.preferences));
        let hidden = hidden.count();
        let aside = match world.job(&game.id) {
            Some(job) => match world.stage(job) {
                Stage::Waiting => "Waiting to unpack".to_owned(),
                Stage::Underway(percent) => format!("Unpacking {percent}%"),
            },
            None if world.storage.unpacked.contains_key(&game.id) => "Ready".to_owned(),
            None if world.plays_as_it_is(game) => String::new(),
            None => "Not unpacked yet".to_owned(),
        };
        let mut view = self.view(world, game);
        let hints = self.hints(hidden, view.total);
        if hidden > 0 && self.hidden == Hidden::Left {
            view.hidden = format!("{} hidden by your version settings", text::count(hidden));
        }
        Page {
            title: game.title.clone(),
            aside: Some(aside),
            body: Body::Versions(view),
            hints,
        }
    }

    fn hints(&self, hidden: usize, listed: usize) -> Vec<Hint> {
        let mut hints = hints("Use this");
        if hidden > 0 {
            let effect = match self.hidden {
                Hidden::Left => format!("Show {hidden} hidden"),
                Hidden::Shown => format!("Hide {hidden}"),
            };
            hints.push(hint("Y", effect));
        }
        if listed > ROWS {
            hints.push(hint("L2 R2", "Skip"));
        }
        hints
    }

    fn view(&self, world: &World, game: &Game) -> VersionsView {
        let tabs = self.tabs(world, game);
        let (tab, focus) = self.places(&tabs);
        let versions = versions_of(&tabs, tab);
        let first = focus.saturating_sub(ROWS_ABOVE);
        let tab_names = tabs
            .iter()
            .map(|tab| format!("{} {}", tab_name(tab.kind), tab.versions.len()));
        let is_there = world.storage.unpacked.contains_key(&game.id);
        VersionsView {
            percent: match world.job(&game.id) {
                Some(job) => job.percent(),
                None if is_there => 100,
                None => 0,
            },
            tabs: tab_names.collect(),
            tab,
            total: versions.len(),
            first,
            rows: rows(world, game, versions.iter().skip(first)),
            focus,
            hidden: String::new(),
            notes: notes(game, self.at),
        }
    }
}

/// The first of these versions.
fn rows<'a>(world: &World, game: &Game, places: impl Iterator<Item = &'a usize>) -> Vec<Row> {
    let best = world.best_of(game);
    let row = |place: &usize| {
        let version = game.versions.get(*place)?;
        let badge = badge(world, game, (*place, version), best);
        Some(Row::new(version.traits.label.clone(), badge))
    };
    places.take(ROWS).filter_map(row).collect()
}

fn notes(game: &Game, place: usize) -> Vec<(String, String)> {
    let version = game.versions.get(place);
    let notes = version.map_or_else(Vec::new, |version| read_notes(&version.name));
    notes
        .into_iter()
        .map(|note| (note.tag, note.text))
        .collect()
}

/// The place where the versions with another first letter start: the next ones, or with L2 those before.
fn skip(game: &Game, versions: &[usize], place: usize, key: Key) -> usize {
    let letter = |place: usize| {
        let version = game.versions.get(*versions.get(place)?)?;
        Some(Initial::of(&version.name))
    };
    if key == Key::R2 {
        let last = versions.len().saturating_sub(1);
        let end = place.saturating_add(SKIP).min(last);
        let mut later = place..end;
        later
            .find(|later| letter(*later) != letter(place))
            .unwrap_or(end)
    } else {
        let before = place.saturating_sub(1);
        let mut earlier = (place.saturating_sub(SKIP)..before).rev();
        let other = earlier.find(|earlier| letter(*earlier) != letter(before));
        other.map_or(place.saturating_sub(SKIP), |other| other.saturating_add(1))
    }
}

/// After the last tab comes the first.
fn next_tab(key: Key, tab: usize, count: usize) -> usize {
    if key == Key::Left || key == Key::L1 {
        tab.checked_sub(1).unwrap_or(count.saturating_sub(1))
    } else if key == Key::Right || key == Key::R1 {
        let next = tab.saturating_add(1);
        if next < count { next } else { 0 }
    } else {
        usize::MAX
    }
}

fn badge(
    world: &World,
    game: &Game,
    (place, version): (usize, &Version),
    best: usize,
) -> &'static str {
    let unpacked = world.storage.unpacked.get(&game.id);
    if unpacked.is_some_and(|unpacked| unpacked.version == place) {
        "Unpacked"
    } else if place == best {
        "Best match"
    } else if version.traits.is_verified {
        "Verified"
    } else {
        ""
    }
}

/// Uses a version. Only one is kept: if another is unpacked or on its way, this one takes its place.
fn choose(world: &mut World, game: &Game, version: &Version) -> Step {
    let id = &game.id;
    let is_used = world.used_version(game).map(|used| &used.name) == Some(&version.name);
    let (disc, _) = world.disc_of(game);
    let want = |disc| Want {
        game: id.clone(),
        version: version.name.clone(),
        disc,
        save: None,
    };
    if !is_used && world.storage.unpacked.contains_key(id) {
        return start(world, want(1));
    }
    choose_version(world, game, &version.name);
    world.troubles.remove(id);
    if !is_used && world.job(id).is_some() {
        world.stop(id);
        return start(world, want(disc.min(count_discs(version))));
    }
    Step::ToGame(None)
}

#[cfg(test)]
mod tests {
    use super::super::try_out::TryOut;
    use super::super::view::Body;
    use super::{Key, skip};
    use crate::library::build::build;
    use crate::library::index::parse;

    const TO_CARD: &str = "RIGHT A A";

    #[test]
    fn versions_are_offered_while_the_best_is_unpacked() {
        let mut menus = TryOut::new(1000, &[]);
        menus.press(TO_CARD).shows(&[
            "USA, version 1.1, best of 4 versions",
            "Choose version | 4 available",
        ]);
        menus.press("A").shows(&[
            "Card | Unpacking 0%",
            "Releases 2 | Translations 1 0",
            "> USA, version 1.1 | Best match",
            "1 hidden by your version settings",
            "Y Show 1 hidden",
        ]);
        assert_eq!(menus.asked(), ["unpack gb/Card Card (U) (V1.1) [!] disc 1"]);
        menus
            .press("A")
            .shows(&["> Start when ready", "USA, version 1.1\n"]);
        assert!(menus.asked().is_empty());
    }

    #[test]
    fn another_version_replaces_the_one_on_its_way() {
        let mut menus = TryOut::new(1000, &[]);
        menus
            .press(TO_CARD)
            .press("A R1")
            .shows(&["> Spanish translation", "[T+Spa]"]);
        menus
            .press("A")
            .shows(&["Unpacking, 0%", "Spanish translation"]);
        assert_eq!(
            menus.asked(),
            ["stop", "unpack gb/Card Card (J) [T+Spa] disc 1"]
        );
    }

    #[test]
    fn replacing_an_unpacked_version_is_asked_first() {
        let mut menus = TryOut::new(1000, &[("gb/Card", 1, 30)]);
        menus
            .press(TO_CARD)
            .press("DOWN A")
            .shows(&["> USA, version 1.0 | Unpacked"]);
        menus.press("DOWN A").shows(&[
            "Replace the version you have?",
            "USA, version 1.0 will be removed from storage. USA, version 1.1 then takes a few seconds to unpack.",
            "> Keep USA, version 1.0",
        ]);
        menus
            .press("DOWN A")
            .shows(&["Unpacking, 0%", "USA, version 1.1"]);
        assert_eq!(
            menus.asked(),
            [
                "remove gb/Card",
                "unpack gb/Card Card (U) (V1.1) [!] disc 1"
            ]
        );
    }

    #[test]
    fn hidden_versions_can_be_shown() {
        let mut menus = TryOut::new(1000, &[]);
        menus.press(TO_CARD).press("DOWN A Y LEFT");
        menus.shows(&["Problems 1 2", "> USA, bad dump", "Y Hide 1"]);
        menus.press("Y").shows(&["> USA, version 1.1"]);
    }

    #[test]
    fn of_thousands_only_those_near_the_focus_are_described() {
        let mut menus = TryOut::with_versions(5000);
        menus.press("DOWN A A DOWN A");
        let rows = |menus: &TryOut| {
            let Body::Versions(view) = menus.menus.view().body else {
                panic!("not the versions");
            };
            (view.total, view.first, view.rows.len(), view.focus)
        };
        assert_eq!(rows(&menus), (5000, 4989, 11, 4999));
        menus.shows(&["Releases 5000", "> USA, version 1.5999 | Best match"]);
        menus.press(&"UP ".repeat(40));
        assert_eq!(rows(&menus), (5000, 4949, 30, 4959));
        menus.shows(&["> USA, version 1.5959\n"]);
        menus.shows(&["L2 R2 Skip"]);
        menus.press("L2").shows(&["> USA, version 1.5859\n"]);
        menus.press("R2 R2").shows(&["> USA, version 1.5999 |"]);
        menus.press(&"L2 ".repeat(51));
        assert_eq!(rows(&menus), (5000, 0, 30, 0));
    }

    #[test]
    fn long_lists_are_skipped_through_by_letter() {
        let names = ["Ape", "Ape 2", "Bee", "Cat", "Cat 2", "Cat 3"];
        let hacks = names.map(|name| format!("M\t1\t1\t0\t{name} (W Hack).sfc\n"));
        let index = "library 1\nF\tsnes\t1\t1\troms/snes/Many.7z\n".to_owned() + &hacks.concat();
        let library = build(parse(&index));
        let game = &library.games()[0];
        let versions: Vec<_> = (0..game.versions.len()).collect();
        let from = |key| [0, 1, 2, 3, 4, 5].map(|place| skip(game, &versions, place, key));
        assert_eq!(from(Key::R2), [2, 2, 3, 5, 5, 5]);
        assert_eq!(from(Key::L2), [0, 0, 0, 2, 3, 3]);
        assert_eq!(skip(game, &[], 0, Key::R2), 0);
    }
}
