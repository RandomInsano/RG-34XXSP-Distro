//! Fetches missing box art over Wi-Fi, on a thread of its own, from github.com/libretro-thumbnails, or from a cache of
//! it (`tools/art-cache.py`). Wi-Fi is only on while there is something to fetch. What is on the screen comes at once, and the rest slowly after that. Nothing is fetched
//! while a game is unpacked. The distribution's
//! `wget` does the talking. It does not check who answers, so pictures are only decoded in another program, without
//! root's rights.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use super::Message;
use super::wifi::{Hold, Network};
use crate::consoles::{CONSOLES, Console};
use crate::covers::names::{CoverNames, escaped, other_name, parse_names};
use crate::covers::tile::TILE_SIZE;
use crate::draw::picture::{COVER, Picture};
use crate::draw::shelf::Art;
use crate::files;
use crate::library::choice::best_version;
use crate::library::{Game, GameId, Library};
use crate::limits::{COVER_FILE_MAX_SIZE, COVER_LIST_MAX_SIZE};
use crate::settings::preferences::Preferences;
use crate::setup::{Fetching, Setup};

/// Between two looks at whether there is a network or a turn, if that is not expected soon.
const LOOK_AGAIN: Duration = Duration::from_secs(20);
/// Between two looks while a network is being joined, and how long to wait for that.
const JOINING: Duration = Duration::from_secs(1);
const JOINS_WITHIN: Duration = Duration::from_secs(45);
/// How long to leave Wi-Fi off when there was no network.
const AWAY: Duration = Duration::from_secs(600);
/// Between two pictures that nobody waits for.
const PAUSE: Duration = Duration::from_secs(1);
/// After there was no answer, or a refusal, before asking for anything again. Twice as long after each time in a row, up to this often.
const REST: Duration = Duration::from_secs(60);
const DOUBLINGS: u32 = 4;
/// Of a picture that is another one's name: how often to follow.
const HOPS: u32 = 2;
/// The user and group without any rights.
#[cfg(target_os = "linux")]
const NOBODY: u32 = 65534;

/// Looking for box art, until this is dropped.
#[derive(Debug)]
pub(super) struct Search {
    /// The thread stops when it is gone.
    news: Sender<News>,
}

/// What a search is told while it goes on.
#[derive(Debug)]
enum News {
    /// These games on the screen lack their box art now.
    OnScreen(Vec<GameId>),
    Turn(Turn),
}

/// Whether the search may use the card, the network and the processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Turn {
    Goes,
    /// Something that the user waits for needs them.
    Waits,
}

impl Search {
    /// Says which games on the screen lack their box art now.
    pub(super) fn show(&self, games: Vec<GameId>) {
        // An error means that everything has been looked for.
        let _ = self.news.send(News::OnScreen(games));
    }

    /// Lets it go on, or makes it wait once the picture it is at has come.
    pub(super) fn take_turns(&self, turn: Turn) {
        let _ = self.news.send(News::Turn(turn));
    }
}

/// Starts to look for the box art of these games, first of those that are `seen`. `ticket` lives as long as that.
pub(super) fn start(
    setup: &Setup,
    (library, preferences): (Arc<Library>, Preferences),
    (messages, network): (Sender<Message>, Network),
    (seen, turn): (Vec<GameId>, Turn),
    ticket: impl Send + 'static,
) -> Search {
    let (sender, news) = channel();
    let mut fetcher = Fetcher {
        setup: setup.clone(),
        library,
        preferences,
        messages,
        network,
        hold: None,
        refusals: 0,
        news,
        on_screen: seen,
        turn,
        tried: HashSet::new(),
        names: HashMap::new(),
    };
    thread::spawn(move || {
        #[cfg(target_os = "linux")]
        crate::sys::background::give_way();
        fetcher.look_for_all();
        drop(ticket);
    });
    Search { news: sender }
}

struct Fetcher {
    setup: Setup,
    library: Arc<Library>,
    preferences: Preferences,
    messages: Sender<Message>,
    network: Network,
    /// Keeps Wi-Fi on.
    hold: Option<Hold>,
    /// In a row.
    refusals: u32,
    news: Receiver<News>,
    /// The games on the screen that lack their box art.
    on_screen: Vec<GameId>,
    turn: Turn,
    /// Looked for already, found or not.
    tried: HashSet<GameId>,
    /// By console.
    names: HashMap<&'static str, CoverNames>,
}

