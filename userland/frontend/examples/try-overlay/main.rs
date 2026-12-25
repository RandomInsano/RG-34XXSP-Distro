//! Shows a see-through notice above a running Nintendo 64 game, and measures whether the game notices. Run it with
//! `ci/try-overlay.sh`.

#[cfg(target_os = "linux")]
mod notice;
#[cfg(target_os = "linux")]
mod trial;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    trial::main()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("try-overlay: this only runs on the handheld");
}
