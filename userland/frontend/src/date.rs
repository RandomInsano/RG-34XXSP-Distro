//! Times as people say them. All are in seconds since 1970, as the handheld's clock has them.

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
    let half = if hour < 12 { "AM" } else { "PM" };
    let hour = match hour % 12 {
        0 => 12,
        hour => hour,
    };
    (format!("{hour}:{minute:02}"), half)
}

/// The day: `Friday, December 25`.
#[must_use]
pub fn day(time: u64) -> String {
    let place = usize::try_from(time / DAY % 7).unwrap_or_default();
    let name = DAYS.get(place).unwrap_or(&"");
    format!("{name}, {}", date(time, time))
}

/// The month and day, with the year if it is not this one.
#[must_use]
pub fn date(time: u64, now: u64) -> String {
    let (year, mut day) = year(time);
    let is_leap = year.is_multiple_of(4);
    for (month, days) in MONTHS {
        let days = days.saturating_add(u64::from(is_leap && days == 28));
        let Some(rest) = day.checked_sub(days) else {
            let day = day.saturating_add(1);
            return if year == self::year(now).0 {
                format!("{month} {day}")
            } else {
                format!("{month} {day} {year}")
            };
        };
        day = rest;
    }
    year.to_string()
}

/// The year, and the days since it began. Right until 2100, and never slow.
fn year(time: u64) -> (u64, u64) {
    let mut days = time.saturating_sub(CLOCK_WAS_SET) / DAY;
    for year in 2025_u64..2100 {
        let length = if year.is_multiple_of(4) { 366 } else { 365 };
        match days.checked_sub(length) {
            Some(rest) => days = rest,
            None => return (year, days),
        }
    }
    (2100, days)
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
}
