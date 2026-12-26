//! The settings.

use super::Screen;
use super::console::language_names;
use super::languages::LanguagesPage;
use super::make_room::{Purpose, RoomPage, SHARES, set_share};
use super::page::{Cursor, Page, Pressed, Step, hints};
use super::view::{Body, ListRow, Row, RowsView};
use super::wifi::WifiPage;
use super::world::World;
use crate::key::Key;
use crate::settings::preferences::{PreferredRevision, Region, RestAfter};
use crate::text;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Setting {
    Wifi,
    Covers,
    Rest,
    Languages,
    Space,
    Region,
    Revision,
    Asks,
    Translations,
    Modified,
    Problems,
}

const SETTINGS: [(Setting, &str, &str); 11] = [
    (Setting::Wifi, "System", "Wi-Fi"),
    (Setting::Covers, "", "Download box art over Wi-Fi"),
    (Setting::Rest, "", "Rest the screen after"),
    (Setting::Languages, "", "Languages I read"),
    (Setting::Space, "", "Space for unpacked games"),
    (Setting::Region, "Version settings", "Preferred region"),
    (Setting::Revision, "", "Preferred revision"),
    (Setting::Asks, "", "Ask which version"),
    (Setting::Translations, "", "Show fan translations"),
    (Setting::Modified, "", "Show hacks, cheats and fixes"),
    (Setting::Problems, "", "Show bad and outdated copies"),
];

#[derive(Clone, Debug, Default)]
pub(crate) struct SettingsPage {
    cursor: Cursor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Next,
    Previous,
}

impl SettingsPage {
    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let direction = match self.cursor.press(key, SETTINGS.len()) {
            Pressed::Back => return Step::Back,
            Pressed::Chosen(_) | Pressed::Other(Key::Right) => Direction::Next,
            Pressed::Other(Key::Left) => Direction::Previous,
            Pressed::Moved | Pressed::Other(_) => return Step::Stay,
        };
        match SETTINGS.get(self.cursor.within(SETTINGS.len())) {
            Some((Setting::Languages, ..)) if key == Key::A => {
                Step::open(Screen::Languages(LanguagesPage::new(world)))
            }
            Some((Setting::Wifi, ..)) if key == Key::A => {
                Step::open(Screen::Wifi(WifiPage::new(world)))
            }
            Some((Setting::Languages | Setting::Wifi, ..)) | None => Step::Stay,
            Some((Setting::Space, ..)) => change_space(world, direction),
            Some((setting, ..)) => {
                change(*setting, direction, world);
                Step::Stay
            }
        }
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let row = |(setting, group, label): &(Setting, &'static str, &str)| ListRow {
            row: Row::new(*label, value(*setting, world)),
            group,
            ..ListRow::default()
        };
        let focus = self.cursor.within(SETTINGS.len());
        let effect = match SETTINGS.get(focus) {
            Some((Setting::Languages | Setting::Wifi, ..)) => "Open",
            Some(_) | None => "Change",
        };
        Page {
            title: "Settings".to_owned(),
            aside: None,
            body: Body::Rows(RowsView {
                rows: SETTINGS.iter().map(row).collect(),
                focus,
                ..RowsView::default()
            }),
            hints: hints(effect),
        }
    }
}

fn value(setting: Setting, world: &World) -> String {
    let preferences = &world.preferences;
    let is_on = match setting {
        Setting::Wifi => return world.wifi.summary(),
        Setting::Languages => return language_names(&preferences.languages, ", "),
        Setting::Space => {
            let space = world.storage.space;
            let limit = text::size(space.limit);
            return format!("{limit}, 1/{} of the card", space.share);
        }
        Setting::Rest => return preferences.rest_after.text(),
        Setting::Region => return preferences.region.name().to_owned(),
        Setting::Revision => {
            return match preferences.revision {
                PreferredRevision::Newest => "Newest",
                PreferredRevision::Original => "Original",
            }
            .to_owned();
        }
        Setting::Covers => preferences.downloads_covers,
        Setting::Asks => preferences.asks_for_version,
        Setting::Translations => preferences.shows.translations,
        Setting::Modified => preferences.shows.modified,
        Setting::Problems => preferences.shows.problems,
    };
    if is_on { "On" } else { "Off" }.to_owned()
}

fn change(setting: Setting, direction: Direction, world: &mut World) {
    world.prefer(|preferences| {
        let is_on = match setting {
            Setting::Wifi | Setting::Languages | Setting::Space => return,
            Setting::Rest => {
                preferences.rest_after = next(&RestAfter::ALL, &preferences.rest_after, direction);
                return;
            }
            Setting::Region => {
                preferences.region = next(&Region::ALL, &preferences.region, direction);
                return;
            }
            Setting::Revision => {
                preferences.revision = match preferences.revision {
                    PreferredRevision::Newest => PreferredRevision::Original,
                    PreferredRevision::Original => PreferredRevision::Newest,
                };
                return;
            }
            Setting::Covers => &mut preferences.downloads_covers,
            Setting::Asks => &mut preferences.asks_for_version,
            Setting::Translations => &mut preferences.shows.translations,
            Setting::Modified => &mut preferences.shows.modified,
            Setting::Problems => &mut preferences.shows.problems,
        };
        *is_on = !*is_on;
    });
}

/// Less space can mean that games go, so that is asked first.
fn change_space(world: &mut World, direction: Direction) -> Step {
    let now = world.storage.space.share;
    let share = next(&SHARES, &now, direction);
    let purpose = Purpose::Shrink(share);
    let plan = purpose.plan(world);
    if share > now && !(plan.fits && plan.games.is_empty()) {
        return Step::open(Screen::Room(RoomPage::new(purpose)));
    }
    set_share(world, share);
    Step::Stay
}

/// The choice after this one, or before it. After the last comes the first.
fn next<Choice: Copy + PartialEq>(
    choices: &[Choice],
    now: &Choice,
    direction: Direction,
) -> Choice {
    let place = choices.iter().position(|choice| choice == now);
    let place = place.unwrap_or_default();
    let next = match direction {
        Direction::Next => choices.get(place.saturating_add(1)).or(choices.first()),
        Direction::Previous => {
            let before = place.checked_sub(1).and_then(|place| choices.get(place));
            before.or(choices.last())
        }
    };
    next.copied().unwrap_or(*now)
}
