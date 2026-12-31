//! For emulators that draw with the graphics chip. They ask for it with `RETRO_ENVIRONMENT_SET_HW_RENDER`, draw into a
//! buffer that the screen can show, and only say when a picture is done: nothing is copied while a game is played.

mod graphics;

use std::ffi::{c_char, c_int, c_uint, c_void};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{Error, callbacks};
use crate::draw::{SCREEN_HEIGHT, SCREEN_WIDTH};
use crate::sys::screen::{Adopted, Screen};
use graphics::{Finished, Graphics, LookUp};

/// OpenGL ES 2, 3 and "the version I say", as libretro.h numbers them.
const KINDS: [c_int; 3] = [2, 4, 5];

type Event = extern "C" fn();

/// What an emulator says about the drawing it wants to do, and where it finds what it needs for that.
#[repr(C)]
#[derive(Debug)]
pub(super) struct Request {
    kind: c_int,
    reset: Option<Event>,
    framebuffer: Option<extern "C" fn() -> usize>,
    look_up: Option<LookUp>,
    has_depth: bool,
    has_stencil: bool,
    is_bottom_first: bool,
    version: [c_uint; 2],
    keeps_context: bool,
    destroy: Option<Event>,
    is_debugged: bool,
}

/// What the emulator wants to hear.
#[derive(Clone, Copy, Debug)]
struct Events {
    /// It can draw from now on.
    reset: Event,
    /// It cannot any more.
    destroy: Option<Event>,
}

// The emulator does not say who it is when it calls, so this is in one place, as in `callbacks`.
static EVENTS: OnceLock<Events> = OnceLock::new();
static LOOK_UP: OnceLock<LookUp> = OnceLock::new();
/// A picture is done.
static IS_DRAWN: AtomicBool = AtomicBool::new(false);

/// Whether the emulator can have what it asks for.
pub(super) fn accept(request: &mut Request) -> bool {
    let Some(reset) = request.reset.filter(|_| KINDS.contains(&request.kind)) else {
        return false;
    };
    request.framebuffer = Some(framebuffer);
    request.look_up = Some(look_up);
    let destroy = request.destroy;
    EVENTS.set(Events { reset, destroy }).is_ok()
}

/// The screen's own buffer always has this number.
extern "C" fn framebuffer() -> usize {
    0
}

extern "C" fn look_up(name: *const c_char) -> *mut c_void {
    LOOK_UP.get().map_or(null_mut(), |look_up| look_up(name))
}

/// The emulator has drawn a picture.
pub(super) fn note_picture() {
    IS_DRAWN.store(true, Ordering::Relaxed);
}

/// A picture that the screen has been given.
#[derive(Clone, Copy, Debug)]
struct Shown {
    picture: Finished,
    buffer: Adopted,
}

/// The chip, and the pictures that the emulator has drawn with it.
#[derive(Debug)]
pub(super) struct Chip {
    graphics: Graphics,
    /// Lets the emulator go on for one picture.
    run: Event,
    events: Events,
    /// Open while there is no screen.
    _card: Option<File>,
    newest: Option<Finished>,
    /// The last one given to the screen, which may not be on it yet, and the one before.
    given: [Option<Shown>; 2],
    /// Something else was on the screen since then.
    is_covered: bool,
    /// The newest was copied for the menus.
    is_copied: bool,
}

/// The chip without a screen, for a test.
fn open_card() -> Result<File, Error> {
    let mut paths = (0..4).map(|number| format!("/dev/dri/card{number}"));
    let card = paths.find_map(|path| File::options().read(true).write(true).open(path).ok());
    card.ok_or_else(|| Error::NoChip("there is none".to_owned()))
}

impl Chip {
    /// Lets the emulator draw with the chip, if it wants to. From now on it must be called from this thread only.
    /// `screen` is the kernel's file for the screen, which has to stay open.
    pub(super) fn start(screen: Option<RawFd>, run: Event) -> Result<Option<Self>, Error> {
        let Some(events) = EVENTS.get().copied() else {
            return Ok(None);
        };
        let card = screen.is_none().then(open_card).transpose()?;
        let file = screen.or(card.as_ref().map(File::as_raw_fd));
        let graphics = Graphics::start(file.unwrap_or(-1)).map_err(Error::NoChip)?;
        LOOK_UP.get_or_init(|| graphics.look_up());
        (events.reset)();
        Ok(Some(Self {
            graphics,
            run,
            events,
            _card: card,
            newest: None,
            given: [None; 2],
            is_covered: false,
            is_copied: false,
        }))
    }

