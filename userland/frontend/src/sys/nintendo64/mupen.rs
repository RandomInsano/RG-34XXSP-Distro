//! What Mupen64Plus can be told, and what it tells. The declarations follow `m64p_types.h`, `m64p_frontend.h` and
//! `m64p_config.h`.
#![expect(unsafe_code, reason = "Mupen64Plus is a C library")]

use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use libloading::Library;

use super::settings::{Setting, Value};
use super::video::{self, Functions};
use crate::shared_saves::Cartridge;
use crate::sys::emulator::Error;
use crate::sys::library::{function, open, open_with_handle};

/// Version 2.1.5 of the interface for front ends. The core only compares the first number and the second.
const FRONT_END_VERSION: c_int = 0x02_01_05;
const SUCCESS: c_int = 0;
/// Messages up to this level are errors and warnings.
const WARNING: c_int = 2;

/// What the core can be told to do, as `m64p_command` numbers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    OpenGame,
    DescribeGame,
    Execute,
    Stop,
    Pause,
    Resume,
    LoadState,
    SaveState,
    /// Goes on for one picture, then pauses.
    AdvancePicture,
}

impl Command {
    const fn number(self) -> c_int {
        match self {
            Self::OpenGame => 1,
            Self::DescribeGame => 4,
            Self::Execute => 5,
            Self::Stop => 6,
            Self::Pause => 7,
            Self::Resume => 8,
            Self::LoadState => 10,
            Self::SaveState => 11,
            Self::AdvancePicture => 20,
        }
    }
}

/// The parts the core needs, as `m64p_plugin_type` numbers them, in the order it wants them.
pub(super) const VIDEO: c_int = 2;
pub(super) const SOUND: c_int = 3;
pub(super) const INPUT: c_int = 4;
pub(super) const SIGNALS: c_int = 1;

// What the core tells about itself, as `m64p_core_param` numbers it.
const EMULATION: c_int = 1;
const STATE_LOADED: c_int = 10;
const STATE_SAVED: c_int = 11;
/// The game runs, in answer to [`EMULATION`].
const RUNNING: c_int = 2;

// How `m64p_rom_settings` starts: two texts, each with a zero at its end.
const NAME_SIZE: usize = 256;
const SUM_SIZE: usize = 33;

/// What has happened in the core.
#[derive(Debug)]
pub(super) struct Progress {
    /// The game has started.
    pub(super) runs: bool,
    /// The game has ended.
    pub(super) is_over: bool,
    /// Whether the last state was saved.
    pub(super) saved: Option<bool>,
    /// Whether the last state was loaded.
    pub(super) loaded: Option<bool>,
}

static PROGRESS: Mutex<Progress> = Mutex::new(Progress {
    runs: false,
    is_over: false,
    saved: None,
    loaded: None,
});
static PROGRESSED: Condvar = Condvar::new();

pub(super) fn progress() -> MutexGuard<'static, Progress> {
    PROGRESS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Notes that the game has ended.
pub(super) fn end() {
    progress().is_over = true;
    PROGRESSED.notify_all();
}

/// Waits until `look` finds what it looks for. `None` if the game ends or the time runs out before that.
pub(super) fn wait_for<T>(limit: Duration, look: impl Fn(&mut Progress) -> Option<T>) -> Option<T> {
    let mut found = None;
    let _ = PROGRESSED.wait_timeout_while(progress(), limit, |progress| {
        found = look(progress);
        found.is_none() && !progress.is_over
    });
    found
}

/// Waits until the game has ended, but not longer than this. Says whether it has.
pub(super) fn wait_until_over(limit: Duration) -> bool {
    let _ = wait_for(limit, |_| None::<()>);
    progress().is_over
}

extern "C" fn note_change(_: *mut c_void, what: c_int, value: c_int) {
    let mut progress = progress();
    match what {
        EMULATION if value == RUNNING => progress.runs = true,
        STATE_LOADED => progress.loaded = Some(value != 0),
        STATE_SAVED => progress.saved = Some(value != 0),
        _ => return,
    }
    drop(progress);
    PROGRESSED.notify_all();
}

/// Passes on errors and warnings only: the core has a lot to say.
extern "C" fn note_message(_: *mut c_void, level: c_int, text: *const c_char) {
    if level > WARNING || text.is_null() {
        return;
    }
    // SAFETY: not null, and the core gives text that ends in a zero and stays until this returns.
    let text = unsafe { CStr::from_ptr(text) };
    eprintln!("mupen64plus: {}", text.to_string_lossy());
}

type Message = extern "C" fn(*mut c_void, c_int, *const c_char);
type Change = extern "C" fn(*mut c_void, c_int, c_int);
type DoCommand = extern "C" fn(c_int, c_int, *mut c_void) -> c_int;
type StartCore = extern "C" fn(
    c_int,
    *const c_char,
    *const c_char,
    *mut c_void,
    Message,
    *mut c_void,
    Change,
) -> c_int;
type StartPart = extern "C" fn(*mut c_void, *mut c_void, Message) -> c_int;
type SetParameter = extern "C" fn(*mut c_void, *const c_char, c_int, *const c_void) -> c_int;

/// `HoldButtons` of our own `buttons.c`: the number of a player, from 0, and what they hold.
pub(super) type HoldButtons = extern "C" fn(c_int, c_uint);

/// Finds that function in the part for the buttons.
pub(super) fn hold_in(path: &Path) -> Result<HoldButtons, Error> {
    Ok(function(open(path)?, c"HoldButtons")?)
}

/// The core, started.
#[derive(Clone, Debug)]
pub(super) struct Core {
    library: &'static Library,
    do_command: DoCommand,
}

