//! Drawing with the graphics chip into buffers that the screen can show, through GBM and EGL. The declarations follow
//! `gbm.h` and `egl.h`.
#![expect(unsafe_code, reason = "GBM and EGL are C libraries")]

use std::ffi::{c_char, c_int, c_uint, c_void};
use std::path::Path;
use std::ptr::null_mut;

use crate::draw::pixel::Pixel;
use crate::draw::{SCREEN_HEIGHT, SCREEN_WIDTH};
use crate::sys::library::{function, open};
use crate::sys::screen::ChipBuffer;

type Pointer = *mut c_void;

const WIDTH: u32 = 720;
const HEIGHT: u32 = 480;
/// `XR24`: blue, green, red and a byte that is ignored, as the screen has it.
const FORMAT: u32 = 0x3432_5258;
/// To be shown on the screen, and drawn to by the chip.
const USES: u32 = 1 | 4;
const FOR_READING: u32 = 1;

// From egl.h
const PLATFORM_GBM: c_uint = 0x31D7;
const OPENGL_ES: c_uint = 0x30A0;
const END: c_int = 0x3038;
/// A window, in OpenGL ES 2 or later, with a depth of 16 bits and 8 bits for each colour.
const WANTED: [c_int; 13] = [
    0x3033, 4, 0x3040, 4, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3025, 16, END,
];
/// Which of GBM's formats a configuration is for.
const NATIVE_FORMAT: c_int = 0x302E;
/// The lowest version. The driver gives the highest that is compatible.
const CONTEXT: [c_int; 3] = [0x3098, 2, END];

macro_rules! functions {
    ($name:ident { $($field:ident: $symbol:literal, $kind:ty;)* }) => {
        #[derive(Clone, Copy)]
        struct $name { $($field: $kind,)* }

        impl $name {
            fn load(file: &str) -> Result<Self, libloading::Error> {
                let library = open(Path::new(file))?;
                Ok(Self { $($field: function(library, $symbol)?,)* })
            }
        }
    };
}

functions!(Gbm {
    create_device: c"gbm_create_device", extern "C" fn(c_int) -> Pointer;
    create_surface: c"gbm_surface_create", extern "C" fn(Pointer, u32, u32, u32, u32) -> Pointer;
    lock: c"gbm_surface_lock_front_buffer", extern "C" fn(Pointer) -> Pointer;
    release: c"gbm_surface_release_buffer", extern "C" fn(Pointer, Pointer);
    handle: c"gbm_bo_get_handle", extern "C" fn(Pointer) -> u64;
    pitch: c"gbm_bo_get_stride", extern "C" fn(Pointer) -> u32;
    map: c"gbm_bo_map", Map;
    unmap: c"gbm_bo_unmap", extern "C" fn(Pointer, Pointer);
});

type Map = extern "C" fn(Pointer, u32, u32, u32, u32, u32, &mut u32, &mut Pointer) -> *const Pixel;
type Choose = extern "C" fn(Pointer, *const c_int, *mut Pointer, c_int, &mut c_int) -> c_uint;

functions!(Egl {
    display: c"eglGetPlatformDisplay", extern "C" fn(c_uint, Pointer, *const isize) -> Pointer;
    initialize: c"eglInitialize", extern "C" fn(Pointer, *mut c_int, *mut c_int) -> c_uint;
    bind: c"eglBindAPI", extern "C" fn(c_uint) -> c_uint;
    choose: c"eglChooseConfig", Choose;
    about: c"eglGetConfigAttrib", extern "C" fn(Pointer, Pointer, c_int, &mut c_int) -> c_uint;
    create_context: c"eglCreateContext",
        extern "C" fn(Pointer, Pointer, Pointer, *const c_int) -> Pointer;
    create_surface: c"eglCreateWindowSurface",
        extern "C" fn(Pointer, Pointer, Pointer, *const c_int) -> Pointer;
    make_current: c"eglMakeCurrent", extern "C" fn(Pointer, Pointer, Pointer, Pointer) -> c_uint;
    swap: c"eglSwapBuffers", extern "C" fn(Pointer, Pointer) -> c_uint;
    look_up: c"eglGetProcAddress", extern "C" fn(*const c_char) -> Pointer;
});

/// A picture that the chip has finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Finished(Pointer);

// SAFETY: only a name for a buffer here. What is done with it goes through [`Graphics`].
unsafe impl Send for Finished {}

/// The chip, set up to draw pictures for the screen.
pub(super) struct Graphics {
    gbm: Gbm,
    egl: Egl,
    buffers: Pointer,
    display: Pointer,
    context: Pointer,
    window: Pointer,
}

// SAFETY: GBM and EGL may be used from any thread. Only the context belongs to the thread that called `start`, and
// `video` lets no other thread finish a picture.
unsafe impl Send for Graphics {}

