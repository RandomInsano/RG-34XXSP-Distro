//! A libretro emulator: a shared library that calls back with pictures and sound. The declarations follow
//! `libretro.h`, version 1 of its interface.
#![expect(
    unsafe_code,
    reason = "emulators are C libraries, and hand over pointers"
)]

use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::fmt;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use libloading::Library;

use crate::draw::pixel::{Pixel, PixelFormat};
use crate::limits::{EMULATOR_PICTURE_MAX_PIXELS, EMULATOR_SOUND_MAX_SAMPLES};
use crate::sound::Sample;

const API_VERSION: c_uint = 1;
const GET_CAN_DUPE: c_uint = 3;
const SET_PIXEL_FORMAT: c_uint = 10;

#[repr(C)]
struct SystemInfo {
    name: *const c_char,
    version: *const c_char,
    extensions: *const c_char,
    needs_path: bool,
    blocks_extracting: bool,
}

#[repr(C)]
#[derive(Default)]
struct AvInfo {
    base_width: c_uint,
    base_height: c_uint,
    max_width: c_uint,
    max_height: c_uint,
    aspect_ratio: f32,
    pictures_a_second: f64,
    samples_a_second: f64,
}

#[repr(C)]
struct GameInfo {
    path: *const c_char,
    data: *const c_void,
    size: usize,
    meta: *const c_char,
}

type Environment = extern "C" fn(c_uint, *mut c_void) -> bool;
type VideoRefresh = extern "C" fn(*const c_void, c_uint, c_uint, usize);
type AudioSample = extern "C" fn(i16, i16);
type AudioBatch = extern "C" fn(*const Sample, usize) -> usize;
type InputPoll = extern "C" fn();
type InputState = extern "C" fn(c_uint, c_uint, c_uint, c_uint) -> i16;

/// What an emulator made in one step.
#[derive(Debug)]
pub struct Output {
    format: PixelFormat,
    /// Width of the picture.
    pub width: usize,
    /// The picture, row by row. Stays as it was when the emulator had nothing new.
    pub pixels: Vec<Pixel>,
    /// The sound of this step only.
    pub samples: Vec<Sample>,
}

/// An emulator calls back without saying which one it is, so there is one place for what it hands over. That is
/// enough: each game runs in a program of its own.
static OUTPUT: Mutex<Output> = Mutex::new(Output {
    format: PixelFormat::Rgb555,
    width: 0,
    pixels: Vec::new(),
    samples: Vec::new(),
});
static LOADED: AtomicBool = AtomicBool::new(false);

fn output() -> MutexGuard<'static, Output> {
    OUTPUT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why there is no emulator, or no game in it.
#[derive(Debug)]
pub enum Error {
    /// This program already has an emulator.
    AlreadyLoaded,
    /// The file is not an emulator, or not one for this device.
    NotAnEmulator(libloading::Error),
    /// It speaks another version of libretro.
    OtherVersion(u32),
    /// The game's name or file cannot be passed on.
    GameFile(io::Error),
    /// The emulator does not accept the game.
    GameRefused,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyLoaded => formatter.write_str("an emulator is already loaded"),
            Self::NotAnEmulator(error) => write!(formatter, "this is not an emulator: {error}"),
            Self::OtherVersion(version) => {
                write!(formatter, "the emulator uses libretro {version}, not 1")
            }
            Self::GameFile(error) => write!(formatter, "the game cannot be read: {error}"),
            Self::GameRefused => formatter.write_str("the emulator does not accept this game"),
        }
    }
}

impl std::error::Error for Error {}

impl From<libloading::Error> for Error {
    fn from(error: libloading::Error) -> Self {
        Self::NotAnEmulator(error)
    }
}

/// An emulator with a game in it.
#[derive(Debug)]
pub struct Emulator {
    /// The emulator's name for itself.
    pub name: String,
    /// How many steps make a second.
    pub pictures_a_second: f64,
    /// How many samples of sound make a second.
    pub samples_a_second: f64,
    run: extern "C" fn(),
    /// Some emulators keep reading from here.
    _game: Vec<u8>,
}

