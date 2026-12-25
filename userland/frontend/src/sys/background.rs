//! Work in the background: it must not slow a game down, nor take all memory.

use rustix::process::{Resource, Rlimit, setpriority_process, setrlimit};
use rustix::thread::gettid;

use crate::limits::COVER_MAX_MEMORY;

/// From 0, usual, to 19, only when nothing else runs.
const PATIENCE: i32 = 15;

/// Lets everything else go before the thread that calls this.
pub fn give_way() {
    // On Linux this is about the thread, although it says process. Without it, all still works.
    let _ = setpriority_process(Some(gettid()), PATIENCE);
}

/// Lets this program have only as much memory as a downloaded picture may take.
pub fn limit_memory() {
    let most = Some(COVER_MAX_MEMORY);
    let limit = Rlimit {
        current: most,
        maximum: most,
    };
    // Without it, the limits of the decoder still count.
    let _ = setrlimit(Resource::As, limit);
}
