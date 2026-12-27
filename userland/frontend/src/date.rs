//! Times as people say them, in seconds since 1970. The handheld's clock has the time of Greenwich; [`crate::zone`] makes
//! the user's out of that, counted in the same way.

use crate::levels::Turn;

/// The start of 2025. A clock that says less was never set.
pub const CLOCK_WAS_SET: u64 = 1_735_689_600;
pub(crate) const MINUTE: u64 = 60;
pub(crate) const HOUR: u64 = 60 * MINUTE;
pub(crate) const DAY: u64 = 24 * HOUR;

const MONTHS: [(&str, u64); 12] = [
    ("January", 31),
    ("February", 28),
    ("March", 31),
    ("April", 30),
    ("May", 31),
    ("June", 30),
    ("July", 31),
    ("August", 31),
    ("September", 30),
    ("October", 31),
    ("November", 30),
    ("December", 31),
];

/// The first day of 1970 was a Thursday.
const DAYS: [&str; 7] = [
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
];

/// The time of day: `9:05`, and `AM` or `PM`.
#[must_use]
pub fn clock(time: u64) -> (String, &'static str) {
    let (hour, minute) = (time % DAY / HOUR, time % HOUR / MINUTE);
    let (hour, half) = twelve(hour);
    (format!("{hour}:{minute:02}"), half)
}

/// The same in one piece: `9:05 PM`.
#[must_use]
pub fn clock_text(time: u64) -> String {
    let (clock, half) = clock(time);
    format!("{clock} {half}")
}

/// An hour of 24 as one of 12.
const fn twelve(hour: u64) -> (u64, &'static str) {
    let half = if hour < 12 { "AM" } else { "PM" };
    let hour = match hour % 12 {
        0 => 12,
        hour => hour,
    };
    (hour, half)
}

/// The day: `Friday, December 25`.
#[must_use]
pub fn day(time: u64) -> String {
    format!("{}, {}", weekday(time), date(time, time))
}

/// The day of the week: `Friday`.
#[must_use]
pub fn weekday(time: u64) -> &'static str {
    let place = usize::try_from(time / DAY % 7).unwrap_or_default();
    DAYS.get(place).unwrap_or(&"")
}

/// The month and day, with the year if it is not this one.
#[must_use]
pub fn date(time: u64, now: u64) -> String {
    let moment = Moment::of(time);
    let (month, day, year) = (moment.month_name(), moment.day, moment.year);
    if year == Moment::of(now).year {
        format!("{month} {day}")
    } else {
        format!("{month} {day} {year}")
    }
}

/// The year, and the days since it began. Right until 2100, and never slow.
fn year(time: u64) -> (u64, u64) {
    let mut days = time.saturating_sub(CLOCK_WAS_SET) / DAY;
    for year in FIRST_YEAR..FAR_YEAR {
        match days.checked_sub(days_in_year(year)) {
            Some(rest) => days = rest,
            None => return (year, days),
        }
    }
    (FAR_YEAR, days_in_year(FAR_YEAR).saturating_sub(1))
}

/// The years that the clock can be set to.
const FIRST_YEAR: u64 = 2025;
const LAST_YEAR: u64 = 2099;
/// Said of every time after that.
const FAR_YEAR: u64 = 2100;

const fn days_in_year(year: u64) -> u64 {
    if year.is_multiple_of(4) { 366 } else { 365 }
}

/// The days of a month, from 1.
fn days_in_month(year: u64, month: u64) -> u64 {
    let place = usize::try_from(month.saturating_sub(1)).unwrap_or_default();
    let days = MONTHS.get(place).map_or(31, |(_, days)| *days);
    days.saturating_add(u64::from(year.is_multiple_of(4) && days == 28))
}

/// A part of a date or time that can be changed by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The year.
    Year,
    /// The month.
    Month,
    /// The day of the month.
    Day,
    /// The hour.
    Hour,
    /// The minute.
    Minute,
}

/// A time in its parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    /// From 2025 to 2100.
    pub year: u64,
    /// From 1.
    pub month: u64,
    /// From 1.
    pub day: u64,
    /// From 0 to 23.
    pub hour: u64,
    /// From 0 to 59.
    pub minute: u64,
}

impl Moment {
    /// The parts of a time.
    #[must_use]
    pub fn of(time: u64) -> Self {
        let (year, mut days) = year(time);
        let mut month = 1_u64;
        while let Some(rest) = days.checked_sub(days_in_month(year, month)) {
            days = rest;
            month = month.saturating_add(1);
        }
        Self {
            year,
            month,
            day: days.saturating_add(1),
            hour: time % DAY / HOUR,
            minute: time % HOUR / MINUTE,
        }
    }

    /// The time when its minute begins.
    #[must_use]
    pub fn time(self) -> u64 {
        let years = (FIRST_YEAR..self.year).map(days_in_year);
        let months = (1..self.month).map(|month| days_in_month(self.year, month));
        let days = years.chain(months).fold(0_u64, u64::saturating_add);
        let days = days.saturating_add(self.day.saturating_sub(1));
        CLOCK_WAS_SET
            .saturating_add(days.saturating_mul(DAY))
            .saturating_add(self.hour.saturating_mul(HOUR))
            .saturating_add(self.minute.saturating_mul(MINUTE))
    }

