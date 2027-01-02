//! Pictures in memory. Calculates freely, so nothing here may take sizes from a file unchecked.
#![expect(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    reason = "places on the screen and shares of a colour are small numbers"
)]

pub mod area;
pub mod canvas;
pub mod colour;
pub mod consoles;
pub mod enlarge;
pub mod film;
pub mod level;
mod marks;
pub mod motion;
pub mod panel;
pub mod picture;
pub mod pixel;
pub mod playing;
pub mod resting;
pub mod screens;
pub mod shelf;
pub mod text;
pub mod widgets;

/// Width of the handheld's screen, in pixels.
pub const SCREEN_WIDTH: usize = 720;
/// Height of the handheld's screen, in pixels.
pub const SCREEN_HEIGHT: usize = 480;
