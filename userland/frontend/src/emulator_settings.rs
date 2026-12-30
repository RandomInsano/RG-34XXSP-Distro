//! How emulators are set up. Each one has settings of its own, and a value it prefers for each. Here is where another
//! one is better on this handheld.

use crate::consoles::NINTENDO_64;
use crate::sys::emulator::Settings;

/// How Mupen64Plus-Next is set up, where that is not what it prefers. `userland/mupen64plus/n64` has the same for the
/// program without libretro, with the measurements.
const FOR_NINTENDO_64: Settings = &[
    (c"mupen64plus-rdp-plugin", c"gliden64"),
    (c"mupen64plus-rsp-plugin", c"hle"),
    (c"mupen64plus-cpucore", c"dynamic_recompiler"),
    // Drawing has a thread of its own, and so has preparing it, for games whose pictures take this long in microseconds.
    (c"mupen64plus-ThreadedRenderer", c"True"),
    (c"mupen64plus-GraphicsThread", c"8500"),
    // The picture is as large as the screen, with room beside it. So nothing has to enlarge or copy it.
    (c"mupen64plus-aspect", c"4:3"),
    (c"mupen64plus-43screensize", c"720x480"),
    (c"mupen64plus-EnableNativeResFactor", c"1"),
    (c"mupen64plus-MultiSampling", c"0"),
    (c"mupen64plus-FrameDuping", c"True"),
    (c"mupen64plus-EnableFragmentDepthWrite", c"False"),
    (c"mupen64plus-EnableLegacyBlending", c"True"),
    (c"mupen64plus-EnableInaccurateTextureCoordinates", c"True"),
    (c"mupen64plus-HybridFilter", c"False"),
    (c"mupen64plus-EnableCopyColorToRDRAM", c"Off"),
    (c"mupen64plus-EnableCopyDepthToRDRAM", c"Off"),
    (c"mupen64plus-EnableN64DepthCompare", c"False"),
    (c"mupen64plus-EnableShadersStorage", c"True"),
    // Buttons do what is printed on them. Two of the four small yellow ones are on the right stick only.
    (c"mupen64plus-alt-map", c"Letters"),
    (c"mupen64plus-astick-deadzone", c"6"),
];

/// Our choices for the emulator with this id. It decides about the rest.
#[must_use]
pub fn of(emulator: &str) -> Settings {
    if emulator == NINTENDO_64 {
        FOR_NINTENDO_64
    } else {
        &[]
    }
}
