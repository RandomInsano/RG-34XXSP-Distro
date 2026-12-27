//! The light behind the screen, while the screen rests. What it was before is kept in a file, so that it also comes back
//! after a crash, and so that switching off does not keep the low light for the next start (`S20hardware`).

use std::fs;
use std::io;
use std::path::PathBuf;

use crate::levels::Dial;

/// What the light was before.
const BEFORE: &str = "/run/rg-backlight";
/// The light of a resting screen is this part of what it was.
const PART: u32 = 4;

fn folder() -> io::Result<PathBuf> {
    let mut lights = fs::read_dir("/sys/class/backlight")?.flatten();
    let light = lights.next().ok_or(io::ErrorKind::NotFound)?;
    Ok(light.path())
}

fn light() -> io::Result<PathBuf> {
    Ok(folder()?.join("brightness"))
}

/// The most that the light can be set to.
fn most() -> io::Result<u32> {
    number(&fs::read_to_string(folder()?.join("max_brightness"))?)
}

/// How bright the user has the screen, also while it rests.
///
/// # Errors
///
/// When there is no light.
pub fn step() -> io::Result<u8> {
    let now = if fs::exists(BEFORE)? {
        fs::read_to_string(BEFORE)?
    } else {
        fs::read_to_string(light()?)?
    };
    Ok(Dial::Light.step(number(&now)?, most()?))
}

/// Sets that. A screen that rests does so no more.
///
/// # Errors
///
/// When there is no light, or it cannot be set.
pub fn set_step(step: u8) -> io::Result<()> {
    let value = Dial::Light.value(step, most()?);
    fs::write(light()?, value.to_string())?;
    if fs::exists(BEFORE)? {
        fs::remove_file(BEFORE)?;
    }
    Ok(())
}

fn number(text: &str) -> io::Result<u32> {
    text.trim().parse().map_err(io::Error::other)
}

const fn low(before: u32) -> u32 {
    let low = before / PART;
    if low == 0 { 1 } else { low }
}

/// Lowers the light. Nothing happens if it is low already.
///
/// # Errors
///
/// When there is no light, or it cannot be set.
pub fn dim() -> io::Result<()> {
    if fs::exists(BEFORE)? {
        return Ok(());
    }
    let light = light()?;
    let before = number(&fs::read_to_string(&light)?)?;
    fs::write(BEFORE, before.to_string())?;
    fs::write(light, low(before).to_string())
}

/// Puts the light back to what it was, unless someone has changed it since. Nothing happens if it was not lowered.
///
/// # Errors
///
/// When it cannot be set.
pub fn restore() -> io::Result<()> {
    if !fs::exists(BEFORE)? {
        return Ok(());
    }
    let light = light()?;
    let before = number(&fs::read_to_string(BEFORE)?)?;
    if number(&fs::read_to_string(&light)?)? == low(before) {
        fs::write(light, before.to_string())?;
    }
    fs::remove_file(BEFORE)
}
