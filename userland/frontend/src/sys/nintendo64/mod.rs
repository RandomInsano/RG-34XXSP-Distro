//! Nintendo 64 games: our own build of Mupen64Plus, loaded into this program. Unlike a libretro emulator it goes on by
//! itself, on threads of its own, and plays its own sound and reads the buttons too. So it is not told to make each
//! picture, but to pause and to go on.

mod graphics;
mod mupen;
mod settings;
mod video;

use std::ffi::{c_int, c_void};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::emulator::{Error, set_picture};
use crate::limits::{EMULATOR_STATE_MAX_SIZE, NINTENDO_64_GAME_MAX_SIZE};
use crate::seats::Player;
use crate::shared_saves;
use mupen::{
    Command, Core, HoldButtons, INPUT, SIGNALS, SOUND, VIDEO, c_path, hold_in, progress, wait_for,
    wait_until_over,
};
use settings::{ALWAYS, saves_in};
pub use video::{SharedScreen, lock, show_on};

/// Where our build of Mupen64Plus is.
const FOLDER: &str = "/opt/n64";
/// What it keeps for itself, such as which shaders each game needs. The program `n64` uses it too.
const OWN_FOLDER: &str = "/root/.n64";
/// Compiling a game's shaders the first time takes seconds.
const START_LIMIT: Duration = Duration::from_secs(60);
const STATE_LIMIT: Duration = Duration::from_secs(10);
const STOP_AGAIN: Duration = Duration::from_millis(200);
const STOP_TRIES: u32 = 20;

/// A game in Mupen64Plus. Its pictures only show after [`Self::resume`].
#[derive(Debug)]
pub struct Nintendo64 {
    core: Core,
    hold: HoldButtons,
    game: JoinHandle<()>,
    /// Save states go through here, in memory.
    state: PathBuf,
}

fn set_up(core: &Core, saves: &Path) -> Result<(), Error> {
    let saves = c_path(saves)?;
    let folders = saves_in(&saves);
    let mut all = ALWAYS.iter().chain(&folders);
    all.try_for_each(|setting| core.set(setting))
}

fn load_game(path: &Path) -> Result<Vec<u8>, Error> {
    let mut game = Vec::new();
    let file = File::open(path).map_err(Error::GameFile)?;
    let limit = NINTENDO_64_GAME_MAX_SIZE.saturating_add(1);
    file.take(limit)
        .read_to_end(&mut game)
        .map_err(Error::GameFile)?;
    let size = u64::try_from(game.len()).unwrap_or(u64::MAX);
    if size > NINTENDO_64_GAME_MAX_SIZE {
        return Err(Error::GameRefused);
    }
    Ok(game)
}

fn part(name: &str) -> PathBuf {
    Path::new(FOLDER).join(format!("bin/mupen64plus-{name}.so"))
}

/// Starts the core with a game, and sees to it that the game's own folder has all its saves.
fn open_game(game: &Path, saves: &Path) -> Result<(Core, *mut c_void), Error> {
    fs::create_dir_all(OWN_FOLDER).map_err(Error::GameFile)?;
    let (core, handle) = Core::start(Path::new(FOLDER), Path::new(OWN_FOLDER))?;
    core.open_game(&mut load_game(game)?)?;
    if let Some(shared) = saves.parent() {
        let brought = shared_saves::bring(shared, saves, &core.cartridge()?);
        brought.map_err(Error::SaveFolder)?;
    }
    Ok((core, handle))
}

/// Gets a game's folder for saves ready for the program `n64`, which plays without the menus.
///
/// # Errors
///
/// When Mupen64Plus is not there or does not take the game, or a save cannot be copied.
pub fn prepare_saves(game: &Path, saves: &Path) -> Result<(), Error> {
    open_game(game, saves).map(drop)
}

fn start_core(game: &Path, saves: &Path) -> Result<Core, Error> {
    let (core, handle) = open_game(game, saves)?;
    let parts = [
        (VIDEO, "video-GLideN64"),
        (SOUND, "audio-sdl"),
        (INPUT, "input-rg"),
        (SIGNALS, "rsp-hle"),
    ];
    // Before the parts, which look at some settings as they start, and after, as they put in those they miss.
    set_up(&core, saves)?;
    for (kind, name) in parts {
        core.attach(handle, (kind, &part(name)))?;
    }
    set_up(&core, saves)?;
    Ok(core)
}