fn some(what: &'static str, pointer: Pointer) -> Result<Pointer, &'static str> {
    if pointer.is_null() {
        Err(what)
    } else {
        Ok(pointer)
    }
}

/// The configuration for the screen's format.
fn choose(egl: &Egl, display: Pointer) -> Result<Pointer, &'static str> {
    let mut found = [null_mut(); 64];
    let mut count = 0;
    (egl.choose)(display, WANTED.as_ptr(), found.as_mut_ptr(), 64, &mut count);
    let count = usize::try_from(count).unwrap_or_default();
    let fits = |config: &Pointer| {
        let mut format = 0;
        (egl.about)(display, *config, NATIVE_FORMAT, &mut format);
        u32::try_from(format) == Ok(FORMAT)
    };
    let config = found.into_iter().take(count).find(fits);
    config.ok_or("no configuration for this screen")
}

impl Graphics {
    /// Sets the chip up for the screen with this file descriptor. From now on it draws for the calling thread.
    pub(super) fn start(screen: c_int) -> Result<Self, String> {
        let gbm = Gbm::load("libgbm.so.1").map_err(|error| error.to_string())?;
        let egl = Egl::load("libEGL.so.1").map_err(|error| error.to_string())?;
        Ok(Self::set_up(gbm, egl, screen)?)
    }

    fn set_up(gbm: Gbm, egl: Egl, screen: c_int) -> Result<Self, &'static str> {
        let device = some("no GBM device", (gbm.create_device)(screen))?;
        let buffers = (gbm.create_surface)(device, WIDTH, HEIGHT, FORMAT, USES);
        let buffers = some("no buffers for the screen", buffers)?;
        let display = (egl.display)(PLATFORM_GBM, device, std::ptr::null());
        let display = some("no EGL display", display)?;
        if (egl.initialize)(display, null_mut(), null_mut()) == 0 || (egl.bind)(OPENGL_ES) == 0 {
            return Err("EGL does not start");
        }
        let config = choose(&egl, display)?;
        let context = (egl.create_context)(display, config, null_mut(), CONTEXT.as_ptr());
        let context = some("no OpenGL ES", context)?;
        let window = (egl.create_surface)(display, config, buffers, std::ptr::null());
        let window = some("no EGL surface", window)?;
        if (egl.make_current)(display, window, window, context) == 0 {
            return Err("OpenGL ES cannot draw");
        }
        Ok(Self {
            gbm,
            egl,
            buffers,
            display,
            context,
            window,
        })
    }

    /// The address of one of OpenGL's functions.
    pub(super) fn look_up(&self, name: *const c_char) -> Pointer {
        (self.egl.look_up)(name)
    }

    /// Finishes the picture that is being drawn. It has to be given back.
    pub(super) fn finish(&self) -> Option<Finished> {
        if (self.egl.swap)(self.display, self.window) == 0 {
            return None;
        }
        let buffer = (self.gbm.lock)(self.buffers);
        (!buffer.is_null()).then_some(Finished(buffer))
    }

    /// Lets the chip draw into this buffer again.
    pub(super) fn give_back(&self, picture: Finished) {
        (self.gbm.release)(self.buffers, picture.0);
    }

    /// What the screen needs to know to show it.
    pub(super) fn describe(&self, picture: Finished) -> Option<ChipBuffer> {
        // A handle fills the lower half only: it is one form of several, and the largest has 64 bits.
        let handle = (self.gbm.handle)(picture.0) & u64::from(u32::MAX);
        ChipBuffer::new(u32::try_from(handle).ok()?, (self.gbm.pitch)(picture.0))
    }

    /// A copy of the picture.
    pub(super) fn copy(&self, picture: Finished) -> Option<Vec<Pixel>> {
        let (mut pitch, mut mapping) = (0, null_mut());
        let map = self.gbm.map;
        let start = map(
            picture.0,
            0,
            0,
            WIDTH,
            HEIGHT,
            FOR_READING,
            &mut pitch,
            &mut mapping,
        );
        let row_length = usize::try_from(pitch)
            .ok()?
            .checked_div(size_of::<Pixel>())?;
        if start.is_null() || row_length < SCREEN_WIDTH {
            return None;
        }
        // SAFETY: not null, and gbm.h promises this many rows of `pitch` bytes there until it is unmapped below.
        let mapped =
            unsafe { std::slice::from_raw_parts(start, row_length.checked_mul(SCREEN_HEIGHT)?) };
        let rows = mapped.chunks_exact(row_length);
        let pixels = rows.filter_map(|row| row.get(..SCREEN_WIDTH)).flatten();
        let pixels = pixels.copied().collect();
        (self.gbm.unmap)(picture.0, mapping);
        Some(pixels)
    }

    /// Takes the chip away from the calling thread.
    pub(super) fn stop(&self) {
        let nothing = null_mut();
        (self.egl.make_current)(self.display, nothing, nothing, nothing);
    }
}

impl std::fmt::Debug for Graphics {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let context = self.context;
        formatter
            .debug_struct("Graphics")
            .field("context", &context)
            .finish_non_exhaustive()
    }
}
