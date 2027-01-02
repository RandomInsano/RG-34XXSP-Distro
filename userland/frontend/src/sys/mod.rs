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
#[cfg(target_os = "linux")]
pub mod clock;
pub mod emulator;
#[cfg(target_os = "linux")]
mod folder;
#[cfg(target_os = "linux")]
pub mod games;
#[cfg(target_os = "linux")]
pub mod levels;
mod library;
pub mod links;
#[cfg(target_os = "linux")]
pub mod pads;
#[cfg(target_os = "linux")]
pub mod screen;
#[cfg(target_os = "linux")]
pub mod sound;
#[cfg(target_os = "linux")]
pub mod speed;
pub mod stopping;
#[cfg(target_os = "linux")]
pub mod wireless;
