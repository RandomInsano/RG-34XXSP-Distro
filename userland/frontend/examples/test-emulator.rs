//! A libretro emulator that `test.py` puts in place of the real ones. It plays any file that starts with `GAME`: a
//! square on a plain background, which the direction pad moves. START writes the square's place into the cartridge's
//! memory, SELECT makes the emulator crash, and L3 makes it freeze.
#![expect(
    unsafe_code,
    reason = "this is the other side of a C interface, for tests"
)]
#![expect(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "small fixed numbers, in a tool for developers"
)]

use std::ffi::{CStr, c_char, c_uint, c_void};
use std::ptr;
use std::sync::{Mutex, MutexGuard, PoisonError};

const WIDTH: usize = 160;
const HEIGHT: usize = 144;
const SIDE: usize = 16;
const STATE_SIZE: usize = 12;
/// Samples for one step at 32,768 a second.
const SAMPLES: usize = 546;

// Buttons, as libretro.h numbers them.
const SELECT: c_uint = 2;
const START: c_uint = 3;
const L3: c_uint = 14;
const DIRECTIONS: c_uint = 4; // up, down, left, right

type Environment = extern "C" fn(c_uint, *mut c_void) -> bool;
type Video = extern "C" fn(*const c_void, c_uint, c_uint, usize);
type Batch = extern "C" fn(*const [i16; 2], usize) -> usize;
type Poll = extern "C" fn();
type Input = extern "C" fn(c_uint, c_uint, c_uint, c_uint) -> i16;

struct Console {
    environment: Option<Environment>,
    video: Option<Video>,
    batch: Option<Batch>,
    poll: Option<Poll>,
    input: Option<Input>,
    /// Steps since the start, then the place of the square.
    steps: u32,
    place: [u32; 2],
    background: u16,
}

static CONSOLE: Mutex<Console> = Mutex::new(Console {
    environment: None,
    video: None,
    batch: None,
    poll: None,
    input: None,
    steps: 0,
    place: [72, 64],
    background: 0,
});
/// The memory of the cartridge. The menus read and write it while nothing here runs.
static mut CARTRIDGE: [u8; 8] = [0; 8];

fn console() -> MutexGuard<'static, Console> {
    CONSOLE.lock().unwrap_or_else(PoisonError::into_inner)
}

#[repr(C)]
struct Variable {
    key: *const c_char,
    value: *const c_char,
}

#[repr(C)]
#[derive(Debug)]
#[expect(missing_docs, reason = "retro_system_info")]
pub struct SystemInfo {
    name: *const c_char,
    version: *const c_char,
    extensions: *const c_char,
    needs_path: bool,
    blocks_extracting: bool,
}

#[repr(C)]
#[derive(Debug)]
#[expect(missing_docs, reason = "retro_system_av_info")]
pub struct AvInfo {
    sizes: [c_uint; 4],
    shape: f32,
    pictures_a_second: f64,
    samples_a_second: f64,
}

#[repr(C)]
#[derive(Debug)]
#[expect(missing_docs, reason = "retro_game_info")]
pub struct GameInfo {
    path: *const c_char,
    data: *const u8,
    size: usize,
    meta: *const c_char,
}

/// Defines the functions of libretro.h.
macro_rules! libretro {
    ($($name:ident($($argument:ident: $kind:ty),*) $(-> $result:ty)? $body:block)*) => {$(
        // SAFETY: nothing else in this library has a name of libretro.h.
        #[unsafe(no_mangle)]
        #[doc = "See libretro.h."]
        pub extern "C" fn $name($($argument: $kind),*) $(-> $result)? $body
    )*};
}

