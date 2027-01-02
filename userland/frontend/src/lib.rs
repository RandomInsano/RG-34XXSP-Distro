//! Game menus for the Anbernic RG34XX SP. `docs/ARCHITECTURE.md` says which module does what.

// Lints are set in Cargo.toml; tests may panic, index and calculate freely.
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::string_slice,
        clippy::panic,
        clippy::arithmetic_side_effects,
        clippy::as_conversions,
        reason = "a test that panics is a test that fails"
    )
)]

pub mod about;
pub mod app;
pub mod archive;
pub mod bluetooth;
pub mod consoles;
pub mod copies;
pub mod covers;
pub mod date;
pub mod draw;
pub mod drive;
pub mod emulator_settings;
pub mod files;
pub mod idle;
pub mod key;
pub mod levels;
pub mod library;
pub mod limits;
pub mod menu;
pub mod movie;
pub mod names;
pub mod pad;
pub mod player;
pub mod power;
pub mod saves;
pub mod script;
pub mod seats;
pub mod settings;
pub mod setup;
pub mod sound;
#[cfg(target_os = "linux")]
pub mod start;
pub mod sys;
mod test_folder;
pub mod text;
pub mod timer;
pub mod wifi;
pub mod zone;
