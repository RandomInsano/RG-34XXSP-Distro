//! Puts the pictures of Mupen64Plus on our screen: the core calls these functions where it would open a window. Like a
//! libretro emulator, it does not say who it is, so everything is in one place.

use std::ffi::{c_char, c_int, c_uint, c_void};
use std::ptr::null_mut;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, ThreadId};

use super::graphics::{Finished, Graphics};
use crate::draw::pixel::Pixel;
use crate::sys::screen::{Adopted, ChipBuffer, Screen};

// From m64p_types.h
const SUCCESS: c_int = 0;
const INVALID: c_int = 5;
const SYSTEM_FAILED: c_int = 12;
const UNSUPPORTED: c_int = 13;
const OPENGL: c_int = 0;

/// The screen, which the game and its pause menu take turns to use.
pub type SharedScreen = Arc<Mutex<Screen>>;

/// The functions, as `m64p_video_extension_functions` lists them. Those that only say no are declared without the
/// arguments they do not look at.
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Functions {
    count: c_uint,
    start: extern "C" fn() -> c_int,
    quit: extern "C" fn() -> c_int,
    list_modes: extern "C" fn() -> c_int,
    list_rates: extern "C" fn() -> c_int,
    set_mode: extern "C" fn(c_int, c_int) -> c_int,
    set_mode_with_rate: extern "C" fn(c_int, c_int) -> c_int,
    look_up: extern "C" fn(*const c_char) -> *mut c_void,
    set_attribute: extern "C" fn() -> c_int,
    get_attribute: extern "C" fn() -> c_int,
    swap: extern "C" fn() -> c_int,
    set_caption: extern "C" fn() -> c_int,
    toggle_full_screen: extern "C" fn() -> c_int,
    resize: extern "C" fn() -> c_int,
    default_framebuffer: extern "C" fn() -> u32,
    start_for: extern "C" fn(c_int) -> c_int,
    vulkan_surface: extern "C" fn() -> c_int,
    vulkan_extensions: extern "C" fn() -> c_int,
}

pub(super) const FUNCTIONS: Functions = Functions {
    count: 17,
    start: accept,
    quit,
    list_modes: refuse,
    list_rates: refuse,
    set_mode,
    set_mode_with_rate: set_mode,
    look_up,
    set_attribute: accept,
    get_attribute: refuse,
    swap,
    set_caption: accept,
    toggle_full_screen: refuse,
    resize: refuse,
    default_framebuffer,
    start_for,
    vulkan_surface: refuse,
    vulkan_extensions: refuse,
};

/// Who has the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    Game,
    Menu,
}

/// The game's pictures.
#[derive(Debug)]
struct Pictures {
    graphics: Graphics,
    /// The only thread that may finish pictures.
    owner: ThreadId,
    /// Buffers the screen knows already. The chip uses a few of them in turn.
    adopted: Vec<(ChipBuffer, Adopted)>,
    /// The last one given to the screen, which may not be on it yet, and the one before.
    shown: [Option<Finished>; 2],
}

#[derive(Debug)]
struct Video {
    screen: Option<SharedScreen>,
    turn: Turn,
    pictures: Option<Pictures>,
}

static VIDEO: Mutex<Video> = Mutex::new(Video {
    screen: None,
    turn: Turn::Menu,
    pictures: None,
});

fn video() -> MutexGuard<'static, Video> {
    VIDEO.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The screen, once nobody else is using it.
pub fn lock(screen: &SharedScreen) -> MutexGuard<'_, Screen> {
    screen.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Says which screen to use.
pub fn show_on(screen: SharedScreen) {
    video().screen = Some(screen);
}

/// From now on the game's pictures are drawn but not shown. Gives the last one that was finished.
pub(super) fn hide() -> Option<Vec<Pixel>> {
    let mut video = video();
    video.turn = Turn::Menu;
    let pictures = video.pictures.as_ref()?;
    pictures.graphics.copy(pictures.shown.first().copied()??)
}