/// What came of looking for a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// Nobody had to be asked.
    NotAsked,
    Answered,
    /// There was no answer, or a refusal.
    Refused,
    /// Nobody wants it any more.
    Stopped,
}

impl Fetcher {
    /// Waits for news, for this long at most. False when the search is stopped.
    fn hear(&mut self, wait: Duration) -> bool {
        let mut news = self.news.recv_timeout(wait);
        loop {
            match news {
                Ok(News::OnScreen(games)) => self.on_screen = games,
                Ok(News::Turn(turn)) => self.turn = turn,
                Err(error) => return error != RecvTimeoutError::Disconnected,
            }
            news = self.news.recv_timeout(Duration::ZERO);
        }
    }

    /// Waits until it is this search's turn. False when it is stopped.
    fn wait_for_turn(&mut self) -> bool {
        let mut goes_on = self.hear(Duration::ZERO);
        while goes_on && self.turn == Turn::Waits {
            self.hold = None;
            goes_on = self.hear(LOOK_AGAIN);
        }
        goes_on
    }

    /// Whether there is a way to the internet. The cable to a computer is none, but a cache may be on that computer.
    fn has_network(&self) -> bool {
        let routes = fs::read_to_string("/proc/net/route").unwrap_or_default();
        let has_cache = self.preferences.cover_cache.is_some();
        self.setup.fetching == Fetching::Always
            || leads_out(&routes)
            || has_cache && routes.lines().nth(1).is_some()
    }

    /// Turns Wi-Fi on, and waits until there is a network and a turn. False if it is stopped before that.
    fn go_online(&mut self) -> bool {
        if self.setup.fetching == Fetching::Always {
            return true;
        }
        let mut since = Instant::now();
        while self.wait_for_turn() {
            if since.elapsed() < JOINS_WITHIN {
                self.hold.get_or_insert_with(|| self.network.hold());
            } else {
                self.hold = None;
            }
            if self.has_network() {
                return true;
            }
            let pause = self.hold.as_ref().map_or(LOOK_AGAIN, |_| JOINING);
            if !self.hear(pause) {
                return false;
            }
            if since.elapsed() > AWAY {
                since = Instant::now();
            }
        }
        false
    }