impl Nintendo64 {
    /// Starts a game. `saves` is its own folder for what cartridges and memory cards keep.
    ///
    /// # Errors
    ///
    /// When Mupen64Plus is not there or does not take the game.
    pub fn start(game: &Path, saves: &Path) -> Result<Self, Error> {
        let core = start_core(game, saves)?;
        let runner = core.clone();
        let game = thread::spawn(move || {
            if let Err(error) = runner.tell(Command::Execute) {
                eprintln!("rg-front: {error}");
            }
            mupen::end();
        });
        let runs = wait_for(START_LIMIT, |progress| progress.runs.then_some(()));
        runs.ok_or(Error::GameRefused)?;
        let state = std::env::temp_dir().join(format!("rg-front-{}.state", std::process::id()));
        let hold = hold_in(&part("input-rg"))?;
        Ok(Self {
            core,
            hold,
            game,
            state,
        })
    }

    /// What a player holds from now on, in the numbers of Mupen64Plus. The first time puts their controller in.
    pub fn hold(&self, player: Player, buttons: u32) {
        (self.hold)(c_int::try_from(player.place()).unwrap_or_default(), buttons);
    }

    /// Lets the game stand still. What it showed last is the picture of [`super::emulator::Output`].
    pub fn pause(&mut self) {
        self.command(Command::Pause);
        if let Some(pixels) = video::hide() {
            set_picture(pixels);
        }
    }

    /// Lets the game go on, and shows it.
    pub fn resume(&mut self) {
        video::reveal();
        self.command(Command::Resume);
    }

    fn command(&self, command: Command) {
        if let Err(error) = self.core.tell(command) {
            eprintln!("rg-front: {error}");
        }
    }

    /// Everything about where the paused game is now. `None` if that did not work.
    pub fn state(&mut self) -> Option<Vec<u8>> {
        progress().saved = None;
        let state = self.save_to_file();
        if let Err(error) = &state {
            eprintln!("rg-front: the game's state: {error}");
        }
        let _ = fs::remove_file(&self.state);
        state.ok()
    }

    fn save_to_file(&self) -> io::Result<Vec<u8>> {
        self.move_a_little(Command::SaveState)?;
        let saved = wait_for(STATE_LIMIT, |progress| progress.saved.take());
        self.command(Command::Pause);
        if saved != Some(true) {
            return Err(io::Error::other("not saved"));
        }
        let state = fs::read(&self.state)?;
        if state.len() > EMULATOR_STATE_MAX_SIZE {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        Ok(state)
    }

    /// The core only looks at states while the game moves. It pauses again by itself after one picture.
    fn move_a_little(&self, command: Command) -> io::Result<()> {
        let path = c_path(&self.state).map_err(io::Error::other)?;
        self.core
            .tell_with(command, &path)
            .map_err(io::Error::other)?;
        self.core
            .tell(Command::AdvancePicture)
            .map_err(io::Error::other)
    }

    /// Goes to where the game was when [`Self::state`] was asked, and stays paused there.
    ///
    /// # Errors
    ///
    /// When Mupen64Plus does not take the state.
    pub fn restore(&mut self, state: &[u8]) -> Result<(), Error> {
        progress().loaded = None;
        fs::write(&self.state, state).map_err(Error::GameFile)?;
        let told = self.move_a_little(Command::LoadState);
        let loaded = wait_for(STATE_LIMIT, |progress| progress.loaded.take());
        self.command(Command::Pause);
        let _ = fs::remove_file(&self.state);
        if told.is_ok() && loaded == Some(true) {
            Ok(())
        } else {
            Err(Error::StateRefused)
        }
    }

    /// Ends the game.
    pub fn stop(self) {
        // While a game is still starting, the core forgets that it was told to stop.
        for _ in 0..STOP_TRIES {
            // It refuses once the game is over, which is what we want.
            let _ = self.core.tell(Command::Stop);
            if wait_until_over(STOP_AGAIN) {
                // It only panics if we did, and then there is nothing left to do.
                let _ = self.game.join();
                return;
            }
        }
        eprintln!("rg-front: the game does not stop");
    }
}
