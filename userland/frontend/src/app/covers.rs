//! Fetches missing box art over Wi-Fi, on a thread of its own, from github.com/libretro-thumbnails. The distribution's
//! `wget` does the talking. It does not check who answers, so pictures are only decoded in another program, without
//! root's rights.

use std::fs;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::thread;
use std::time::Duration;

use super::Message;
use crate::consoles::{CONSOLES, Console};
use crate::covers::names::{CoverNames, escaped, other_name, parse_names};
use crate::covers::tile::TILE_SIZE;
use crate::draw::picture::{COVER, Picture};
use crate::draw::shelf::Art;
use crate::files;
use crate::library::choice::best_version;
use crate::library::{Game, Library};
use crate::limits::{COVER_FILE_MAX_SIZE, COVER_LIST_MAX_SIZE};
use crate::settings::preferences::Preferences;
use crate::setup::{Fetching, Setup};

/// Between two looks at whether there is a network.
const LOOK_AGAIN: Duration = Duration::from_secs(20);
/// Of a picture that is another one's name: how often to follow.
const HOPS: u32 = 2;
/// The user and group without any rights.
#[cfg(target_os = "linux")]
const NOBODY: u32 = 65534;

/// Looking for box art, until this is dropped.
#[derive(Debug)]
pub(super) struct Search {
    /// Never used. The thread stops when it is gone.
    _until: Sender<()>,
}

/// Starts to look for the box art of these games. `ticket` lives as long as that.
pub(super) fn start(
    setup: &Setup,
    (library, preferences): (Arc<Library>, Preferences),
    messages: Sender<Message>,
    ticket: impl Send + 'static,
) -> Search {
    let (until, stopped) = channel();
    let fetcher = Fetcher {
        setup: setup.clone(),
        library,
        preferences,
        messages,
        stopped,
    };
    thread::spawn(move || {
        #[cfg(target_os = "linux")]
        crate::sys::background::give_way();
        if fetcher.wait_for_network() {
            fetcher.look_for_all();
        }
        drop(ticket);
    });
    Search { _until: until }
}

struct Fetcher {
    setup: Setup,
    library: Arc<Library>,
    preferences: Preferences,
    messages: Sender<Message>,
    stopped: Receiver<()>,
}

impl Fetcher {
    fn is_stopped(&self) -> bool {
        self.stopped.try_recv() == Err(TryRecvError::Disconnected)
    }

    /// False if it is stopped before there is one.
    fn wait_for_network(&self) -> bool {
        while !has_network(self.setup.fetching) {
            if self.stopped.recv_timeout(LOOK_AGAIN) == Err(RecvTimeoutError::Disconnected) {
                return false;
            }
        }
        true
    }

    /// Games that are unpacked come first.
    fn look_for_all(&self) {
        let is_unpacked = |game: &Game| self.setup.drive.unpacked_game(&game.id).is_dir();
        let games = self.library.games().iter();
        let missing = games.filter(|game| !self.cover(game).exists());
        let (first, rest): (Vec<_>, Vec<_>) = missing.partition(|game| is_unpacked(game));
        for games in [first, rest] {
            for console in &CONSOLES {
                let mut games = games
                    .iter()
                    .filter(|game| game.console == console)
                    .peekable();
                if games.peek().is_none() {
                    continue;
                }
                let names = self.names(console).unwrap_or_default();
                for game in games {
                    if self.is_stopped() {
                        return;
                    }
                    self.look_for(game, &names);
                }
            }
        }
    }

    fn cover(&self, game: &Game) -> PathBuf {
        self.setup.drive.covers().join(format!("{}.jpg", game.id))
    }

    /// The names of a console's pictures, which are kept on the drive.
    fn names(&self, console: &Console) -> io::Result<CoverNames> {
        let folder = self.setup.drive.covers().join(console.id);
        let list = folder.join(".names");
        if let Some(kept) = files::load(&list)? {
            let names = parse_names(&String::from_utf8_lossy(&kept));
            if !names.is_empty() {
                return Ok(names);
            }
        }
        let address = format!(
            "https://api.github.com/repos/libretro-thumbnails/{}/git/trees/master:Named_Boxarts",
            console.covers
        );
        let answer = self.fetch(&address, COVER_LIST_MAX_SIZE)?;
        let names = parse_names(&String::from_utf8_lossy(&answer));
        if !names.is_empty() {
            let _held = self.setup.drive.hold()?;
            fs::create_dir_all(&folder)?;
            files::write(&list, &answer)?;
        }
        Ok(names)
    }

    fn look_for(&self, game: &Game, names: &CoverNames) {
        let version = game.versions.get(best_version(game, &self.preferences));
        let region = version.map_or("", |version| &version.traits.region);
        let Some(name) = names.best(game, region) else {
            return;
        };
        match self.tile(game.console, name) {
            Ok(tile) => {
                if let Err(error) = self.keep(game, &tile) {
                    eprintln!("rg-front: cannot keep box art: {error}");
                }
                let art = Art::Cover(game.id.clone());
                let _ = self.messages.send(Message::Cover(art, tile));
            }
            Err(error) => eprintln!("rg-front: box art for {}: {error}", game.id),
        }
    }