impl Emulator {
    /// Loads an emulator and starts a game in it. Works once in a program's life.
    ///
    /// # Errors
    ///
    /// See [`Error`].
    pub fn start(emulator: &Path, game: &Path) -> Result<Self, Error> {
        if LOADED.swap(true, Ordering::Relaxed) {
            return Err(Error::AlreadyLoaded);
        }
        let library = open(emulator)?;
        let version = function::<extern "C" fn() -> c_uint>(library, c"retro_api_version")?();
        if version != API_VERSION {
            return Err(Error::OtherVersion(version));
        }
        let name = name_of(library)?;
        connect(library)?;
        let game = load_game(library, game)?;
        let mut info = AvInfo::default();
        function::<extern "C" fn(&mut AvInfo)>(library, c"retro_get_system_av_info")?(&mut info);
        Ok(Self {
            name,
            pictures_a_second: info.pictures_a_second,
            samples_a_second: info.samples_a_second,
            run: function(library, c"retro_run")?,
            _game: game,
        })
    }

    /// Lets the game go on for one picture.
    pub fn step(&mut self) -> MutexGuard<'_, Output> {
        output().samples.clear();
        (self.run)();
        output()
    }
}

/// Opens the library for good: emulators leave threads and handlers behind that would outlive it.
fn open(path: &Path) -> Result<&'static Library, Error> {
    // SAFETY: opening runs the library's own start-up code. The emulators come with the menus, from our build.
    let library = unsafe { Library::new(path) }?;
    Ok(Box::leak(Box::new(library)))
}

/// Looks up a function. `F` has to be its type in `libretro.h`: nothing checks that.
fn function<F: Copy>(library: &'static Library, name: &CStr) -> Result<F, Error> {
    // SAFETY: every call in this module names a function of libretro.h with the type it has there, and the library
    // is never closed.
    let symbol = unsafe { library.get::<F>(name) }?;
    Ok(*symbol)
}

fn name_of(library: &'static Library) -> Result<String, Error> {
    let mut info = SystemInfo {
        name: ptr::null(),
        version: ptr::null(),
        extensions: ptr::null(),
        needs_path: false,
        blocks_extracting: false,
    };
    function::<extern "C" fn(&mut SystemInfo)>(library, c"retro_get_system_info")?(&mut info);
    if info.name.is_null() {
        return Ok(String::new());
    }
    // SAFETY: not null, and libretro.h promises text that ends in a zero and stays.
    let name = unsafe { CStr::from_ptr(info.name) };
    Ok(name.to_string_lossy().into_owned())
}

/// Gives the emulator its callbacks, in the order libretro.h asks for: the environment before the rest.
fn connect(library: &'static Library) -> Result<(), Error> {
    function::<extern "C" fn(Environment)>(library, c"retro_set_environment")?(environment);
    function::<extern "C" fn()>(library, c"retro_init")?();
    function::<extern "C" fn(VideoRefresh)>(library, c"retro_set_video_refresh")?(video_refresh);
    function::<extern "C" fn(AudioSample)>(library, c"retro_set_audio_sample")?(audio_sample);
    function::<extern "C" fn(AudioBatch)>(library, c"retro_set_audio_sample_batch")?(audio_batch);
    function::<extern "C" fn(InputPoll)>(library, c"retro_set_input_poll")?(input_poll);
    function::<extern "C" fn(InputState)>(library, c"retro_set_input_state")?(input_state);
    Ok(())
}

fn load_game(library: &'static Library, path: &Path) -> Result<Vec<u8>, Error> {
    let game = std::fs::read(path).map_err(Error::GameFile)?;
    let path = CString::new(path.as_os_str().as_bytes())
        .map_err(|error| Error::GameFile(io::Error::other(error)))?;
    let info = GameInfo {
        path: path.as_ptr(),
        data: game.as_ptr().cast(),
        size: game.len(),
        meta: ptr::null(),
    };
    if function::<extern "C" fn(&GameInfo) -> bool>(library, c"retro_load_game")?(&info) {
        Ok(game)
    } else {
        Err(Error::GameRefused)
    }
}

