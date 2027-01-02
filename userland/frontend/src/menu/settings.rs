//! The settings.

use super::Screen;
use super::about::AboutPage;
use super::bluetooth::BluetoothPage;
use super::clock::ClockPage;
use super::console::language_names;
use super::languages::LanguagesPage;
use super::make_room::space_text;
use super::page::{Cursor, Page, Pressed, Step, hints};
use super::request::Request;
use super::sizes::SizesPage;
use super::view::{Body, ListRow, Row, RowsView};
use super::wifi::WifiPage;
use super::world::World;
use crate::date::{clock_text, date};
use crate::drive::Format;
use crate::key::Key;
use crate::levels::{Dial, HIGHEST, Turn};
use crate::settings::preferences::{Preferences, PreferredRevision, RESTS, Region, SLEEPS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Setting {
    Wifi,
    Bluetooth,
    Covers,
    Share,
    Light,
    Rest,
    Sleep,
    Clock,
    Languages,
    Space,
    About,
    Region,
    Revision,
    Asks,
    Translations,
    Modified,
    Problems,
}

const SETTINGS: [(Setting, &str, &str); 17] = [
    (Setting::Wifi, "System", "Wi-Fi"),
    (Setting::Bluetooth, "", "Bluetooth"),
    (Setting::Covers, "", "Download box art over Wi-Fi"),
    (Setting::Share, "", "Share games over USB"),
    (Setting::Light, "", "Brightness"),
    (Setting::Rest, "", "Rest the screen after"),
    (Setting::Sleep, "", "Sleep after"),
    (Setting::Clock, "", "Date and time"),
    (Setting::Languages, "", "Languages I read"),
    (Setting::Space, "", "Space for unpacked games"),
    (Setting::About, "", "System information"),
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

const REVISIONS: [PreferredRevision; 2] = [PreferredRevision::Newest, PreferredRevision::Original];

impl SettingsPage {
    /// The radio for Bluetooth takes a second to start, so it does that now.
    pub(crate) fn new(world: &mut World) -> Self {
        world.bluetooth.prepare();
        Self::default()
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let turn = match self.cursor.press(key, SETTINGS.len()) {
            Pressed::Back => {
                world.bluetooth.finish();
                return Step::Back;
            }
            Pressed::Chosen(_) | Pressed::Other(Key::Right) => Turn::Up,
            Pressed::Other(Key::Left) => Turn::Down,
            Pressed::Moved | Pressed::Other(_) => return Step::Stay,
        };
        let setting = SETTINGS.get(self.cursor.within(SETTINGS.len()));
        let screen = setting.and_then(|(setting, ..)| screen(*setting));
        match (setting, screen) {
            (_, Some(screen)) if key == Key::A => Step::open(screen(world)),
            (None, _) | (_, Some(_)) => Step::Stay,
            (Some((Setting::Light, ..)), _) => {
                change_light(world, key);
                Step::Stay
            }
            (Some((setting, ..)), _) => {
                change(*setting, turn, world);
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
        let setting = SETTINGS.get(focus).map(|(setting, ..)| *setting);
        let effect = match setting {
            Some(Setting::Wifi | Setting::Bluetooth | Setting::Space | Setting::About) => "Open",
            Some(_) | None => "Change",
        };
        Page {
            title: "Settings".to_owned(),
            aside: setting.and_then(|setting| aside(setting, world)),
            body: Body::Rows(RowsView {
                rows: SETTINGS.iter().map(row).collect(),
                focus,
                ..RowsView::default()
            }),
            hints: hints(effect),
        }
    }
}

/// What to say about a setting, at the top of the screen.
fn aside(setting: Setting, world: &World) -> Option<String> {
    let text = if setting == Setting::Light {
        "MENU + volume, any time"
    } else if setting != Setting::Share {
        return None;
    } else if !world.preferences.shares_over_usb {
        "The cable only charges"
    } else if world.format == Format::Ext4 {
        "Mac: Network. Windows: \\\\10.34.34.1\\Games"
    } else {
        "The games drive opens on a computer"
    };
    Some(text.to_owned())
}

/// The screen that a setting has for itself.
fn screen(setting: Setting) -> Option<fn(&mut World) -> Screen> {
    Some(match setting {
        Setting::Wifi => |world| Screen::Wifi(WifiPage::new(world)),
        Setting::Bluetooth => |world| Screen::Bluetooth(BluetoothPage::new(world)),
        Setting::Space => |world| Screen::Sizes(SizesPage::new(world)),
        Setting::Languages => |world| Screen::Languages(LanguagesPage::new(world)),
        Setting::Clock => |_| Screen::Clock(ClockPage::default()),
        Setting::About => |world| Screen::About(AboutPage::new(world)),
        Setting::Covers
        | Setting::Share
        | Setting::Light
        | Setting::Rest
        | Setting::Sleep
        | Setting::Region
        | Setting::Revision
        | Setting::Asks
        | Setting::Translations
        | Setting::Modified
        | Setting::Problems => return None,
    })
}

/// Whether something is on that is either on or off.
const fn is_on(setting: Setting, preferences: &Preferences) -> Option<bool> {
    Some(match setting {
        Setting::Covers => preferences.downloads_covers,
        Setting::Share => preferences.shares_over_usb,
        Setting::Asks => preferences.asks_for_version,
        Setting::Translations => preferences.shows.translations,
        Setting::Modified => preferences.shows.modified,
        Setting::Problems => preferences.shows.problems,
        Setting::Wifi
        | Setting::Bluetooth
        | Setting::Light
        | Setting::Rest
        | Setting::Sleep
        | Setting::Clock
        | Setting::Languages
        | Setting::Space
        | Setting::About
        | Setting::Region
        | Setting::Revision => return None,
    })
}

fn value(setting: Setting, world: &World) -> String {
    let preferences = &world.preferences;
    if let Some(is_on) = is_on(setting, preferences) {
        return if is_on { "On" } else { "Off" }.to_owned();
    }
    let now = world.local();
    match setting {
        Setting::Wifi => world.wifi.summary(),
        Setting::Bluetooth => world.bluetooth.summary(),
        Setting::Languages => language_names(&preferences.languages, ", "),
        Setting::Space => {
            let share = world.storage.space.share;
            format!("{}, 1/{share} of the card", space_text(world, share))
        }
        Setting::Light => {
            let text = |level: u8| format!("{}%", level.saturating_mul(10));
            world.light.map_or_else(String::new, text)
        }
        Setting::Rest => preferences.rest_after.text(),
        Setting::Sleep => preferences.sleep_after.text(),
        Setting::Clock => format!("{}, {}", date(now, now), clock_text(now)),
        Setting::Region => preferences.region.name().to_owned(),
        Setting::Revision => preferences.revision.name().to_owned(),
        Setting::About
        | Setting::Covers
        | Setting::Share
        | Setting::Asks
        | Setting::Translations
        | Setting::Modified
        | Setting::Problems => String::new(),
    }
}

fn change(setting: Setting, turn: Turn, world: &mut World) {
    world.prefer(|preferences| {
        let shows = &mut preferences.shows;
        let switch = match setting {
            Setting::Covers => &mut preferences.downloads_covers,
            Setting::Share => &mut preferences.shares_over_usb,
            Setting::Asks => &mut preferences.asks_for_version,
            Setting::Translations => &mut shows.translations,
            Setting::Modified => &mut shows.modified,
            Setting::Problems => &mut shows.problems,
            Setting::Rest => return turn_to_next(&RESTS, &mut preferences.rest_after, turn),
            Setting::Sleep => return turn_to_next(&SLEEPS, &mut preferences.sleep_after, turn),
            Setting::Region => return turn_to_next(&Region::ALL, &mut preferences.region, turn),
            Setting::Revision => {
                return turn_to_next(&REVISIONS, &mut preferences.revision, turn);
            }
            Setting::Wifi
            | Setting::Bluetooth
            | Setting::Languages
            | Setting::Space
            | Setting::Light
            | Setting::Clock
            | Setting::About => return,
        };
        *switch = !*switch;
    });
}

/// Only A leads from the brightest to the darkest, as holding a direction would never stop there.
fn change_light(world: &mut World, key: Key) {
    let Some(now) = world.light else { return };
    let level = if key == Key::A && now >= HIGHEST {
        1
    } else if key == Key::Left {
        Dial::Light.turned(now, Turn::Down)
    } else {
        Dial::Light.turned(now, Turn::Up)
    };
    if level != now {
        world.light = Some(level);
        world.requests.push(Request::SetLight(level));
    }
}

fn turn_to_next<Choice: Copy + PartialEq>(choices: &[Choice], now: &mut Choice, turn: Turn) {
    *now = next(choices, now, turn);
}

/// The choice after this one, or before it. After the last comes the first.
fn next<Choice: Copy + PartialEq>(choices: &[Choice], now: &Choice, turn: Turn) -> Choice {
    let place = choices.iter().position(|choice| choice == now);
    let place = place.unwrap_or_default();
    let next = match turn {
        Turn::Up => choices.get(place.saturating_add(1)).or(choices.first()),
        Turn::Down => {
            let before = place.checked_sub(1).and_then(|place| choices.get(place));
            before.or(choices.last())
        }
    };
    next.copied().unwrap_or(*now)
}

#[cfg(test)]
mod tests {
    use super::super::request::Event;
    use super::super::try_out::TryOut;
    use crate::drive::Format;

    #[test]
    fn brightness_ends_at_both_ends_unless_a_leads_around() {
        let mut menus = TryOut::new(1000, &[]);
        menus.at_setting("Brightness").press("RIGHT");
        assert!(menus.asked().is_empty());
        menus.menus.handle(Event::Light(Some(9)));
        menus.shows(&[
            "> Brightness | 90%",
            "Settings | MENU + volume, any time",
            "[A Change, ",
        ]);
        assert_eq!(menus.press("RIGHT").asked(), ["light 10"]);
        assert!(menus.press("RIGHT").asked().is_empty());
        assert_eq!(menus.press("A").asked(), ["light 1"]);
        assert!(menus.press("LEFT").asked().is_empty());
    }

    #[test]
    fn the_games_drive_can_stay_on_the_handheld() {
        let mut menus = TryOut::new(1000, &[]);
        menus.at_setting("Share games over USB");
        menus.shows(&[
            "> Share games over USB | On",
            "| The games drive opens on a computer",
        ]);
        menus.press("A");
        menus.shows(&["> Share games over USB | Off", "| The cable only charges"]);
        menus.menus.handle(Event::Format(Format::Ext4));
        menus.shows(&["| The cable only charges"]);
        menus.press("A");
        menus.shows(&["| Mac: Network. Windows: \\\\10.34.34.1\\Games"]);
    }

    #[test]
    fn the_screen_and_the_handheld_rest_when_the_user_wants() {
        let mut menus = TryOut::new(1000, &[]);
        menus.at_setting("Rest the screen after").press("LEFT");
        menus.shows(&["> Rest the screen after | 1 minute"]);
        menus.press("DOWN LEFT LEFT");
        menus.shows(&["> Sleep after | Never"]);
        let patience = menus.menus.patience();
        assert_eq!((patience.rest.as_secs(), patience.sleep.as_secs()), (60, 0));
    }
}