    /// `December`.
    #[must_use]
    pub fn month_name(self) -> &'static str {
        let place = usize::try_from(self.month.saturating_sub(1)).unwrap_or_default();
        MONTHS.get(place).map_or("", |(name, _)| name)
    }

    /// `5 PM`.
    #[must_use]
    pub fn hour_text(self) -> String {
        let (hour, half) = twelve(self.hour);
        format!("{hour} {half}")
    }
}

/// The time with one part of it one further, or one back. After the last month comes the first, but of the next year.
/// A day that the month does not have becomes its last.
#[must_use]
pub fn changed(time: u64, part: Part, turn: Turn) -> u64 {
    let by = |unit| moved(time, unit, turn).clamp(CLOCK_WAS_SET, last_time());
    match part {
        Part::Day => by(DAY),
        Part::Hour => by(HOUR),
        Part::Minute => by(MINUTE),
        Part::Month => months_on(time, 1, turn),
        Part::Year => months_on(time, 12, turn),
    }
}

const fn moved(from: u64, by: u64, turn: Turn) -> u64 {
    match turn {
        Turn::Up => from.saturating_add(by),
        Turn::Down => from.saturating_sub(by),
    }
}

fn months_on(time: u64, months: u64, turn: Turn) -> u64 {
    let moment = Moment::of(time);
    let count = moment.year.saturating_mul(12).saturating_add(moment.month);
    let count = moved(count.saturating_sub(1), months, turn);
    let (year, month) = (count / 12, (count % 12).saturating_add(1));
    if !(FIRST_YEAR..=LAST_YEAR).contains(&year) {
        return time;
    }
    let there = Moment {
        year,
        month,
        day: moment.day.min(days_in_month(year, month)),
        ..moment
    };
    there.time().saturating_add(time % MINUTE)
}

fn last_time() -> u64 {
    let last = Moment {
        year: LAST_YEAR,
        month: 12,
        day: 31,
        hour: 23,
        minute: 59,
    };
    last.time()
}

/// When a day such as the second Sunday in March begins. Weeks count from 1, and 5 means the last one. Weekdays count from
/// 0, a Sunday.
pub(crate) fn weekday_in(year: u64, month: u64, week: u64, weekday: u64) -> u64 {
    // The first day that it can be.
    let day = if week < 5 {
        week.saturating_mul(7).saturating_sub(6)
    } else {
        days_in_month(year, month).saturating_sub(6)
    };
    let (hour, minute) = (0, 0);
    let from = Moment {
        year,
        month,
        day,
        hour,
        minute,
    };
    let from = from.time();
    // 1970 began with a Thursday.
    let this = (from / DAY).saturating_add(4) % 7;
    let later = weekday.saturating_add(7).saturating_sub(this) % 7;
    from.saturating_add(later.saturating_mul(DAY))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_times_are_right() {
        for (time, name, of_day) in [
            (1_798_122_600, "Thursday, December 24", "2:30 PM"),
            (1_735_689_600, "Wednesday, January 1", "12:00 AM"),
            (1_835_438_400, "Tuesday, February 29", "12:00 PM"),
        ] {
            let (clock, half) = clock(time);
            assert_eq!(
                (day(time), format!("{clock} {half}")),
                (name.into(), of_day.into())
            );
        }
    }

    #[test]
    fn a_time_survives_being_taken_apart() {
        for time in (CLOCK_WAS_SET..last_time()).step_by(7_654_321) {
            assert_eq!(Moment::of(time).time(), time - time % 60);
        }
        assert_eq!(Moment::of(0).time(), CLOCK_WAS_SET);
        assert_eq!(Moment::of(u64::MAX).year, FAR_YEAR);
        assert_eq!(Moment::of(u64::MAX).month_name(), "December");
    }

    #[test]
    fn a_part_changes_by_itself_and_the_day_fits_the_month() {
        let at = |year, month, day| {
            let (hour, minute) = (23, 59);
            let moment = Moment {
                year,
                month,
                day,
                hour,
                minute,
            };
            moment.time()
        };
        let next = |time, part| changed(time, part, Turn::Up);
        assert_eq!(next(at(2027, 1, 31), Part::Month), at(2027, 2, 28));
        assert_eq!(next(at(2026, 12, 5), Part::Month), at(2027, 1, 5));
        assert_eq!(next(at(2028, 2, 29), Part::Year), at(2029, 2, 28));
        assert_eq!(next(at(2026, 12, 31), Part::Day), at(2027, 1, 1));
        assert_eq!(next(at(2026, 12, 31), Part::Minute) % DAY, 0);
        assert_eq!(
            changed(at(2027, 1, 5), Part::Month, Turn::Down),
            at(2026, 12, 5)
        );
        assert_eq!(
            changed(at(2025, 1, 5), Part::Year, Turn::Down),
            at(2025, 1, 5)
        );
        assert_eq!(next(at(2099, 12, 31), Part::Hour), at(2099, 12, 31));
    }
}
