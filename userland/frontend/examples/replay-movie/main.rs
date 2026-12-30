//! Replays a speedrun (an SMV file of Snes9x) in the loop that a game runs in, and measures it. Only on the handheld.

#[cfg(target_os = "linux")]
mod replay;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    replay::main()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("replay-movie: this only runs on the handheld");
}