    /// Everything, with those that are unpacked first, and otherwise by console.
    fn missing<'a>(&self, library: &'a Library) -> impl Iterator<Item = &'a Game> + use<'a> {
        let is_unpacked = |game: &&Game| self.setup.drive.unpacked_game(&game.id).is_dir();
        let games = library.games().iter();
        let (mut games, rest): (Vec<_>, Vec<_>) = games.partition(is_unpacked);
        for console in &CONSOLES {
            let own = rest.iter().filter(|game| game.console == console);
            games.extend(own.copied());
        }
        games.into_iter()
    }

    /// Looks for what is on the screen as fast as possible, and for everything else with a pause after each picture.
    fn look_for_all(&mut self) {
        let library = self.library.clone();
        let mut rest = self.missing(&library);
        let mut wait = Duration::ZERO;
        let mut since = Instant::now();
        let mut is_refused = false;
        while self.wait_for_turn() {
            let left = wait.saturating_sub(since.elapsed());
            let seen = self.on_screen.iter().find(|id| !self.tried.contains(*id));
            let seen = seen.filter(|_| !is_refused || left.is_zero());
            let game = match seen.and_then(|id| library.game(id)) {
                Some(game) => game,
                None if left.is_zero() => match rest.next() {
                    Some(game) => game,
                    None => return,
                },
                None => {
                    if !self.hear(left) {
                        return;
                    }
                    continue;
                }
            };
            let outcome = self.look_for(game);
            if outcome != Outcome::NotAsked {
                (since, is_refused) = (Instant::now(), outcome == Outcome::Refused);
                wait = self.wait_after(outcome);
            }
        }
    }

    /// How long to leave the others alone. A stand-in for the network needs no rest.
    fn wait_after(&mut self, outcome: Outcome) -> Duration {
        let doubled = 1 << self.refusals.min(DOUBLINGS);
        if outcome == Outcome::Refused {
            self.hold = None;
            self.refusals = self.refusals.saturating_add(1);
        } else {
            self.refusals = 0;
        }
        match outcome {
            _ if self.setup.fetching == Fetching::Always => Duration::ZERO,
            // Nothing follows once it is stopped.
            Outcome::NotAsked | Outcome::Stopped => Duration::ZERO,
            Outcome::Answered => PAUSE,
            Outcome::Refused => REST.saturating_mul(doubled),
        }
    }

    fn cover(&self, game: &Game) -> PathBuf {
        self.setup.drive.covers().join(format!("{}.jpg", game.id))
    }

    /// The names of a console's pictures, as kept on the drive. None if they are not.
    fn kept_names(&self, console: &Console) -> io::Result<Option<CoverNames>> {
        let list = self.setup.drive.covers().join(console.id).join(".names");
        let kept = files::load(&list)?.unwrap_or_default();
        let names = parse_names(&String::from_utf8_lossy(&kept));
        Ok((!names.is_empty()).then_some(names))
    }

    /// The same from the network, to keep.
    fn fetch_names(&self, console: &Console) -> io::Result<CoverNames> {
        let folder = self.setup.drive.covers().join(console.id);
        let address = self.address(&format!(
            "api.github.com/repos/libretro-thumbnails/{}/git/trees/master:Named_Boxarts",
            console.covers
        ));
        let answer = self.fetch(&address, COVER_LIST_MAX_SIZE)?;
        let names = parse_names(&String::from_utf8_lossy(&answer));
        if !names.is_empty() {
            let _held = self.setup.drive.hold()?;
            fs::create_dir_all(&folder)?;
            files::write(&folder.join(".names"), &answer)?;
        }
        Ok(names)
    }

    /// False if it is stopped before that.
    fn learn_names(&mut self, console: &'static Console) -> io::Result<bool> {
        if !self.names.contains_key(console.id) {
            let names = match self.kept_names(console)? {
                Some(names) => names,
                None if self.go_online() => self.fetch_names(console)?,
                None => return Ok(false),
            };
            self.names.insert(console.id, names);
        }
        Ok(true)
    }

    fn look_for(&mut self, game: &Game) -> Outcome {
        if !self.tried.insert(game.id.clone()) || self.cover(game).exists() {
            return Outcome::NotAsked;
        }
        match self.learn_names(game.console) {
            Ok(true) => {}
            Ok(false) => return Outcome::Stopped,
            Err(error) => {
                let console = game.console.id;
                eprintln!("rg-front: names of box art for {console}: {error}");
                return Outcome::Refused;
            }
        }
        let version = game.versions.get(best_version(game, &self.preferences));
        let region = version.map_or("", |version| &version.traits.region);
        let names = self.names.get(game.console.id);
        let name = names.and_then(|names| names.best(game, region));
        let Some(name) = name.map(str::to_owned) else {
            return Outcome::NotAsked;
        };
        if !self.go_online() {
            return Outcome::Stopped;
        }
        self.fetch_cover(game, &name)
    }

    fn fetch_cover(&self, game: &Game, name: &str) -> Outcome {
        match self.tile(game.console, name) {
            Ok(tile) => self.deliver(game, tile),
            Err(error) => {
                eprintln!("rg-front: box art for {}: {error}", game.id);
                // What arrived but is no picture says nothing about the next one.
                if error.kind() != io::ErrorKind::InvalidData {
                    return Outcome::Refused;
                }
            }
        }
        Outcome::Answered
    }

    fn deliver(&self, game: &Game, tile: Picture) {
        if let Err(error) = self.keep(game, &tile) {
            eprintln!("rg-front: cannot keep box art: {error}");
        }
        let art = Art::Cover(game.id.clone());
        let _ = self.messages.send(Message::Cover(art, tile));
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
            let address = self.address(&format!(
                "raw.githubusercontent.com/libretro-thumbnails/{}/master/Named_Boxarts/{}",
                console.covers,
                escaped(&name)
            ));
            let file = self.fetch(&address, COVER_FILE_MAX_SIZE)?;
            match other_name(&file) {
                Some(other) => name = other.to_owned(),
                None => return self.fit(&file),
            }
        }
        Err(io::ErrorKind::NotFound.into())
    }

    /// Where to get something: from the cache if there is one, and only from there.
    fn address(&self, place: &str) -> String {
        match &self.preferences.cover_cache {
            Some(cache) => format!("{cache}/{place}"),
            None => format!("https://{place}"),
        }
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
        let pixels = output(&mut child, limit).map_err(|_| io::ErrorKind::InvalidData)?;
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
    use crate::library::build::build;
    use crate::library::index;
    use crate::test_folder::test_folder;
    use std::path::Path;

    /// Notes what it is asked for in a file, and answers with a list of three games.
    fn fetch_tool(folder: &Path, asked: &Path) -> PathBuf {
        let list = r#"{"tree": [{"path": "A (USA).png"}, {"path": "B (USA).png"}, {"path": "C (USA).png"}]}"#;
        let script = format!(
            "#!/bin/sh\nfor a; do :; done\necho \"$a\" >> {}\necho '{list}'\n",
            asked.display()
        );
        let tool = folder.join("wget");
        fs::write(&tool, script).unwrap();
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        fs::set_permissions(&tool, mode).unwrap();
        tool
    }

    /// What it takes to look for the box art of three games with that tool.
    fn three_games(folder: &Path, asked: &Path) -> (Setup, (Arc<Library>, Preferences)) {
        let tool = fetch_tool(folder, asked);
        let game = |name| format!("F\tnes\t1\t1\troms/nes/{name} (USA).nes\n");
        let games = format!("library 1\n{}", ["A", "B", "C"].map(game).concat());
        let preferences = Preferences {
            cover_cache: Some("http://cache".to_owned()),
            ..Preferences::default()
        };
        let mut setup = Setup::from_environment();
        setup.drive = crate::drive::Drive::in_folder(folder.to_owned());
        (setup.fetch_tool, setup.fetching) = (tool, Fetching::Always);
        (setup, (Arc::new(build(index::parse(&games))), preferences))
    }

    #[test]
    fn nothing_is_fetched_while_something_else_has_its_turn() {
        let folder = test_folder("covers-wait");
        let asked = folder.join("asked");
        let (setup, wanted) = three_games(&folder, &asked);
        let (ticket, done) = channel::<()>();
        let seen = (vec![GameId::new("nes/C")], Turn::Waits);
        let search = start(
            &setup,
            wanted,
            (channel().0, Network::pretend().0),
            seen,
            ticket,
        );
        search.show(vec![GameId::new("nes/B")]);
        let waited = done.recv_timeout(Duration::from_millis(300));
        assert_eq!(waited, Err(RecvTimeoutError::Timeout));
        assert!(!asked.exists());
        search.take_turns(Turn::Goes);
        assert!(done.recv().is_err());
        assert_eq!(fs::read_to_string(asked).unwrap().lines().count(), 4);
    }

    #[test]
    fn what_is_on_the_screen_comes_first_and_all_from_the_cache() {
        let folder = test_folder("covers");
        let asked = folder.join("asked");
        let (setup, wanted) = three_games(&folder, &asked);
        let (ticket, done) = channel::<()>();
        let seen = (vec![GameId::new("nes/C")], Turn::Goes);
        let _search = start(
            &setup,
            wanted,
            (channel().0, Network::pretend().0),
            seen,
            ticket,
        );
        assert!(done.recv().is_err());
        let asked = fs::read_to_string(asked).unwrap();
        let mut names = asked.lines().map(|line| {
            assert!(line.starts_with("http://cache/"), "{line}");
            line.rsplit('/').next().unwrap()
        });
        assert_eq!(names.next(), Some("master:Named_Boxarts"));
        let names: Vec<_> = names.map(|name| &name[..1]).collect();
        assert_eq!(names, ["C", "A", "B"]);
    }

    /// Whether a search soon wants Wi-Fi, if it is no stand-in and has the names already.
    fn holds(folder: &Path, covers: &[&str]) -> bool {
        let (mut setup, wanted) = three_games(folder, &folder.join("asked"));
        setup.fetching = Fetching::WithNetwork;
        let kept = setup.drive.covers().join("nes");
        fs::create_dir_all(&kept).unwrap();
        let names = r#"{"tree": [{"path": "A (USA).png"}, {"path": "B (USA).png"}]}"#;
        fs::write(kept.join(".names"), names).unwrap();
        for name in covers {
            fs::write(kept.join(format!("{name}.jpg")), "").unwrap();
        }
        let (network, tasks) = Network::pretend();
        let (ticket, done) = channel::<()>();
        let seen = (Vec::new(), Turn::Goes);
        let _search = start(&setup, wanted, (channel().0, network), seen, ticket);
        let _ = done.recv_timeout(Duration::from_millis(300));
        tasks.try_iter().next().is_some()
    }

    #[test]
    fn wifi_is_only_wanted_for_what_is_missing() {
        // There is no picture of the third game.
        assert!(!holds(&test_folder("covers-all"), &["A", "B"]));
        assert!(holds(&test_folder("covers-some"), &["A"]));
    }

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
