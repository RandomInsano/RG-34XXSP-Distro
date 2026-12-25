//! Tries the screen, the sound card, an emulator and the buttons on the handheld, and measures them. Run it after
//! changing `src/sys/`; `BUILD.md` says how.

#[cfg(target_os = "linux")]
mod game;
#[cfg(target_os = "linux")]
mod trial;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    trial::main()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("try-hardware: this only runs on the handheld");
}
