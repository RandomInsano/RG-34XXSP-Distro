//! What an emulator calls: it asks questions, hands over pictures and sound, and looks at the buttons. It does not say
//! which emulator it is, so everything is in one place. That is enough: each game runs in a program of its own.

use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicI16, AtomicU16, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use crate::draw::pixel::{Pixel, PixelFormat};
use crate::key::Key;
use crate::limits::{EMULATOR_PICTURE_MAX_PIXELS, EMULATOR_SOUND_MAX_SAMPLES};
use crate::seats::Player;
use crate::sound::Sample;

// Questions, as libretro.h numbers them.
const GET_CAN_DUPE: c_uint = 3;
const GET_SYSTEM_DIRECTORY: c_uint = 9;
const SET_PIXEL_FORMAT: c_uint = 10;
#[cfg(target_os = "linux")]
const SET_HW_RENDER: c_uint = 14;
const GET_VARIABLE: c_uint = 15;
const SET_VARIABLES: c_uint = 16;
const GET_VARIABLE_UPDATE: c_uint = 17;
const GET_SAVE_DIRECTORY: c_uint = 31;
const SET_SYSTEM_AV_INFO: c_uint = 32;
const SET_GEOMETRY: c_uint = 37;
const GET_INPUT_BITMASKS: c_uint = 51 | EXPERIMENTAL;
const EXPERIMENTAL: c_uint = 0x10000;

// Devices, as libretro.h numbers them.
const JOYPAD: c_uint = super::JOYPAD;
const ANALOG: c_uint = 5;
/// In place of a button's number: all of them.
const JOYPAD_MASK: c_uint = 256;

