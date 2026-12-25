//! A libretro emulator: a shared library that calls back with pictures and sound. The declarations follow
//! `libretro.h`, version 1 of its interface.
#![expect(
    unsafe_code,
    reason = "emulators are C libraries, and hand over pointers"
)]

mod callbacks;

use std::ffi::{CStr, CString, c_char, c_uint, c_void};
use std::fmt;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr;
use std::sync::MutexGuard;
use std::sync::atomic::{AtomicBool, Ordering};

use libloading::Library;

use crate::limits::{EMULATOR_MEMORY_MAX_SIZE, EMULATOR_STATE_MAX_SIZE};
use callbacks::{
    AudioBatch, AudioSample, AvInfo, Environment, InputPoll, InputState, VideoRefresh,
};
pub use callbacks::{Folders, Output, hold_buttons};

const API_VERSION: c_uint = 1;
/// The gamepad that every console has, as libretro numbers it.
const JOYPAD: c_uint = 1;

#[repr(C)]
struct SystemInfo {
    name: *const c_char,
    version: *const c_char,
    extensions: *const c_char,
    needs_path: bool,
    blocks_extracting: bool,
}

#[repr(C)]
struct GameInfo {
    path: *const c_char,
    data: *const c_void,
    size: usize,
    meta: *const c_char,
}

static LOADED: AtomicBool = AtomicBool::new(false);

/// Memory of the console that outlives the power switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Memory {
    /// What the cartridge or memory card holds.
    Saves,
    /// The clock of a cartridge that has one.
    Clock,
}

impl Memory {
    /// Every kind.
    pub const ALL: [Self; 2] = [Self::Saves, Self::Clock];

    const fn number(self) -> c_uint {
        match self {
            Self::Saves => 0,
            Self::Clock => 1,
        }
    }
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
    /// The emulator does not accept the save state.
    StateRefused,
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
            Self::StateRefused => formatter.write_str("the emulator does not accept this state"),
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
    library: &'static Library,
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
    pub fn start(emulator: &Path, game: &Path, folders: Folders) -> Result<Self, Error> {
        if LOADED.swap(true, Ordering::Relaxed) {
            return Err(Error::AlreadyLoaded);
        }
        let library = open(emulator)?;
        let version = function::<extern "C" fn() -> c_uint>(library, c"retro_api_version")?();
        if version != API_VERSION {
            return Err(Error::OtherVersion(version));
        }
        callbacks::set_folders(folders);
        let info = describe(library)?;
        connect(library)?;
        let game = load_game(library, game, &info)?;
        let mut av_info = AvInfo::default();
        function::<extern "C" fn(&mut AvInfo)>(library, c"retro_get_system_av_info")?(&mut av_info);
        callbacks::output().set(&av_info);
        let set_device = c"retro_set_controller_port_device";
        function::<extern "C" fn(c_uint, c_uint)>(library, set_device)?(0, JOYPAD);
        Ok(Self {
            name: name_in(&info),
            library,
            run: function(library, c"retro_run")?,
            _game: game,
        })
    }