libretro! {
    retro_api_version() -> c_uint { 1 }
    retro_init() {}
    retro_deinit() {}
    retro_unload_game() {}
    retro_set_controller_port_device(_port: c_uint, _device: c_uint) {}
    retro_set_environment(environment: Environment) { console().environment = Some(environment); }
    retro_set_video_refresh(video: Video) { console().video = Some(video); }
    retro_set_audio_sample(_sample: extern "C" fn(i16, i16)) {}
    retro_set_audio_sample_batch(batch: Batch) { console().batch = Some(batch); }
    retro_set_input_poll(poll: Poll) { console().poll = Some(poll); }
    retro_set_input_state(input: Input) { console().input = Some(input); }
    retro_get_system_info(info: &mut SystemInfo) {
        info.name = c"Test emulator".as_ptr();
        info.version = c"1".as_ptr();
        info.extensions = c"gb".as_ptr();
        info.needs_path = false;
        info.blocks_extracting = false;
    }
    retro_get_system_av_info(info: &mut AvInfo) {
        info.sizes = [160, 144, 160, 144];
        info.shape = 0.0;
        info.pictures_a_second = 60.0;
        info.samples_a_second = 32_768.0;
    }
    retro_load_game(game: &GameInfo) -> bool { load(game) }
    retro_run() { run(); }
    retro_serialize_size() -> usize { STATE_SIZE }
    retro_serialize(data: &mut [u8; STATE_SIZE], size: usize) -> bool {
        let console = console();
        let numbers = [console.steps, console.place[0], console.place[1]];
        for (bytes, number) in data.as_chunks_mut().0.iter_mut().zip(numbers) {
            *bytes = number.to_le_bytes();
        }
        size == STATE_SIZE
    }
    retro_unserialize(data: &[u8; STATE_SIZE], size: usize) -> bool {
        let mut console = console();
        // Like some real ones: only once the game has started.
        if size != STATE_SIZE || console.steps == 0 {
            return false;
        }
        let number = |place: usize| data.as_chunks().0.get(place).map_or(0, |four| u32::from_le_bytes(*four));
        console.steps = number(0);
        console.place = [number(1), number(2)];
        true
    }
    retro_get_memory_size(kind: c_uint) -> usize { if kind == 0 { 8 } else { 0 } }
    retro_get_memory_data(kind: c_uint) -> *mut c_void {
        if kind == 0 { (&raw mut CARTRIDGE).cast() } else { ptr::null_mut() }
    }
}

fn load(game: &GameInfo) -> bool {
    let mut console = console();
    let Some(environment) = console.environment else {
        return false;
    };
    if game.data.is_null() || game.size < 4 {
        return false;
    }
    // SAFETY: not null, and at least this long.
    let start = unsafe { game.data.cast::<[u8; 4]>().read() };
    let mut format = 2; // RGB565
    environment(10, (&raw mut format).cast());
    let mut list = [
        Variable {
            key: c"test_colour".as_ptr(),
            value: c"Background; blue|red".as_ptr(),
        },
        Variable {
            key: ptr::null(),
            value: ptr::null(),
        },
    ];
    environment(16, list.as_mut_ptr().cast());
    environment(15, list.as_mut_ptr().cast());
    if list[0].value.is_null() {
        return false;
    }
    // SAFETY: not null, and libretro.h promises text.
    let colour = unsafe { CStr::from_ptr(list[0].value) };
    console.background = if colour == c"blue" { 0x0013 } else { 0x9800 };
    start == *b"GAME"
}

fn run() {
    let mut console = console();
    let (Some(video), Some(batch)) = (console.video, console.batch) else {
        return;
    };
    let (Some(poll), Some(input)) = (console.poll, console.input) else {
        return;
    };
    poll();
    let is_down = |button: c_uint| input(0, 1, 0, button) != 0;
    if is_down(SELECT) {
        std::process::abort();
    }
    if is_down(L3) {
        freeze();
    }
    let directions = [0, 1, 2, 3].map(|i| u32::from(is_down(DIRECTIONS + i)));
    console.place = moved(console.place, directions);
    console.steps += 1;
    if is_down(START) {
        let bytes = console.place.map(u32::to_le_bytes);
        // SAFETY: only the menus use it otherwise, and they wait for this function.
        unsafe {
            CARTRIDGE = [bytes[0], bytes[1]]
                .as_flattened()
                .try_into()
                .unwrap_or_default()
        };
    }
    let picture = picture(&console);
    video(picture.as_ptr().cast(), 160, 144, WIDTH * 2);
    batch([[0; 2]; SAMPLES].as_ptr(), SAMPLES);
}

fn freeze() -> ! {
    loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

fn moved([x, y]: [u32; 2], [up, down, left, right]: [u32; 4]) -> [u32; 2] {
    let x = (x + right).saturating_sub(left).min(144);
    let y = (y + down).saturating_sub(up).min(128);
    [x, y]
}

fn picture(console: &Console) -> Vec<u16> {
    let [x, y] = console
        .place
        .map(|place| usize::try_from(place).unwrap_or_default());
    let mut picture = vec![console.background; WIDTH * HEIGHT];
    for row in picture.chunks_mut(WIDTH).skip(y).take(SIDE) {
        row[x..x + SIDE].fill(0xffff);
    }
    // One light more in the top row with every step, to see that time passes.
    let steps = usize::try_from(console.steps).unwrap_or_default();
    picture[..=steps % WIDTH].fill(0x07e0);
    picture
}
