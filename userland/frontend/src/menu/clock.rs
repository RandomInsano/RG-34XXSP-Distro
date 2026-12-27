//! The date and time: over Wi-Fi, or set by hand.

use super::Screen;
use super::page::{Cursor, Page, Pressed, Step, hint, hints};
use super::request::Request;
use super::view::{Body, Hint, ListRow, RowsView};
use super::world::World;
use crate::date::{Moment, Part, changed, clock_text, day};
use crate::key::Key;
use crate::levels::Turn;
use crate::settings::preferences::ClockSetter;
use crate::zone::{Zone, regions};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Setter,
    Zone,
    Part(Part),
}

const OVER_WIFI: &[Line] = &[Line::Setter, Line::Zone];
const BY_HAND: &[Line] = &[
    Line::Setter,
    Line::Part(Part::Year),
    Line::Part(Part::Month),
    Line::Part(Part::Day),
    Line::Part(Part::Hour),
    Line::Part(Part::Minute),
];

const fn lines(world: &World) -> &'static [Line] {
    match world.preferences.clock {
        ClockSetter::Wifi => OVER_WIFI,
        ClockSetter::Hand => BY_HAND,
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ClockPage {
    cursor: Cursor,
    /// Whether the user has set the clock here.
    is_set: bool,
}

impl ClockPage {
    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let lines = lines(world);
        let turn = match self.cursor.press(key, lines.len()) {
            Pressed::Back => {
                if self.is_set {
                    world.requests.push(Request::KeepClock);
                }
                return Step::Back;
            }
            Pressed::Chosen(_) | Pressed::Other(Key::Right) => Turn::Up,
            Pressed::Other(Key::Left) => Turn::Down,
            Pressed::Moved | Pressed::Other(_) => return Step::Stay,
        };
        match lines.get(self.cursor.within(lines.len())) {
            Some(Line::Setter) => world.prefer(|preferences| {
                preferences.clock = match preferences.clock {
                    ClockSetter::Wifi => ClockSetter::Hand,
                    ClockSetter::Hand => ClockSetter::Wifi,
                };
            }),
            Some(Line::Zone) if key == Key::A => {
                return Step::open(Screen::Zones(ZonesPage::new(world)));
            }
            Some(Line::Part(part)) => self.set(*part, turn, world),
            Some(Line::Zone) | None => {}
        }
        Step::Stay
    }

    fn set(&mut self, part: Part, turn: Turn, world: &mut World) {
        let time = changed(world.local(), part, turn);
        world.now = world.preferences.zone.greenwich(time);
        world.requests.push(Request::SetClock(world.now));
        self.is_set = true;
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let lines = lines(world);
        let now = world.local();
        let focus = self.cursor.within(lines.len());
        let effect = match lines.get(focus) {
            Some(Line::Zone) => "Open",
            Some(Line::Setter | Line::Part(_)) | None => "Change",
        };
        let is_on = world.preferences.clock == ClockSetter::Wifi;
        let note = if is_on && !world.wifi.is_connected() {
            "The clock is set as soon as Wi-Fi connects."
        } else {
            ""
        };
        Page {
            title: "Date and time".to_owned(),
            aside: Some(format!("{}, {}", day(now), clock_text(now))),
            body: Body::Rows(RowsView {
                rows: lines.iter().map(|line| row(*line, world)).collect(),
                focus,
                note: note.to_owned(),
                ..RowsView::default()
            }),
            hints: hints(effect),
        }
    }
}

