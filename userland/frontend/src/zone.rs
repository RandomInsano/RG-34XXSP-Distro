//! Time zones. The handheld's clock has the time of Greenwich, and the user's is only made to be shown. Every city of the
//! time zone database is here, with its rules of October 2026 (2026f), in a table that a script makes.

mod table;

use crate::date::{DAY, MINUTE, Moment, clock_text, weekday, weekday_in};
use table::REGIONS;

/// The day of a change: its month, its week from 1, where 5 is the last, its weekday from Sunday, and the minute of the
/// day as people have it before the change. That minute can be on a day before or after this one.
#[derive(Debug, PartialEq, Eq)]
struct Day {
    month: u64,
    week: u64,
    weekday: u64,
    minute: i64,
}

/// Every year from one day to another, other time counts. It is called summer time, but Ireland has it in winter.
#[derive(Debug, PartialEq, Eq)]
struct Summer {
    /// Minutes ahead of Greenwich.
    ahead: i64,
    start: Day,
    end: Day,
}

/// How a place has kept its time since 2025, and will as far as anyone knows.
#[derive(Debug, PartialEq, Eq)]
struct Clock {
    /// What does not follow the rule: until when, in Greenwich, and minutes ahead of Greenwich.
    early: &'static [(u64, i64)],
    /// Minutes ahead of Greenwich, outside of summer time.
    winter: i64,
    summer: Option<Summer>,
}

#[derive(Debug, PartialEq, Eq)]
struct City {
    /// Its name in the time zone database, which the settings keep.
    name: &'static str,
    label: &'static str,
    clock: &'static Clock,
}

#[derive(Debug)]
struct Region {
    name: &'static str,
    cities: &'static [City],
}

const fn day(month: u64, week: u64, weekday: u64, minute: i64) -> Day {
    Day {
        month,
        week,
        weekday,
        minute,
    }
}

const fn city(name: &'static str, label: &'static str, clock: &'static Clock) -> City {
    City { name, label, clock }
}

/// `time` with so many minutes added, or taken off if there are less than none.
const fn shifted(time: u64, minutes: i64) -> u64 {
    time.saturating_add_signed(minutes.saturating_mul(MINUTE.cast_signed()))
}

impl Day {
    /// When it is that minute, in the time of Greenwich, if clocks were so far ahead until then.
    fn time(&self, year: u64, ahead: i64) -> u64 {
        let day = weekday_in(year, self.month, self.week, self.weekday);
        shifted(day, self.minute.saturating_sub(ahead))
    }
}

impl Clock {
    /// Minutes ahead of Greenwich at a time.
    fn ahead(&self, time: u64) -> i64 {
        let early = self.early.iter().find(|(until, _)| time < *until);
        if let Some((_, ahead)) = early {
            return *ahead;
        }
        match &self.summer {
            Some(summer) if self.is_summer(summer, time) => summer.ahead,
            Some(_) | None => self.winter,
        }
    }

    fn is_summer(&self, summer: &Summer, time: u64) -> bool {
        let year = Moment::of(shifted(time, self.winter)).year;
        let start = summer.start.time(year, self.winter);
        let end = summer.end.time(year, summer.ahead);
        if start < end {
            (start..end).contains(&time)
        } else {
            time >= start || time < end
        }
    }
}

/// A time zone, by one of the cities that have it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zone(&'static City);

static USUAL: City = city("Etc/UTC", "Greenwich Mean Time", &GREENWICH);
static GREENWICH: Clock = Clock {
    early: &[],
    winter: 0,
    summer: None,
};

impl Default for Zone {
    /// New York.
    fn default() -> Self {
        Self::named("America/New_York").unwrap_or(Self(&USUAL))
    }
}

/// The names of the regions, by letter, and Greenwich.
pub(crate) fn regions() -> impl Iterator<Item = &'static str> {
    REGIONS.iter().map(|region| region.name)
}

impl Zone {
    /// Those of one region, by letter.
    pub(crate) fn in_region(place: usize) -> impl Iterator<Item = Self> {
        let cities = REGIONS.get(place).map_or(&[][..], |region| region.cities);
        cities.iter().map(Self)
    }

    /// Every one.
    pub fn all() -> impl Iterator<Item = Self> {
        REGIONS
            .iter()
            .flat_map(|region| region.cities.iter().map(Self))
    }