/// Answers an emulator's question. "No" is always allowed.
extern "C" fn environment(question: c_uint, data: *mut c_void) -> bool {
    if data.is_null() {
        return false;
    }
    match question {
        GET_CAN_DUPE => {
            // SAFETY: not null, and libretro.h says that this points to a bool.
            unsafe { data.cast::<bool>().write(true) };
            true
        }
        SET_PIXEL_FORMAT => {
            // SAFETY: not null, and libretro.h says that this points to an enum, which is an int in C.
            let format = match unsafe { data.cast::<c_int>().read() } {
                0 => PixelFormat::Rgb555,
                1 => PixelFormat::Xrgb8888,
                2 => PixelFormat::Rgb565,
                _ => return false,
            };
            output().format = format;
            true
        }
        _ => false,
    }
}

extern "C" fn video_refresh(data: *const c_void, width: c_uint, height: c_uint, pitch: usize) {
    let mut output = output();
    let Some((row, length)) = sizes(output.format, width, height, pitch) else {
        return;
    };
    // Null means that the last picture stays.
    if data.is_null() {
        return;
    }
    // SAFETY: not null, and libretro.h promises rows of `width` pixels, `pitch` bytes apart. The last one may end
    // without the space that follows the others, which `length` leaves out.
    let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), length) };
    let format = output.format;
    output.width = row.checked_div(format.size()).unwrap_or_default();
    output.pixels.clear();
    for line in bytes.chunks(pitch) {
        format.append_row(line.get(..row).unwrap_or_default(), &mut output.pixels);
    }
}

/// The bytes in a row and in the whole picture, if they make sense.
fn sizes(
    format: PixelFormat,
    width: c_uint,
    height: c_uint,
    pitch: usize,
) -> Option<(usize, usize)> {
    let width = usize::try_from(width).ok()?;
    let height = usize::try_from(height).ok()?;
    let pixels = width.checked_mul(height)?;
    let row = width.checked_mul(format.size())?;
    let length = height
        .checked_sub(1)?
        .checked_mul(pitch)?
        .checked_add(row)?;
    let sensible = pixels > 0 && pixels <= EMULATOR_PICTURE_MAX_PIXELS && row <= pitch;
    sensible.then_some((row, length))
}

extern "C" fn audio_sample(left: i16, right: i16) {
    keep(&[[left, right]]);
}

extern "C" fn audio_batch(data: *const Sample, count: usize) -> usize {
    if !data.is_null() && count <= EMULATOR_SOUND_MAX_SAMPLES {
        // SAFETY: not null, and libretro.h promises `count` pairs of left and right.
        keep(unsafe { std::slice::from_raw_parts(data, count) });
    }
    count
}

fn keep(samples: &[Sample]) {
    let mut output = output();
    if output.samples.len() < EMULATOR_SOUND_MAX_SAMPLES {
        output.samples.extend_from_slice(samples);
    }
}

extern "C" fn input_poll() {}

/// No button is pressed.
extern "C" fn input_state(_port: c_uint, _device: c_uint, _index: c_uint, _id: c_uint) -> i16 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_with_impossible_sizes_is_refused() {
        let sizes = |width, height, pitch| sizes(PixelFormat::Rgb565, width, height, pitch);
        assert_eq!(sizes(256, 240, 512), Some((512, 512 * 240)));
        assert_eq!(sizes(256, 2, 600), Some((512, 600 + 512)));
        assert_eq!(sizes(256, 240, 511), None);
        assert_eq!(sizes(0, 240, 512), None);
        assert_eq!(sizes(256, 0, 512), None);
        assert_eq!(sizes(u32::MAX, u32::MAX, usize::MAX), None);
    }

    #[test]
    fn a_missing_file_is_not_an_emulator() {
        let result = open(Path::new("/nonexistent.so"));
        assert!(matches!(result, Err(Error::NotAnEmulator(_))));
    }
}
