//! How Mupen64Plus is set up. `userland/mupen64plus/n64` starts it without the menus and has the same settings: that is
//! where the reasons and the measurements are.

use std::ffi::{CStr, c_int};

/// What a setting is set to.
#[derive(Clone, Copy, Debug)]
pub(super) enum Value<'a> {
    Number(c_int),
    /// 1 is on, 0 is off.
    Switch(c_int),
    Text(&'a CStr),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Setting<'a> {
    pub(super) section: &'a CStr,
    pub(super) name: &'a CStr,
    pub(super) value: Value<'a>,
}

const fn setting<'a>(section: &'a CStr, name: &'a CStr, value: Value<'a>) -> Setting<'a> {
    Setting {
        section,
        name,
        value,
    }
}

const ON: Value<'static> = Value::Switch(1);
const OFF: Value<'static> = Value::Switch(0);
const GENERAL: &CStr = c"Video-General";
const GLIDEN64: &CStr = c"Video-GLideN64";

/// For every way of drawing. The Menu button is ours: the core must not stop the game when it sees it.
pub(super) const ALWAYS: [Setting<'static>; 8] = [
    setting(c"CoreEvents", c"Joy Mapping Stop", Value::Text(c"")),
    setting(c"Audio-SDL", c"PRIMARY_BUFFER_TARGET", Value::Number(4096)),
    setting(c"Core", c"OnScreenDisplay", OFF),
    setting(GENERAL, c"Fullscreen", ON),
    setting(GENERAL, c"ScreenWidth", Value::Number(720)),
    setting(GENERAL, c"ScreenHeight", Value::Number(480)),
    setting(GENERAL, c"VerticalSync", OFF),
    // Making smaller copies of textures stalls the graphics chip.
    setting(c"Video-Rice", c"Mipmapping", Value::Number(0)),
];

/// For GLideN64, which draws on threads of its own.
pub(super) const FOR_GLIDEN64: [Setting<'static>; 13] = [
    setting(c"Core", c"GraphicsThread", Value::Number(8500)),
    setting(GLIDEN64, c"ThreadedVideo", ON),
    setting(GLIDEN64, c"AsyncShaderCompilation", ON),
    setting(GLIDEN64, c"EnableFragmentDepthWrite", OFF),
    setting(GLIDEN64, c"EnableLegacyBlending", ON),
    setting(GLIDEN64, c"EnableInaccurateTextureCoordinates", ON),
    setting(GLIDEN64, c"EnableHybridFilter", OFF),
    setting(GLIDEN64, c"EnableCopyColorToRDRAM", Value::Number(0)),
    setting(GLIDEN64, c"EnableCopyDepthToRDRAM", Value::Number(0)),
    setting(GLIDEN64, c"EnableN64DepthCompare", Value::Number(0)),
    setting(GLIDEN64, c"UseNativeResolutionFactor", Value::Number(1)),
    setting(GLIDEN64, c"MultiSampling", Value::Number(0)),
    setting(GLIDEN64, c"BufferSwapMode", Value::Number(1)),
];

/// For Rice.
pub(super) const FOR_RICE: [Setting<'static>; 1] =
    [setting(c"Core", c"GraphicsThread", Value::Number(0))];

/// Where the games' own saves go.
pub(super) const fn saves_in(folder: &CStr) -> [Setting<'_>; 2] {
    [
        setting(c"Core", c"SaveSRAMPath", Value::Text(folder)),
        setting(c"Core", c"SaveStatePath", Value::Text(folder)),
    ]
}