    /// The one with this name in the time zone database.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::all().find(|zone| zone.name() == name)
    }

    /// Its name in the time zone database.
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.0.name
    }

    /// Its cities, for the user.
    #[must_use]
    pub const fn label(self) -> &'static str {
        self.0.label
    }

    /// The time there, when it is `time` in Greenwich.
    #[must_use]
    pub fn local(self, time: u64) -> u64 {
        shifted(time, self.0.clock.ahead(time))
    }

    /// The time in Greenwich when it is `local` there. An hour that comes twice counts as the first, and one that is left
    /// out as if the clocks had not changed yet.
    #[must_use]
    pub fn greenwich(self, local: u64) -> u64 {
        let clock = self.0.clock;
        let before = clock.ahead(local.saturating_sub(DAY));
        let after = clock.ahead(local.saturating_add(DAY));
        let at = |ahead: i64| shifted(local, ahead.saturating_neg());
        let found = [before.max(after), before.min(after)].map(at);
        let is_right = |time: &u64| self.local(*time) == local;
        found.into_iter().find(is_right).unwrap_or(at(before))
    }

    /// `Fri 5:20 PM` there.
    #[must_use]
    pub fn short_time(self, time: u64) -> String {
        let local = self.local(time);
        let day = weekday(local).get(..3).unwrap_or_default();
        format!("{day} {}", clock_text(local))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::HOUR;

    /// The time in Greenwich at the start of an hour.
    fn at(year: u64, month: u64, day: u64, hour: u64) -> u64 {
        let minute = 0;
        let moment = Moment {
            year,
            month,
            day,
            hour,
            minute,
        };
        moment.time()
    }

    #[test]
    fn clocks_change_in_the_hour_that_they_should() {
        // The last hour before each change, as the time zone database has it, and minutes ahead then and after it.
        for (name, before, minutes) in [
            ("America/New_York", at(2027, 3, 14, 6), (-300, -240)),
            ("America/New_York", at(2027, 11, 7, 5), (-240, -300)),
            ("Europe/Paris", at(2027, 3, 28, 0), (60, 120)),
            ("Europe/Paris", at(2027, 10, 31, 0), (120, 60)),
            ("Europe/Dublin", at(2027, 3, 28, 0), (0, 60)),
            ("Europe/Dublin", at(2027, 10, 31, 0), (60, 0)),
            ("Africa/Cairo", at(2027, 4, 29, 21), (120, 180)),
            ("Africa/Cairo", at(2027, 10, 28, 20), (180, 120)),
            ("Africa/Casablanca", at(2026, 9, 20, 0), (60, 0)),
            ("Australia/Sydney", at(2027, 4, 3, 15), (660, 600)),
            ("Australia/Sydney", at(2027, 10, 2, 15), (600, 660)),
            ("Antarctica/Troll", at(2027, 3, 28, 0), (0, 120)),
            ("Pacific/Auckland", at(2027, 4, 3, 13), (780, 720)),
            ("Pacific/Auckland", at(2027, 9, 25, 13), (720, 780)),
            ("America/Winnipeg", at(2027, 3, 14, 7), (-300, -300)),
            ("Asia/Kolkata", at(2027, 3, 14, 7), (330, 330)),
        ] {
            let zone = Zone::named(name).unwrap();
            let ahead = |time| zone.local(time) as i64 - time as i64;
            let found = (ahead(before) / 60, ahead(before + HOUR) / 60);
            assert_eq!(found, minutes, "{name}");
        }
    }

    #[test]
    fn a_time_survives_the_way_there_and_back() {
        for zone in Zone::all() {
            for time in (at(2027, 1, 1, 0)..at(2028, 1, 1, 0)).step_by(3600) {
                let local = zone.local(time);
                // The hour that comes twice is the only one that can be another. It is two hours at Troll.
                let back = zone.greenwich(local);
                assert!(back <= time && back + 2 * HOUR >= time, "{zone:?} {time}");
                assert_eq!(zone.local(back), local);
            }
        }
    }

    #[test]
    fn a_time_that_is_left_out_comes_after_the_change() {
        let zone = Zone::named("America/New_York").unwrap();
        let left_out = at(2027, 3, 14, 2);
        assert_eq!(zone.local(zone.greenwich(left_out)), left_out + HOUR);
    }

    #[test]
    fn every_city_is_found_by_its_own_name() {
        let zones: Vec<_> = Zone::all().collect();
        assert!(zones.len() > 400);
        for zone in &zones {
            assert_eq!(Zone::named(zone.name()), Some(*zone));
        }
        assert_eq!(Zone::default().label(), "New York, Washington");
        assert_eq!(Zone::in_region(regions().count()).count(), 0);
    }

    #[test]
    fn each_place_shows_its_time_of_day() {
        let zone = Zone::named("Asia/Tokyo").unwrap();
        assert_eq!(zone.short_time(1_798_122_600), "Thu 11:30 PM");
    }
}
