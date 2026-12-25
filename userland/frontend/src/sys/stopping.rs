//! Being told to stop: the handheld is switching off.
#![expect(
    unsafe_code,
    reason = "Rust's own library has nothing for signals, and one function of C is less than another library"
)]

use std::ffi::c_int;
use std::io::{self, Write};
use std::os::unix::net::UnixStream;
use std::sync::OnceLock;

/// SIGTERM, which has this number on Linux and on a Mac.
const TERMINATE: c_int = 15;

unsafe extern "C" {
    // The last handler comes back, which nobody needs.
    safe fn signal(number: c_int, handler: extern "C" fn(c_int)) -> usize;
}

static TOLD: OnceLock<UnixStream> = OnceLock::new();

/// From now on the program is not stopped at once. The result has something to read when it should stop.
///
/// # Errors
///
/// When the system has no room for it.
pub fn listen() -> io::Result<UnixStream> {
    let (told, listener) = UnixStream::pair()?;
    // It must never wait.
    told.set_nonblocking(true)?;
    TOLD.get_or_init(|| told);
    signal(TERMINATE, tell);
    Ok(listener)
}

/// Runs in the middle of anything, so it only does what is allowed there: writing.
extern "C" fn tell(_: c_int) {
    if let Some(mut told) = TOLD.get() {
        // Full means that it was told before.
        let _ = told.write(&[1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::process::Command;

    #[test]
    fn a_request_to_stop_can_be_read() {
        let mut listener = listen().unwrap();
        let own = std::process::id().to_string();
        assert!(Command::new("kill").arg(own).status().unwrap().success());
        assert_eq!(listener.read(&mut [0]).unwrap(), 1);
    }
}
