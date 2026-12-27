//! Setting the system's clock.

use std::io;

use rustix::time::{ClockId, Timespec, clock_settime};

/// Sets the clock to this many seconds since 1970. Whoever waits is not disturbed: only the time of day changes.
///
/// # Errors
///
/// When this program may not do that.
pub fn set(seconds: u64) -> io::Result<()> {
    let time = Timespec {
        tv_sec: seconds.try_into().map_err(io::Error::other)?,
        tv_nsec: 0,
    };
    Ok(clock_settime(ClockId::Realtime, time)?)
}
