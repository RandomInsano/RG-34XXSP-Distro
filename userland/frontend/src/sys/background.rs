//! Work that must not slow a game down.

use rustix::process::setpriority_process;
use rustix::thread::gettid;

/// From 0, usual, to 19, only when nothing else runs.
const PATIENCE: i32 = 15;

/// Lets everything else go before the thread that calls this.
pub fn give_way() {
    // On Linux this is about the thread, although it says process. Without it, all still works.
    let _ = setpriority_process(Some(gettid()), PATIENCE);
}