fn row(line: Line, world: &World) -> ListRow {
    let now = Moment::of(world.local());
    match line {
        Line::Setter => {
            let value = match world.preferences.clock {
                ClockSetter::Wifi => "On",
                ClockSetter::Hand => "Off",
            };
            ListRow::new("Set over Wi-Fi", value)
        }
        Line::Zone => ListRow::new("Time zone", world.preferences.zone.label()),
        Line::Part(Part::Year) => ListRow::new("Year", now.year.to_string()),
        Line::Part(Part::Month) => ListRow::new("Month", now.month_name()),
        Line::Part(Part::Day) => ListRow::new("Day", now.day.to_string()),
        Line::Part(Part::Hour) => ListRow::new("Hour", now.hour_text()),
        Line::Part(Part::Minute) => ListRow::new("Minute", format!("{:02}", now.minute)),
    }
}

/// The time zones: a region, then a city in it. Each city shows its time of day, so that the right one is easy to spot.
#[derive(Clone, Debug)]
pub(crate) struct ZonesPage {
    regions: Cursor,
    /// The place in the region that is open.
    city: Option<Cursor>,
}

impl ZonesPage {
    fn new(world: &World) -> Self {
        let has_it =
            |region: &usize| Zone::in_region(*region).any(|zone| zone == world.preferences.zone);
        let region = (0..regions().count()).find(has_it);
        Self {
            regions: Cursor(region.unwrap_or_default()),
            city: None,
        }
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let Some(city) = &mut self.city else {
            return self.press_region(key, world);
        };
        let cities: Vec<_> = Zone::in_region(self.regions.0).collect();
        match city.press(key, cities.len()) {
            Pressed::Back => self.city = None,
            Pressed::Chosen(place) => return choose(cities.get(place), world),
            Pressed::Other(Key::Left | Key::L2) => {
                city.0 = other_letter(&cities, city.0, Turn::Down)
            }
            Pressed::Other(Key::Right | Key::R2) => {
                city.0 = other_letter(&cities, city.0, Turn::Up)
            }
            Pressed::Moved | Pressed::Other(_) => {}
        }
        Step::Stay
    }

    fn press_region(&mut self, key: Key, world: &mut World) -> Step {
        match self.regions.press(key, regions().count()) {
            Pressed::Back => return Step::Back,
            Pressed::Chosen(region) => {
                let cities: Vec<_> = Zone::in_region(region).collect();
                if let [only] = cities.as_slice() {
                    return choose(Some(only), world);
                }
                let place = cities
                    .iter()
                    .position(|zone| *zone == world.preferences.zone);
                self.city = Some(Cursor(place.unwrap_or_default()));
            }
            Pressed::Moved | Pressed::Other(_) => {}
        }
        Step::Stay
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let title = "Time zone".to_owned();
        let Some(city) = self.city else {
            return rows_page(title, region_rows(world), self.regions, hints("Open"));
        };
        let title = regions().nth(self.regions.0).map_or(title, str::to_owned);
        let row = |zone: Zone| ListRow::new(zone.label(), zone.short_time(world.now));
        let rows = Zone::in_region(self.regions.0).map(row).collect();
        let mut hints = hints("Select");
        hints.push(hint("L2 R2", "Skip"));
        rows_page(title, rows, city, hints)
    }
}

fn rows_page(title: String, rows: Vec<ListRow>, cursor: Cursor, hints: Vec<Hint>) -> Page {
    Page {
        title,
        aside: Some(String::new()),
        body: Body::Rows(RowsView {
            focus: cursor.within(rows.len()),
            rows,
            ..RowsView::default()
        }),
        hints,
    }
}

/// The regions, with the user's city at its own.
fn region_rows(world: &World) -> Vec<ListRow> {
    let zone = world.preferences.zone;
    let is_there = |region| Zone::in_region(region).any(|other| other == zone);
    let value = |region| if is_there(region) { zone.label() } else { "" };
    let rows = regions().enumerate();
    rows.map(|(place, name)| ListRow::new(name, value(place)))
        .collect()
}

fn choose(zone: Option<&Zone>, world: &mut World) -> Step {
    world.prefer(|preferences| preferences.zone = *zone.unwrap_or(&preferences.zone));
    Step::Back
}