    /// Lets the game go on for one picture.
    pub fn step(&mut self) -> MutexGuard<'_, Output> {
        callbacks::output().samples.clear();
        (self.run)();
        callbacks::output()
    }

    /// What the last step made.
    pub fn output(&mut self) -> MutexGuard<'_, Output> {
        callbacks::output()
    }

    /// Everything about where the game is now. `None` if the emulator cannot say.
    pub fn state(&mut self) -> Option<Vec<u8>> {
        let size = function::<extern "C" fn() -> usize>(self.library, c"retro_serialize_size");
        let size = size.ok()?();
        if size == 0 || size > EMULATOR_STATE_MAX_SIZE {
            return None;
        }
        let mut state = vec![0; size];
        let save = c"retro_serialize";
        let save =
            function::<extern "C" fn(*mut c_void, usize) -> bool>(self.library, save).ok()?;
        save(state.as_mut_ptr().cast(), size).then_some(state)
    }

    /// Goes to where the game was when [`Self::state`] was asked.
    ///
    /// # Errors
    ///
    /// When the emulator does not take it. Some only do so after the first step.
    pub fn restore(&mut self, state: &[u8]) -> Result<(), Error> {
        let load = c"retro_unserialize";
        let load = function::<extern "C" fn(*const c_void, usize) -> bool>(self.library, load)?;
        if load(state.as_ptr().cast(), state.len()) {
            Ok(())
        } else {
            Err(Error::StateRefused)
        }
    }

    /// Memory that outlives the power switch, as the game sees it. Empty if there is none.
    pub fn memory(&mut self, kind: Memory) -> &mut [u8] {
        let get_size = c"retro_get_memory_size";
        let get_size = function::<extern "C" fn(c_uint) -> usize>(self.library, get_size);
        let get_data = c"retro_get_memory_data";
        let get_data = function::<extern "C" fn(c_uint) -> *mut c_void>(self.library, get_data);
        let (Ok(get_size), Ok(get_data)) = (get_size, get_data) else {
            return &mut [];
        };
        let (size, data) = (get_size(kind.number()), get_data(kind.number()));
        if data.is_null() || size > EMULATOR_MEMORY_MAX_SIZE {
            return &mut [];
        }
        // SAFETY: not null, and libretro.h promises this many bytes there. Only the emulator uses them otherwise, and
        // it does nothing while its owner is borrowed.
        unsafe { std::slice::from_raw_parts_mut(data.cast(), size) }
    }

    /// Takes the game out and stops the emulator. Its library stays loaded.
    pub fn stop(self) {
        for name in [c"retro_unload_game", c"retro_deinit"] {
            if let Ok(stop) = function::<extern "C" fn()>(self.library, name) {
                stop();
            }
        }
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

fn describe(library: &'static Library) -> Result<SystemInfo, Error> {
    let mut info = SystemInfo {
        name: ptr::null(),
        version: ptr::null(),
        extensions: ptr::null(),
        needs_path: false,
        blocks_extracting: false,
    };
    function::<extern "C" fn(&mut SystemInfo)>(library, c"retro_get_system_info")?(&mut info);
    Ok(info)
}

fn name_in(info: &SystemInfo) -> String {
    if info.name.is_null() {
        return String::new();
    }
    // SAFETY: not null, and libretro.h promises text that ends in a zero and stays.
    let name = unsafe { CStr::from_ptr(info.name) };
    name.to_string_lossy().into_owned()
}

/// Gives the emulator its callbacks, in the order libretro.h asks for: the environment before the rest.
fn connect(library: &'static Library) -> Result<(), Error> {
    function::<extern "C" fn(Environment)>(library, c"retro_set_environment")?(
        callbacks::environment,
    );
    function::<extern "C" fn()>(library, c"retro_init")?();
    function::<extern "C" fn(VideoRefresh)>(library, c"retro_set_video_refresh")?(
        callbacks::video_refresh,
    );
    function::<extern "C" fn(AudioSample)>(library, c"retro_set_audio_sample")?(
        callbacks::audio_sample,
    );
    function::<extern "C" fn(AudioBatch)>(library, c"retro_set_audio_sample_batch")?(
        callbacks::audio_batch,
    );
    function::<extern "C" fn(InputPoll)>(library, c"retro_set_input_poll")?(callbacks::input_poll);
    function::<extern "C" fn(InputState)>(library, c"retro_set_input_state")?(
        callbacks::input_state,
    );
    Ok(())
}

fn load_game(
    library: &'static Library,
    path: &Path,
    system: &SystemInfo,
) -> Result<Vec<u8>, Error> {
    // Emulators that want a path read the file themselves: a disc is too large to keep here.
    let game = if system.needs_path {
        Vec::new()
    } else {
        std::fs::read(path).map_err(Error::GameFile)?
    };
    let path = CString::new(path.as_os_str().as_bytes())
        .map_err(|error| Error::GameFile(io::Error::other(error)))?;
    let info = GameInfo {
        path: path.as_ptr(),
        data: if system.needs_path {
            ptr::null()
        } else {
            game.as_ptr().cast()
        },
        size: game.len(),
        meta: ptr::null(),
    };
    if function::<extern "C" fn(&GameInfo) -> bool>(library, c"retro_load_game")?(&info) {
        Ok(game)
    } else {
        Err(Error::GameRefused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_is_not_an_emulator() {
        let result = open(Path::new("/nonexistent.so"));
        assert!(matches!(result, Err(Error::NotAnEmulator(_))));
    }
}
