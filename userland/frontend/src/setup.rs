//! Where everything is. Variables of the environment change that, for tests.

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::draw::motion::Pace;
use crate::drive::Drive;

/// Where everything is.
#[derive(Clone, Debug)]
pub struct Setup {
    /// The games drive. `RG_GAMES`.
    pub drive: Drive,
    /// The folder of the menus, with the program and the emulators. `RG_ROOT`.
    pub root: PathBuf,
    /// Where emulators look for files of the consoles themselves, and may keep their own. `RG_SYSTEM`, or the drive's
    /// `bios/`.
    pub system: PathBuf,
    /// The program that looks after the games drive. `RG_GAMES_TOOL`.
    pub games_tool: PathBuf,
    /// The program that keeps unpacked games within their limit. `RG_CACHE`.
    pub storage_tool: PathBuf,
    /// The program that fetches a web address, used like `wget`. `RG_WGET`.
    pub fetch_tool: PathBuf,
    /// The program that joins Wi-Fi networks. `RG_WIFI`.
    pub wifi_tool: PathBuf,
    /// The program that knows Bluetooth devices. `RG_BLUETOOTH`.
    pub bluetooth_tool: PathBuf,
    /// How things are with Bluetooth, while it runs. `RG_BLUETOOTH_STATE`.
    pub bluetooth_state: PathBuf,
    /// The program that keeps the clock right. `RG_CLOCK`.
    pub clock_tool: PathBuf,
    /// The program that knows about the handheld. `RG_ABOUT`.
    pub about_tool: PathBuf,
    /// The lists of known copies of games. `RG_LISTS`.
    pub lists: PathBuf,
    /// When box art may be fetched.
    pub fetching: Fetching,
    /// A folder for screenshots. With it, commands on standard input take the place of screen and buttons.
    /// `RG_SHOTS`.
    pub shots: Option<PathBuf>,
    /// The battery's level in percent, in place of the real one. `RG_BATTERY`.
    pub battery: Option<u8>,
    /// How strong the Wi-Fi network in use is, from 1 to 4, for a script. `RG_SIGNAL`.
    pub signal: Option<u8>,
    /// The time in seconds since 1970, in place of the clock's. `RG_NOW`.
    pub fixed_time: Option<u64>,
    /// Whether things on the screen move. Not with a script, whose pictures are compared, unless there is `RG_MOTION`.
    pub pace: Pace,
}

/// When box art may be fetched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fetching {
    /// Never: this is a test without it.
    Never,
    /// When there is a network.
    WithNetwork,
    /// Always: there is a stand-in for the network.
    Always,
}

const MINUTE: Duration = Duration::from_secs(60);

fn number<T: std::str::FromStr>(name: &str) -> Option<T> {
    env::var(name).ok()?.parse().ok()
}

fn path(name: &str, usual: &str) -> PathBuf {
    env::var_os(name).map_or_else(|| usual.into(), PathBuf::from)
}

impl Setup {
    /// The handheld's, apart from what the environment says.
    #[must_use]
    pub fn from_environment() -> Self {
        let games = env::var_os("RG_GAMES").map(OsString::into);
        let fetching = match (env::var_os("RG_WGET"), env::var_os("RG_SHOTS")) {
            (Some(_), _) => Fetching::Always,
            (None, Some(_)) => Fetching::Never,
            (None, None) => Fetching::WithNetwork,
        };
        let drive = games.map_or_else(Drive::on_card, Drive::in_folder);
        let system = env::var_os("RG_SYSTEM").map_or_else(|| drive.bios(), PathBuf::from);
        let is_still = env::var_os("RG_SHOTS").is_some() && env::var_os("RG_MOTION").is_none();
        Self {
            pace: if is_still { Pace::Still } else { Pace::Moving },
            drive,
            system,
            root: path("RG_ROOT", "/opt/frontend"),
            games_tool: path("RG_GAMES_TOOL", "rg-games"),
            storage_tool: path("RG_CACHE", "rg-cache"),
            fetch_tool: path("RG_WGET", "wget"),
            wifi_tool: path("RG_WIFI", "rg-wifi"),
            bluetooth_tool: path("RG_BLUETOOTH", "rg-bluetooth"),
            bluetooth_state: path("RG_BLUETOOTH_STATE", "/run/rg-bluetooth/state"),
            clock_tool: path("RG_CLOCK", "rg-clock"),
            about_tool: path("RG_ABOUT", "rg-about"),
            lists: path("RG_LISTS", "/usr/share/good-games"),
            fetching,
            shots: env::var_os("RG_SHOTS").map(PathBuf::from),
            battery: number("RG_BATTERY"),
            signal: number("RG_SIGNAL"),
            fixed_time: number("RG_NOW"),
        }
    }

    /// Seconds since 1970.
    #[must_use]
    pub fn now(&self) -> u64 {
        self.fixed_time.unwrap_or_else(|| {
            let since = SystemTime::now().duration_since(UNIX_EPOCH);
            since.unwrap_or_default().as_secs()
        })
    }

    /// How long until the clock shows another minute.
    #[must_use]
    pub fn until_minute(&self) -> Duration {
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let since = since.unwrap_or_default();
        let passed = Duration::new(since.as_secs() % 60, since.subsec_nanos());
        MINUTE.saturating_sub(passed)
    }

    /// The folder with the libretro emulators.
    #[must_use]
    pub fn emulators(&self) -> PathBuf {
        self.root.join("cores")
    }

    /// The film for the start. Most handhelds have none.
    #[must_use]
    pub fn splash(&self) -> PathBuf {
        self.root.join("splash.ivf")
    }
}