    /// Lets the game go on for one picture. Says whether it drew one.
    pub(super) fn step(&mut self) -> bool {
        (self.run)();
        self.finish()
    }

    /// Takes the picture that the emulator has drawn, if there is a new one.
    fn finish(&mut self) -> bool {
        if !IS_DRAWN.swap(false, Ordering::Relaxed) {
            return false;
        }
        let Some(picture) = self.graphics.finish() else {
            eprintln!("rg-front: the graphics chip did not finish a picture");
            return false;
        };
        let last = self.newest.replace(picture);
        self.is_copied = false;
        // The screen was still busy, so nobody has seen it.
        let is_given = |picture| {
            self.given
                .iter()
                .flatten()
                .any(|shown| shown.picture == picture)
        };
        if let Some(last) = last.filter(|last| !is_given(*last)) {
            self.graphics.give_back(last);
        }
        true
    }

    /// Puts the newest picture on the screen, if it is not there yet.
    pub(super) fn show(&mut self, screen: &mut Screen) -> io::Result<()> {
        let [last, before] = self.given;
        let Some(newest) = self.newest else {
            return Ok(());
        };
        if let Some(last) = last.filter(|last| last.picture == newest) {
            if std::mem::take(&mut self.is_covered) {
                screen.show_adopted(last.buffer)?;
            }
            return Ok(());
        }
        // This waits until the picture before is on the screen. So the one before that is not any more.
        let shown = self.put_on(screen, newest)?;
        self.is_covered = false;
        self.given = [Some(shown), last];
        if let Some(before) = before {
            screen.forget(before.buffer)?;
            self.graphics.give_back(before.picture);
        }
        Ok(())
    }

    /// The screen gets to know the buffer afresh each time. Mesa frees one it has not needed for a while, and the next
    /// has the same number: the screen would go on showing the old one, with a picture from long ago.
    fn put_on(&self, screen: &mut Screen, picture: Finished) -> io::Result<Shown> {
        let buffer = self.graphics.describe(picture);
        let buffer = screen.adopt(&buffer.ok_or(io::ErrorKind::InvalidData)?)?;
        screen.show_adopted(buffer)?;
        Ok(Shown { picture, buffer })
    }

    /// Copies the newest picture to [`super::Output`], for menus over it and for saves.
    pub(super) fn copy(&mut self) {
        self.is_covered = true;
        let Some(newest) = self.newest else {
            return;
        };
        // The emulator left room beside its picture itself. Each step brings back the shape it says.
        callbacks::output().shape = SCREEN_SHAPE;
        if self.is_copied {
            return;
        }
        if let Some(pixels) = self.graphics.copy(newest) {
            let mut output = callbacks::output();
            output.width = SCREEN_WIDTH;
            output.pixels = pixels;
            self.is_copied = true;
        }
    }

    /// Tells the emulator that it is about to lose the chip.
    pub(super) fn announce_end(&self) {
        if let Some(destroy) = self.events.destroy {
            destroy();
        }
    }

    /// The buffers stay until the program ends, as the screen may still show one.
    pub(super) fn stop(self) {
        self.graphics.stop();
    }
}

const SCREEN_SHAPE: f32 = 1.5;
const _: () = assert!(SCREEN_WIDTH * 2 == SCREEN_HEIGHT * 3, "the shape above");

#[cfg(test)]
mod tests {
    use super::*;

    extern "C" fn nothing() {}

    #[test]
    fn only_what_the_chip_can_do_is_promised() {
        let mut request = Request {
            kind: 1,
            reset: Some(nothing),
            framebuffer: None,
            look_up: None,
            has_depth: true,
            has_stencil: false,
            is_bottom_first: true,
            version: [3, 0],
            keeps_context: false,
            destroy: None,
            is_debugged: false,
        };
        // OpenGL for computers.
        assert!(!accept(&mut request));
        request.kind = 4;
        request.reset = None;
        assert!(!accept(&mut request));
        assert!(request.look_up.is_none() && EVENTS.get().is_none());
        request.reset = Some(nothing);
        assert!(accept(&mut request));
        assert_eq!(request.framebuffer.map(|number| number()), Some(0));
        // Without a chip there are no functions yet.
        assert!(request.look_up.unwrap()(c"glClear".as_ptr()).is_null());
    }
}
