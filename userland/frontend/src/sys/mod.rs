//! The device: its screen, buttons and sound card, and the emulators. Only the last work on a Mac too.

#[cfg(target_os = "linux")]
pub mod awake;
#[cfg(target_os = "linux")]
pub mod background;
#[cfg(target_os = "linux")]
pub mod backlight;
#[cfg(target_os = "linux")]
pub mod battery;
#[cfg(target_os = "linux")]
pub mod buttons;
pub mod emulator;
mod library;
#[cfg(target_os = "linux")]
pub mod nintendo64;
#[cfg(target_os = "linux")]
pub mod screen;
#[cfg(target_os = "linux")]
pub mod sound;
pub mod stopping;