/// Shows the game's pictures from now on, and the last one at once: the next may take a while.
pub(super) fn reveal() {
    let mut video = video();
    video.turn = Turn::Game;
    let Video {
        screen: Some(screen),
        pictures: Some(pictures),
        ..
    } = &mut *video
    else {
        return;
    };
    if let [Some(last), _] = pictures.shown
        && let Err(error) = pictures.put_on(&mut lock(screen), last)
    {
        eprintln!("rg-front: the game's picture: {error}");
    }
}

impl Pictures {
    fn put_on(&mut self, screen: &mut Screen, picture: Finished) -> std::io::Result<()> {
        let Some(buffer) = self.graphics.describe(picture) else {
            return Err(std::io::ErrorKind::InvalidData.into());
        };
        let known = self.adopted.iter().find(|(known, _)| *known == buffer);
        let adopted = if let Some((_, adopted)) = known {
            *adopted
        } else {
            let adopted = screen.adopt(&buffer)?;
            self.adopted.push((buffer, adopted));
            adopted
        };
        screen.show_adopted(adopted)
    }

    /// Finishes the picture that is being drawn, and shows it if it is the game's turn.
    fn finish(&mut self, screen: &SharedScreen, turn: Turn) -> std::io::Result<()> {
        let failed = || std::io::Error::other("the graphics chip did not finish a picture");
        let picture = self.graphics.finish().ok_or_else(failed)?;
        if turn == Turn::Game {
            // This waits until the picture before is on the screen. So the one before that is not any more.
            self.put_on(&mut lock(screen), picture)?;
        }
        let [last, before] = self.shown;
        self.shown = [Some(picture), last];
        if let Some(before) = before {
            self.graphics.give_back(before);
        }
        Ok(())
    }
}

extern "C" fn accept() -> c_int {
    SUCCESS
}

extern "C" fn refuse() -> c_int {
    UNSUPPORTED
}

extern "C" fn default_framebuffer() -> u32 {
    0
}

extern "C" fn start_for(way: c_int) -> c_int {
    if way == OPENGL { SUCCESS } else { UNSUPPORTED }
}

extern "C" fn set_mode(width: c_int, height: c_int) -> c_int {
    if (width, height) != (720, 480) {
        return INVALID;
    }
    let mut video = video();
    let Some(screen) = &video.screen else {
        return SYSTEM_FAILED;
    };
    let descriptor = lock(screen).descriptor();
    match Graphics::start(descriptor) {
        Ok(graphics) => {
            video.pictures = Some(Pictures {
                graphics,
                owner: thread::current().id(),
                adopted: Vec::new(),
                shown: [None; 2],
            });
            SUCCESS
        }
        Err(error) => {
            eprintln!("rg-front: the graphics chip: {error}");
            SYSTEM_FAILED
        }
    }
}

extern "C" fn look_up(name: *const c_char) -> *mut c_void {
    let video = video();
    let pictures = video.pictures.as_ref();
    pictures.map_or(null_mut(), |pictures| pictures.graphics.look_up(name))
}

extern "C" fn swap() -> c_int {
    let mut video = video();
    let turn = video.turn;
    let Video {
        screen: Some(screen),
        pictures: Some(pictures),
        ..
    } = &mut *video
    else {
        return SYSTEM_FAILED;
    };
    // While paused, the core calls this from the game's thread too, where there is nothing to finish.
    if pictures.owner != thread::current().id() {
        return SUCCESS;
    }
    if let Err(error) = pictures.finish(screen, turn) {
        eprintln!("rg-front: the game's picture: {error}");
        return SYSTEM_FAILED;
    }
    SUCCESS
}

extern "C" fn quit() -> c_int {
    // The buffers stay until the program ends, as the screen may still show one.
    if let Some(pictures) = &video().pictures {
        pictures.graphics.stop();
    }
    SUCCESS
}