    fn keep(&self, game: &Game, tile: &Picture) -> io::Result<()> {
        // A computer may take the drive between two pictures, but not during one.
        let _held = self.setup.drive.hold()?;
        let path = self.cover(game);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        files::replace(&path, |file| tile.write_jpeg(file))
    }

    fn tile(&self, console: &Console, name: &str) -> io::Result<Picture> {
        let mut name = name.to_owned();
        for _ in 0..HOPS {
            let address = format!(
                "https://raw.githubusercontent.com/libretro-thumbnails/{}/master/Named_Boxarts/{}",
                console.covers,
                escaped(&name)
            );
            let file = self.fetch(&address, COVER_FILE_MAX_SIZE)?;
            match other_name(&file) {
                Some(other) => name = other.to_owned(),
                None => return self.fit(&file),
            }
        }
        Err(io::ErrorKind::NotFound.into())
    }

    fn fetch(&self, address: &str, limit: u64) -> io::Result<Vec<u8>> {
        let mut command = Command::new(&self.setup.fetch_tool);
        command.args(["-q", "-T", "15", "-O", "-", address]);
        command.stdin(Stdio::null()).stderr(Stdio::null());
        let mut child = command.stdout(Stdio::piped()).spawn()?;
        output(&mut child, limit)
    }

    /// Has another program decode the picture.
    fn fit(&self, file: &[u8]) -> io::Result<Picture> {
        let mut command = Command::new(self.setup.root.join("frontend"));
        command.arg("fit-cover").stdin(Stdio::piped());
        command.stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(target_os = "linux")]
        if rustix::process::geteuid().is_root() {
            use std::os::unix::process::CommandExt;
            command.uid(NOBODY).gid(NOBODY);
        }
        let mut child = command.spawn()?;
        // It reads everything before it writes anything. If it gives up early, its result says so.
        if let Some(mut input) = child.stdin.take() {
            let _ = input.write_all(file);
        }
        let limit = u64::try_from(TILE_SIZE).map_err(io::Error::other)?;
        let pixels = output(&mut child, limit)?;
        let tile = Picture::new(COVER, pixels.as_chunks().0.to_vec());
        tile.filter(|_| pixels.len() == TILE_SIZE)
            .ok_or_else(|| io::ErrorKind::InvalidData.into())
    }
}

/// What a program writes, if it ends well and writes no more than `limit` bytes.
fn output(child: &mut Child, limit: u64) -> io::Result<Vec<u8>> {
    let mut output = Vec::new();
    let result = match child.stdout.take() {
        Some(pipe) => pipe.take(limit.saturating_add(1)).read_to_end(&mut output),
        None => Err(io::ErrorKind::BrokenPipe.into()),
    };
    let is_too_long = u64::try_from(output.len()).is_ok_and(|length| length > limit);
    if is_too_long || result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    result?;
    if is_too_long {
        Err(io::ErrorKind::FileTooLarge.into())
    } else if status.success() {
        Ok(output)
    } else {
        Err(io::Error::other(format!("the program ended with {status}")))
    }
}

/// Whether there is a way to the internet. The cable to a computer is none.
fn has_network(fetching: Fetching) -> bool {
    let routes = fs::read_to_string("/proc/net/route").unwrap_or_default();
    fetching == Fetching::Always || leads_out(&routes)
}

/// Reads the kernel's table: a line for each way, with the device and where it leads. All zeros is everywhere.
fn leads_out(routes: &str) -> bool {
    routes.lines().any(|line| {
        let mut words = line.split_whitespace();
        let device = words.next().unwrap_or_default();
        words.next() == Some("00000000") && !device.starts_with("usb")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cable_to_a_computer_is_no_network() {
        let first = "Iface\tDestination\tGateway\n";
        assert!(!leads_out(first));
        assert!(!leads_out(&format!("{first}usb0\t00000000\t0122220A\n")));
        assert!(!leads_out(&format!("{first}wlan0\t0022220A\t00000000\n")));
        assert!(leads_out(&format!("{first}wlan0\t00000000\t0100A8C0\n")));
    }

    #[test]
    fn a_program_that_writes_too_much_or_fails_is_refused() {
        let run = |script: &str| {
            let mut command = Command::new("sh");
            command.args(["-c", script]).stdout(Stdio::piped());
            output(&mut command.spawn().unwrap(), 5)
        };
        assert_eq!(run("printf 12345").unwrap(), b"12345");
        assert!(run("printf 123456").is_err());
        assert!(run("yes").is_err());
        assert!(run("printf 1; exit 1").is_err());
    }
}