/// The buttons in the order of libretro's gamepad.
const PAD: [Key; 16] = [
    Key::B,
    Key::Y,
    Key::Select,
    Key::Start,
    Key::Up,
    Key::Down,
    Key::Left,
    Key::Right,
    Key::A,
    Key::X,
    Key::L1,
    Key::R1,
    Key::L2,
    Key::R2,
    Key::L3,
    Key::R3,
];

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct Geometry {
    base_width: c_uint,
    base_height: c_uint,
    max_width: c_uint,
    max_height: c_uint,
    aspect_ratio: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct AvInfo {
    geometry: Geometry,
    pictures_a_second: f64,
    samples_a_second: f64,
}

#[repr(C)]
struct Variable {
    key: *const c_char,
    value: *const c_char,
}

pub(super) type Environment = extern "C" fn(c_uint, *mut c_void) -> bool;
pub(super) type VideoRefresh = extern "C" fn(*const c_void, c_uint, c_uint, usize);
pub(super) type AudioSample = extern "C" fn(i16, i16);
pub(super) type AudioBatch = extern "C" fn(*const Sample, usize) -> usize;
pub(super) type InputPoll = extern "C" fn();
pub(super) type InputState = extern "C" fn(c_uint, c_uint, c_uint, c_uint) -> i16;

/// What an emulator made in its last finished step.
#[derive(Debug)]
pub struct Output {
    format: PixelFormat,
    /// Width of the picture.
    pub width: usize,
    /// The picture, row by row. Stays as it was when the emulator had nothing new.
    pub pixels: Vec<Pixel>,
    /// The last step made a picture.
    pub is_new: bool,
    /// How many times as wide as high the picture is shown. 0 or less if the emulator does not say.
    pub shape: f32,
    /// The sound since the step before. Some emulators make it on a thread of their own, also between two steps.
    pub samples: Vec<Sample>,
    /// How many steps make a second.
    pub pictures_a_second: f64,
    /// How many samples of sound make a second.
    pub samples_a_second: f64,
}

impl Output {
    const fn set(&mut self, info: &AvInfo) {
        self.shape = info.geometry.aspect_ratio;
        self.pictures_a_second = info.pictures_a_second;
        self.samples_a_second = info.samples_a_second;
    }
}

const NOTHING: Output = Output {
    format: PixelFormat::Rgb555,
    width: 0,
    pixels: Vec::new(),
    is_new: false,
    shape: 0.0,
    samples: Vec::new(),
    pictures_a_second: 0.0,
    samples_a_second: 0.0,
};

static OUTPUT: Mutex<Output> = Mutex::new(NOTHING);

/// What the emulator is making in the step it is at, while others still look at [`OUTPUT`].
struct Making {
    output: Output,
    has_picture: bool,
}

static MAKING: Mutex<Making> = Mutex::new(Making {
    output: NOTHING,
    has_picture: false,
});

fn making() -> MutexGuard<'static, Making> {
    MAKING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Comes after a step: from now on, everyone sees what it made. The picture stays as it was if there is no new one.
pub(super) fn publish() {
    let (mut making, mut output) = (making(), output());
    let Making {
        output: made,
        has_picture,
    } = &mut *making;
    output.is_new = std::mem::take(has_picture);
    if output.is_new {
        std::mem::swap(&mut made.pixels, &mut output.pixels);
        output.width = made.width;
    }
    output.samples.clear();
    std::mem::swap(&mut made.samples, &mut output.samples);
    output.shape = made.shape;
    output.pictures_a_second = made.pictures_a_second;
    output.samples_a_second = made.samples_a_second;
}

/// What the emulator says about its pictures and sound.
pub(super) fn set_info(info: &AvInfo) {
    making().output.set(info);
}

/// Where an emulator finds and keeps files of its own.
#[derive(Clone, Debug)]
pub struct Folders {
    system: CString,
    saves: CString,
}

static FOLDERS: OnceLock<Folders> = OnceLock::new();

/// Names of an emulator's settings with their values, in its own words.
pub type Settings = &'static [(&'static CStr, &'static CStr)];

/// Those that we choose, whether the emulator lists them or not.
static CHOSEN: OnceLock<Settings> = OnceLock::new();

/// The emulator's settings, each at the value the emulator prefers. An emulator may keep pointers to them.
static SETTINGS: Mutex<Vec<(&'static CStr, &'static CStr)>> = Mutex::new(Vec::new());

/// Settings where the emulator's own preference is not the best for the handheld, which has four slow processor cores.
const BETTER: [(&CStr, &CStr); 1] = [
    // Draws the picture on a second core, and it comes out the same.
    (c"snes9x_2010_threaded_ppu", c"enabled"),
];

/// What someone who plays holds.
struct Held {
    /// A bit for each button of [`PAD`].
    buttons: AtomicU16,
    /// Left and right stick, across and down.
    sticks: [AtomicI16; 4],
}

static HELD: [Held; Player::ALL.len()] = [const {
    Held {
        buttons: AtomicU16::new(0),
        sticks: [const { AtomicI16::new(0) }; 4],
    }
}; Player::ALL.len()];

impl Folders {
    /// The folder with files from the consoles, and the one for the game's saves.
    #[must_use]
    pub fn new(system: &Path, saves: &Path) -> Self {
        let text = |path: &Path| CString::new(path.as_os_str().as_bytes()).unwrap_or_default();
        Self {
            system: text(system),
            saves: text(saves),
        }
    }
}

pub(super) fn choose(settings: Settings) {
    CHOSEN.get_or_init(|| settings);
}

pub(super) fn set_folders(folders: Folders) {
    FOLDERS.get_or_init(|| folders);
}

pub(super) fn output() -> MutexGuard<'static, Output> {
    OUTPUT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn settings() -> MutexGuard<'static, Vec<(&'static CStr, &'static CStr)>> {
    SETTINGS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Tells the game which buttons someone has down, and where their sticks are: left across and down, then right.
pub fn hold_buttons(player: Player, held: &[Key], sticks: [i16; 4]) {
    let Some(theirs) = HELD.get(player.place()) else {
        return;
    };
    let bits = PAD.iter().zip(0..16_u16);
    let bits = bits.filter(|(key, _)| held.contains(key));
    let mask = bits.fold(0_u16, |mask, (_, bit)| mask | 1 << bit);
    theirs.buttons.store(mask, Ordering::Relaxed);
    for (place, value) in theirs.sticks.iter().zip(sticks) {
        place.store(value, Ordering::Relaxed);
    }
}

/// Answers an emulator's question. "No" is always allowed.
pub(super) extern "C" fn environment(question: c_uint, data: *mut c_void) -> bool {
    if question == GET_INPUT_BITMASKS {
        return true;
    }
    if data.is_null() {
        return false;
    }
    match question {
        // SAFETY: not null, and libretro.h says that this points to a bool.
        GET_CAN_DUPE => unsafe { data.cast::<bool>().write(true) },
        // SAFETY: as above. The settings never change while a game runs.
        GET_VARIABLE_UPDATE => unsafe { data.cast::<bool>().write(false) },
        GET_SYSTEM_DIRECTORY => return give_folder(data, |folders| &folders.system),
        GET_SAVE_DIRECTORY => return give_folder(data, |folders| &folders.saves),
        // SAFETY: not null, and libretro.h says that this points to an enum, which is an int in C.
        SET_PIXEL_FORMAT => return set_format(unsafe { data.cast::<c_int>().read() }),
        // SAFETY: not null, and libretro.h says that this points to a retro_system_av_info.
        SET_SYSTEM_AV_INFO => set_info(&unsafe { data.cast::<AvInfo>().read() }),
        SET_GEOMETRY => {
            // SAFETY: not null, and libretro.h says that this points to a retro_game_geometry.
            let geometry = unsafe { data.cast::<Geometry>().read() };
            making().output.shape = geometry.aspect_ratio;
        }
        SET_VARIABLES => read_settings(data.cast()),
        #[cfg(target_os = "linux")]
        // SAFETY: not null, and libretro.h says that this points to a retro_hw_render_callback to change.
        SET_HW_RENDER => return super::chip::accept(unsafe { &mut *data.cast() }),
        // SAFETY: not null, and libretro.h says that this points to a retro_variable to change.
        GET_VARIABLE => return give_setting(unsafe { &mut *data.cast::<Variable>() }),
        _ => return false,
    }
    true
}

fn set_format(number: c_int) -> bool {
    making().output.format = match number {
        0 => PixelFormat::Rgb555,
        1 => PixelFormat::Xrgb8888,
        2 => PixelFormat::Rgb565,
        _ => return false,
    };
    true
}

fn give_folder(data: *mut c_void, choose: impl Fn(&Folders) -> &CString) -> bool {
    let Some(folders) = FOLDERS.get() else {
        return false;
    };
    // SAFETY: not null, and libretro.h says that this points to a pointer to text. The folders stay for good.
    unsafe { data.cast::<*const c_char>().write(choose(folders).as_ptr()) };
    true
}

/// Remembers the emulator's settings: a list that ends in a null.
fn read_settings(mut list: *const Variable) {
    let mut settings = settings();
    settings.clear();
    loop {
        // SAFETY: libretro.h promises a retro_variable here, as the one before was not the last.
        let variable = unsafe { &*list };
        if variable.key.is_null() || variable.value.is_null() {
            return;
        }
        // SAFETY: not null, and libretro.h promises text that ends in a zero.
        let key = unsafe { CStr::from_ptr(variable.key) };
        // SAFETY: as above.
        let value = unsafe { CStr::from_ptr(variable.value) };
        if let Some(value) = better_value(key, value).or_else(|| first_value(value)) {
            settings.push((Box::leak(key.into()), Box::leak(value.into_boxed_c_str())));
        }
        // SAFETY: this one was not the last, so another follows.
        list = unsafe { list.add(1) };
    }
}

/// The value from [`BETTER`], if the emulator still knows it.
fn better_value(key: &CStr, text: &CStr) -> Option<CString> {
    let (_, better) = BETTER.iter().find(|(name, _)| *name == key)?;
    let (_, values) = text.to_str().ok()?.split_once(';')?;
    let is_known = values
        .trim_ascii()
        .split('|')
        .any(|value| value.as_bytes() == better.to_bytes());
    is_known.then(|| (*better).to_owned())
}

/// The value an emulator prefers: the first in `Description; value|value`.
fn first_value(text: &CStr) -> Option<CString> {
    let text = text.to_bytes();
    let start = text.iter().position(|byte| *byte == b';')?;
    let values = text.get(start..)?.strip_prefix(b";")?.trim_ascii_start();
    CString::new(values.split(|byte| *byte == b'|').next()?).ok()
}

fn give_setting(variable: &mut Variable) -> bool {
    variable.value = ptr::null();
    if variable.key.is_null() {
        return false;
    }
    // SAFETY: not null, and libretro.h promises text that ends in a zero.
    let wanted = unsafe { CStr::from_ptr(variable.key) };
    let settings = settings();
    let chosen = CHOSEN.get().copied().unwrap_or_default();
    let mut all = chosen.iter().chain(settings.iter());
    let Some((_, value)) = all.find(|(key, _)| *key == wanted) else {
        return false;
    };
    variable.value = value.as_ptr();
    true
}

/// In place of a picture: the graphics chip has it. That is `RETRO_HW_FRAME_BUFFER_VALID`.
const ON_CHIP: usize = usize::MAX;

pub(super) extern "C" fn video_refresh(
    data: *const c_void,
    width: c_uint,
    height: c_uint,
    pitch: usize,
) {
    if data.addr() == ON_CHIP {
        #[cfg(target_os = "linux")]
        super::chip::note_picture();
        return;
    }
    let mut making = making();
    let Making {
        output,
        has_picture,
    } = &mut *making;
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
    *has_picture = true;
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

pub(super) extern "C" fn audio_sample(left: i16, right: i16) {
    keep(&[[left, right]]);
}

pub(super) extern "C" fn audio_batch(data: *const Sample, count: usize) -> usize {
    if !data.is_null() && count <= EMULATOR_SOUND_MAX_SAMPLES {
        // SAFETY: not null, and libretro.h promises `count` pairs of left and right.
        keep(unsafe { std::slice::from_raw_parts(data, count) });
    }
    count
}

fn keep(samples: &[Sample]) {
    let output = &mut making().output;
    if output.samples.len() < EMULATOR_SOUND_MAX_SAMPLES {
        output.samples.extend_from_slice(samples);
    }
}

pub(super) extern "C" fn input_poll() {}

/// How a button or a stick is now.
pub(super) extern "C" fn input_state(
    port: c_uint,
    device: c_uint,
    index: c_uint,
    id: c_uint,
) -> i16 {
    let Some(held) = usize::try_from(port).ok().and_then(|port| HELD.get(port)) else {
        return 0;
    };
    let buttons = held.buttons.load(Ordering::Relaxed);
    match device & 0xff {
        JOYPAD if id == JOYPAD_MASK => buttons.cast_signed(),
        JOYPAD => i16::from(buttons.checked_shr(id).unwrap_or_default() & 1 == 1),
        ANALOG => {
            let place = usize::try_from(index.saturating_mul(2).saturating_add(id));
            let stick = place
                .ok()
                .filter(|_| id < 2)
                .and_then(|i| held.sticks.get(i));
            stick.map_or(0, |stick| stick.load(Ordering::Relaxed))
        }
        _ => 0,
    }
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
    fn the_first_value_of_a_setting_counts() {
        let value = |text: &CStr| first_value(text);
        assert_eq!(value(c"Speed; fast|slow"), Some(c"fast".to_owned()));
        assert_eq!(value(c"Speed;only"), Some(c"only".to_owned()));
        assert_eq!(value(c"Speed"), None);
    }

    #[test]
    fn a_picture_on_the_chip_is_not_read() {
        let before = output().pixels.len();
        video_refresh(ptr::without_provenance(ON_CHIP), 720, 480, 2880);
        assert_eq!(output().pixels.len(), before);
    }

    #[test]
    fn a_better_value_counts_only_while_the_emulator_knows_it() {
        let value = |key: &CStr, text: &CStr| better_value(key, text);
        let threaded = c"snes9x_2010_threaded_ppu";
        let enabled = Some(c"enabled".to_owned());
        assert_eq!(value(threaded, c"Threads; disabled|enabled"), enabled);
        assert_eq!(value(threaded, c"Threads; no|yes"), None);
        assert_eq!(value(c"speed", c"Speed; disabled|enabled"), None);
    }

    #[test]
    fn a_question_from_c_gets_an_answer() {
        choose(&[(c"lights", c"on")]);
        let list = [
            Variable {
                key: c"speed".as_ptr(),
                value: c"Speed; fast|slow".as_ptr(),
            },
            Variable {
                key: ptr::null(),
                value: ptr::null(),
            },
        ];
        let data = list.as_ptr().cast_mut().cast();
        assert!(environment(SET_VARIABLES, data));
        let mut asked = Variable {
            key: c"speed".as_ptr(),
            value: ptr::null(),
        };
        let data = ptr::from_mut(&mut asked).cast();
        assert!(environment(GET_VARIABLE, data));
        // SAFETY: the answer is a pointer to text that stays.
        assert_eq!(unsafe { CStr::from_ptr(asked.value) }, c"fast");
        // A setting that we choose, and the emulator does not list.
        asked.key = c"lights".as_ptr();
        assert!(environment(GET_VARIABLE, data));
        // SAFETY: as above.
        assert_eq!(unsafe { CStr::from_ptr(asked.value) }, c"on");
        asked.key = c"other".as_ptr();
        let data = ptr::from_mut(&mut asked).cast();
        assert!(!environment(GET_VARIABLE, data));
        assert!(asked.value.is_null());
        assert!(!environment(GET_VARIABLE, ptr::null_mut()));
        assert!(!environment(9999, data));
    }

    #[test]
    fn the_game_sees_the_buttons_of_everyone() {
        hold_buttons(Player::One, &[Key::B, Key::A, Key::Menu], [1, 2, 3, 4]);
        hold_buttons(Player::Four, &[Key::Y], [0; 4]);
        for (port, device, index, id, expected) in [
            (0, JOYPAD, 0, 0, 1),
            (0, JOYPAD, 0, 1, 0),
            (0, JOYPAD, 0, 8, 1),
            (0, JOYPAD, 0, JOYPAD_MASK, 0x101),
            (1, JOYPAD, 0, 0, 0),
            (3, JOYPAD, 0, JOYPAD_MASK, 2),
            (4, JOYPAD, 0, JOYPAD_MASK, 0),
            (0, JOYPAD, 0, 99, 0),
            (0, ANALOG, 1, 1, 4),
            (0, ANALOG, 2, 0, 0),
            (0, ANALOG, 0, 2, 0),
        ] {
            let seen = input_state(port, device, index, id);
            assert_eq!(seen, expected, "{port} {device} {index} {id}");
        }
    }
}