/// The first city with the next letter, or the letter before: a region can have more than a hundred cities.
fn other_letter(cities: &[Zone], place: usize, turn: Turn) -> usize {
    let letters: Vec<_> = cities
        .iter()
        .map(|zone| zone.label().chars().next())
        .collect();
    let first = |letter| letters.iter().position(|other| *other == letter);
    let here = letters.get(place).copied().flatten();
    let found = match turn {
        Turn::Up => letters.iter().skip(place).find(|other| **other != here),
        Turn::Down => letters.iter().take(place).rfind(|other| **other != here),
    };
    found
        .map_or_else(|| first(here), |letter| first(*letter))
        .unwrap_or(place)
}

#[cfg(test)]
mod tests {
    use super::super::try_out::{NOW, TryOut};

    #[test]
    fn a_time_zone_is_chosen_by_its_time_of_day() {
        let mut menus = TryOut::new(1000, &[]);
        menus
            .at_setting("Date and time")
            .shows(&["December 24, 2:30 PM"]);
        menus.press("A").shows(&[
            "Date and time | Thursday, December 24, 2:30 PM",
            "> Set over Wi-Fi | On",
            "Time zone | Reykjavik",
            "The clock is set as soon as Wi-Fi connects.",
        ]);
        menus
            .press("DOWN RIGHT A")
            .shows(&["Asia", "> Atlantic Ocean | Reykjavik"]);
        menus.press("A").shows(&[
            "Atlantic Ocean",
            "> Reykjavik | Thu 2:30 PM",
            "South Georgia | Thu 12:30 PM",
        ]);
        menus
            .press("DOWN A")
            .shows(&["Thursday, December 24, 12:30 PM"]);
        assert!(menus.asked().is_empty());
    }

    #[test]
    fn a_region_is_gone_through_by_letter() {
        let mut menus = TryOut::new(1000, &[]);
        menus.at_setting("Date and time").press("A DOWN A");
        menus
            .press("DOWN DOWN DOWN A")
            .shows(&["Europe", "> Amsterdam | Thu 3:30 PM"]);
        menus.press("R2").shows(&["> Belgrade | Thu 3:30 PM"]);
        menus
            .press("DOWN RIGHT RIGHT LEFT")
            .shows(&["> Chisinau | Thu 4:30 PM"]);
        menus.press("DOWN LEFT").shows(&["> Belgrade"]);
        menus.press("L2 L2").shows(&["> Amsterdam"]);
        for _ in 0..30 {
            menus.press("RIGHT");
        }
        menus.shows(&["> Zagreb"]).press("A").shows(&[
            "Thursday, December 24, 3:30 PM",
            "> Time zone | Zagreb",
            "[A Open, ",
        ]);
        assert!(menus.asked().is_empty());
    }

    #[test]
    fn greenwich_has_no_cities_to_choose_from() {
        let mut menus = TryOut::new(1000, &[]);
        menus.at_setting("Date and time").press("A DOWN");
        menus.press("A UP");
        for _ in 0..10 {
            menus.press("DOWN");
        }
        menus
            .press("A")
            .shows(&["> Time zone | Greenwich Mean Time"]);
        assert!(menus.asked().is_empty());
    }

    #[test]
    fn a_clock_set_by_hand_is_kept_when_the_user_leaves() {
        let mut menus = TryOut::new(1000, &[]);
        menus.at_setting("Date and time").press("A A").shows(&[
            "> Set over Wi-Fi | Off",
            "Month | December",
            "Hour | 2 PM",
            "Minute | 30",
        ]);
        menus.press("DOWN DOWN DOWN DOWN LEFT");
        menus.shows(&["> Hour | 1 PM", "Thursday, December 24, 1:30 PM"]);
        assert_eq!(menus.asked(), [format!("clock {}", NOW - 3600)]);
        assert_eq!(menus.press("B").asked(), ["keep clock"]);
        assert!(menus.press("A B").asked().is_empty());
    }
}