fn check(what: &'static str, answer: c_int) -> Result<(), Error> {
    if answer == SUCCESS {
        Ok(())
    } else {
        Err(Error::PartRefused(what, answer))
    }
}

pub(super) fn c_path(path: &Path) -> Result<CString, Error> {
    CString::new(path.as_os_str().as_bytes()).map_err(|error| Error::GameFile(error.into()))
}

impl Core {
    /// Starts the core in `folder`, and attaches nothing yet. The second value is what other parts know it by.
    pub(super) fn start(folder: &Path, own: &Path) -> Result<(Self, *mut c_void), Error> {
        let (library, handle) = open_with_handle(&folder.join("bin/libmupen64plus.so.2"))?;
        let (config, data) = (c_path(own)?, c_path(&folder.join("data"))?);
        let nothing = std::ptr::null_mut();
        let started = function::<StartCore>(library, c"CoreStartup")?(
            FRONT_END_VERSION,
            config.as_ptr(),
            data.as_ptr(),
            nothing,
            note_message,
            nothing,
            note_change,
        );
        check("start", started)?;
        let core = Self {
            library,
            do_command: function(library, c"CoreDoCommand")?,
        };
        let mut own_video = video::FUNCTIONS;
        let take_video = c"CoreOverrideVidExt";
        let take_video = function::<extern "C" fn(&mut Functions) -> c_int>(library, take_video)?;
        check("use our screen", take_video(&mut own_video))?;
        Ok((core, handle))
    }

    /// Changes a setting until the program ends. The core's own file of settings stays as it is.
    pub(super) fn set(&self, setting: &Setting<'_>) -> Result<(), Error> {
        let open = c"ConfigOpenSection";
        let open = function::<extern "C" fn(*const c_char, &mut *mut c_void) -> c_int>(
            self.library,
            open,
        )?;
        let mut section = std::ptr::null_mut();
        check(
            "find a setting",
            open(setting.section.as_ptr(), &mut section),
        )?;
        let set = function::<SetParameter>(self.library, c"ConfigSetParameter")?;
        let set = |kind, value| set(section, setting.name.as_ptr(), kind, value);
        let answer = match setting.value {
            Value::Number(number) => set(1, (&raw const number).cast()),
            Value::Switch(on) => set(3, (&raw const on).cast()),
            Value::Text(text) => set(4, text.as_ptr().cast()),
        };
        check("change a setting", answer)
    }

    /// Starts one of the parts and attaches it.
    pub(super) fn attach(
        &self,
        handle: *mut c_void,
        (kind, path): (c_int, &Path),
    ) -> Result<(), Error> {
        let (part, part_handle) = open_with_handle(path)?;
        let start = function::<StartPart>(part, c"PluginStartup")?;
        let started = start(handle, std::ptr::null_mut(), note_message);
        check("start a part", started)?;
        let attach = c"CoreAttachPlugin";
        let attach = function::<extern "C" fn(c_int, *mut c_void) -> c_int>(self.library, attach)?;
        check("attach a part", attach(kind, part_handle))
    }

    /// Gives the core the content of a game's file, which it copies.
    pub(super) fn open_game(&self, game: &mut [u8]) -> Result<(), Error> {
        let size = c_int::try_from(game.len()).map_err(|_| Error::GameRefused)?;
        let number = Command::OpenGame.number();
        let answer = (self.do_command)(number, size, game.as_mut_ptr().cast());
        check("open", answer).map_err(|_| Error::GameRefused)
    }

    /// What the core knows the open game by.
    pub(super) fn cartridge(&self) -> Result<Cartridge, Error> {
        let mut about = [0_u8; NAME_SIZE + SUM_SIZE];
        // The core writes no more than it is told there is room for.
        let size = c_int::try_from(about.len()).map_err(|_| Error::GameRefused)?;
        let number = Command::DescribeGame.number();
        let answer = (self.do_command)(number, size, about.as_mut_ptr().cast());
        check("describe the game", answer)?;
        let (name, sum) = about.split_at(NAME_SIZE);
        let text = |bytes| {
            let text = CStr::from_bytes_until_nul(bytes).unwrap_or_default();
            text.to_string_lossy().into_owned()
        };
        Ok(Cartridge {
            name: text(name),
            sum: text(sum),
        })
    }

    /// Tells the core to do something. [`Command::Execute`] only comes back when the game is over.
    pub(super) fn tell(&self, command: Command) -> Result<(), Error> {
        let answer = (self.do_command)(command.number(), 0, std::ptr::null_mut());
        check("do as told", answer)
    }

    /// Tells the core to load a state from a file or save one, soon.
    pub(super) fn tell_with(&self, command: Command, file: &CStr) -> Result<(), Error> {
        /// The core's own form of a state.
        const OWN_FORM: c_int = 1;
        let file = file.as_ptr().cast_mut().cast();
        check(
            "do as told",
            (self.do_command)(command.number(), OWN_FORM, file),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_core_tells_ends_the_wait() {
        let soon = Duration::from_millis(1);
        let saved = |progress: &mut Progress| progress.saved.take();
        assert_eq!(wait_for(soon, saved), None);
        note_change(std::ptr::null_mut(), STATE_SAVED, 1);
        assert_eq!(wait_for(soon, saved), Some(true));
        assert_eq!(wait_for(soon, saved), None);
        note_change(std::ptr::null_mut(), EMULATION, RUNNING);
        assert!(progress().runs);
        assert!(!wait_until_over(soon));
        end();
        // At once, whatever the limit.
        assert_eq!(wait_for(Duration::from_secs(60), saved), None);
        assert!(wait_until_over(soon));
    }
}
