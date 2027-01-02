//! `rg-wifi`, the distribution's program for Wi-Fi, on a thread of its own. See its first lines for what it can do.
//! There is no news without asking, so it is asked now and then: only while a network is being joined, or while someone
//! can see the answer. The radio costs battery, so it is off while nobody here or elsewhere needs it.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use super::Message;
use crate::menu::request::Event;
use crate::setup::Setup;
use crate::wifi::{Name, News, Password, Radio, Status, Wish, read_heard, read_status};

/// Between two looks while a network is being joined, and otherwise.
const JOINING: Duration = Duration::from_secs(1);
const WATCHING: Duration = Duration::from_secs(2);
/// The same in a test, whose stand-in answers at once.
const IN_TEST: Duration = Duration::from_millis(2);
/// How often to look before a network counts as not answering.
const LOOKS: u32 = 30;
/// How long to keep the network once nobody needs it. Joining it again takes about seven seconds.
const LINGER: Duration = Duration::from_secs(20);
/// Who needs the network, for `rg-wifi`.
const MENUS: &str = "menus";

/// Held by everything that will still have news. For tests, which wait for that.
type Ticket = Arc<()>;

/// Whether someone can see how things are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Audience {
    There,
    Gone,
}

#[derive(Debug)]
pub(super) enum Task {
    Do(u32, Wish, Ticket),
    Watch(Audience, Ticket),
    /// One more needs the network, or one less.
    Hold,
    LetGo,
}

/// For whoever may need the network.
#[derive(Clone, Debug)]
pub(super) struct Network(Sender<Task>);

impl Network {
    /// One that says nothing to anyone but the receiver.
    #[cfg(test)]
    pub(super) fn pretend() -> (Self, Receiver<Task>) {
        let (tasks, orders) = channel();
        (Self(tasks), orders)
    }

    /// Turns Wi-Fi on, if the user has not turned it off. It may take ten seconds to join a network, or never work.
    pub(super) fn hold(&self) -> Hold {
        // An error means that the thread has died, and then Wi-Fi stays as it is.
        let _ = self.0.send(Task::Hold);
        Hold(self.0.clone())
    }
}

/// Keeps Wi-Fi on until it is dropped.
#[derive(Debug)]
pub(super) struct Hold(Sender<Task>);

impl Drop for Hold {
    fn drop(&mut self) {
        let _ = self.0.send(Task::LetGo);
    }
}

/// The way to the thread.
#[derive(Debug)]
pub(super) struct WifiThread {
    tasks: Sender<Task>,
    ticket: Ticket,
    audience: Audience,
}

impl WifiThread {
    pub(super) fn start(setup: &Setup, messages: Sender<Message>) -> Self {
        let (tasks, orders) = channel();
        let worker = Worker {
            tool: Tool(setup.wifi_tool.clone()),
            messages,
            is_test: setup.shots.is_some(),
            audience: Audience::Gone,
            joining: None,
            number: 0,
            told: None,
            holds: 0,
            claim: Claim::Unknown,
        };
        thread::spawn(move || worker.run(&orders));
        Self {
            tasks,
            ticket: Ticket::default(),
            audience: Audience::Gone,
        }
    }

    pub(super) fn network(&self) -> Network {
        Network(self.tasks.clone())
    }

    pub(super) fn send(&self, number: u32, wish: Wish) {
        // An error means that the thread has died, and then Wi-Fi stays as it is.
        let _ = self.tasks.send(Task::Do(number, wish, self.ticket.clone()));
    }

    pub(super) fn watch(&mut self, audience: Audience) {
        if audience != self.audience {
            self.audience = audience;
            let task = Task::Watch(audience, self.ticket.clone());
            let _ = self.tasks.send(task);
        }
    }

    /// Whether everything asked for was done and told.
    pub(super) fn is_done(&self) -> bool {
        Arc::strong_count(&self.ticket) == 1
    }
}

/// A network that is being joined, and how often to look yet.
struct Joining {
    name: Name,
    looks: u32,
    ticket: Ticket,
}

/// Whether anyone here needs the network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Need {
    Some,
    None,
}

/// Whether `rg-wifi` counts the menus among those who need the network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Claim {
    /// As an earlier run of the menus left it, which may have crashed.
    Unknown,
    Held,
    /// Nobody has needed it since then.
    Lingers(Instant),
    Free,
}

impl Claim {
    /// What becomes of it, and what to tell `rg-wifi`.
    fn next(self, need: Need, linger: Duration) -> (Self, Option<&'static str>) {
        let is_needed = need == Need::Some;
        match self {
            Self::Held | Self::Lingers(_) if is_needed => (Self::Held, None),
            Self::Unknown | Self::Free if is_needed => (Self::Held, Some("need")),
            Self::Held if !linger.is_zero() => (Self::Lingers(Instant::now()), None),
            Self::Lingers(since) if since.elapsed() < linger => (self, None),
            Self::Free => (self, None),
            Self::Unknown | Self::Held | Self::Lingers(_) => (Self::Free, Some("done")),
        }
    }
}

struct Worker {
    tool: Tool,
    messages: Sender<Message>,
    is_test: bool,
    audience: Audience,
    joining: Option<Joining>,
    /// The last wish.
    number: u32,
    told: Option<(u32, Status)>,
    /// How many others need the network.
    holds: u32,
    claim: Claim,
}

impl Worker {
    fn run(mut self, orders: &Receiver<Task>) {
        loop {
            self.claim_or_rest();
            let next = match self.pause() {
                Some(pause) => orders.recv_timeout(pause),
                None => orders.recv().map_err(RecvTimeoutError::from),
            };
            let ticket = match next {
                Ok(task) => self.take(task),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if self.audience == Audience::There || self.joining.is_some() {
                self.look();
            }
            drop(ticket);
        }
    }

    /// Does it. Gives its ticket, for once the outcome was told.
    fn take(&mut self, task: Task) -> Option<Ticket> {
        match task {
            Task::Do(number, wish, ticket) => {
                self.number = number;
                self.fulfil(wish, &ticket);
                return Some(ticket);
            }
            Task::Watch(audience, ticket) => {
                self.audience = audience;
                self.claim_or_rest();
                return Some(ticket);
            }
            Task::Hold => self.holds = self.holds.saturating_add(1),
            Task::LetGo => self.holds = self.holds.saturating_sub(1),
        }
        None
    }

    /// Tells `rg-wifi` when the network is needed, and a while after it no longer is.
    fn claim_or_rest(&mut self) {
        let is_watched = self.audience == Audience::There;
        let is_needed = is_watched || self.joining.is_some() || self.holds > 0;
        let need = if is_needed { Need::Some } else { Need::None };
        let linger = if self.is_test { Duration::ZERO } else { LINGER };
        let (claim, what) = self.claim.next(need, linger);
        if let Some(what) = what {
            self.tool.run(&[what, MENUS]);
        }
        self.claim = claim;
    }

    /// How long until there is something to do again. None: until someone asks for something.
    fn pause(&self) -> Option<Duration> {
        let pause = match (&self.joining, self.audience, self.claim) {
            (Some(_), ..) => JOINING,
            // In a test, nothing changes by itself.
            (None, Audience::There, _) if !self.is_test => WATCHING,
            (None, _, Claim::Lingers(since)) => LINGER.saturating_sub(since.elapsed()),
            (None, ..) => return None,
        };
        Some(if self.is_test { IN_TEST } else { pause })
    }

    fn tell(&self, news: News) {
        // Without the menus, there is no one left to tell.
        let _ = self.messages.send(Message::Event(Event::Wifi(news)));
    }

    fn fulfil(&mut self, wish: Wish, ticket: &Ticket) {
        match wish {
            Wish::TurnOn => self.tool.run(&["on"]),
            Wish::TurnOff => {
                self.joining = None;
                self.tool.run(&["off"]);
            }
            Wish::Look => self.hear(ticket.clone()),
            Wish::Join(name, password) => self.join(name, &password, ticket.clone()),
            Wish::Forget(name) => {
                self.joining.take_if(|joining| joining.name == name);
                self.tool.run(&["lose", &name.to_hex()]);
            }
        }
    }

    /// This takes seconds, so it goes on beside everything else.
    fn hear(&self, ticket: Ticket) {
        let (tool, messages) = (self.tool.clone(), self.messages.clone());
        thread::spawn(move || {
            let heard = read_heard(&tool.answer(&["hear"]));
            let _ = messages.send(Message::Event(Event::Wifi(News::Heard(heard))));
            drop(ticket);
        });
    }

    fn join(&mut self, name: Name, password: &Password, ticket: Ticket) {
        let result = self.tool.try_to_join(&name, password);
        if let Err(error) = result {
            eprintln!("rg-front: {}: {error}", self.tool.0.display());
        }
        self.joining = Some(Joining {
            name,
            looks: LOOKS,
            ticket,
        });
    }

    fn look(&mut self) {
        let mut status = read_status(&self.tool.answer(&["state"]));
        let outcome = self.outcome(&status);
        if outcome.is_some() {
            status = read_status(&self.tool.answer(&["state"]));
        }
        let told = (self.number, status);
        if self.told.as_ref() != Some(&told) {
            self.tell(News::Status(told.0, told.1.clone()));
            self.told = Some(told);
        }
        // Only now, as until then a network that was joined would not look like that.
        if let Some((news, ticket)) = outcome {
            self.tell(news);
            drop(ticket);
        }
    }

    /// Whether joining a network has ended, and how.
    fn outcome(&mut self, status: &Status) -> Option<(News, Ticket)> {
        let joining = self.joining.as_mut()?;
        joining.looks = joining.looks.saturating_sub(1);
        let is_joined = status.now.as_ref() == Some(&joining.name);
        let is_over = joining.looks == 0 || status.radio != Radio::On;
        if !(is_joined || status.is_refused || is_over) {
            return None;
        }
        let Joining { name, ticket, .. } = self.joining.take()?;
        self.tool.run(&[if is_joined { "keep" } else { "drop" }]);
        let news = if is_joined {
            News::Joined(name)
        } else if status.is_refused {
            News::Refused(name)
        } else {
            News::Failed(name)
        };
        Some((news, ticket))
    }
}

#[derive(Clone, Debug)]
struct Tool(PathBuf);

impl Tool {
    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(Path::new(&self.0));
        command.args(arguments).stdin(Stdio::null());
        command
    }

    /// If it does not work, the next look shows how things are.
    fn run(&self, arguments: &[&str]) {
        let mut command = self.command(arguments);
        match command.output() {
            Ok(output) if output.status.success() => {}
            Ok(output) => eprint!("rg-front: {}", String::from_utf8_lossy(&output.stderr)),
            Err(error) => eprintln!("rg-front: {}: {error}", self.0.display()),
        }
    }

    /// What it says. Nothing, if it does not work.
    fn answer(&self, arguments: &[&str]) -> String {
        let output = self.command(arguments).output();
        output.map_or_else(
            |_| String::new(),
            |output| String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    }

    /// The password goes in through a pipe, as everyone can read the arguments of a program.
    fn try_to_join(&self, name: &Name, password: &Password) -> io::Result<()> {
        let mut command = self.command(&["try", &name.to_hex()]);
        let mut child = command.stdin(Stdio::piped()).spawn()?;
        if let Some(mut pipe) = child.stdin.take() {
            writeln!(pipe, "{}", password.0)?;
        }
        let status = child.wait()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(status.to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder::test_folder;
    use std::fs;

    /// `rg-wifi`, which only writes down what it is asked.
    fn tool(folder: &Path) -> PathBuf {
        let tool = folder.join("rg-wifi");
        let asked = folder.join("asked");
        fs::write(
            &tool,
            format!("#!/bin/sh\necho \"$*\" >> {}\n", asked.display()),
        )
        .unwrap();
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        fs::set_permissions(&tool, mode).unwrap();
        tool
    }

    /// What it was asked, once it was asked this often.
    fn asked(folder: &Path, times: usize) -> Vec<String> {
        for _ in 0..500 {
            let asked = fs::read_to_string(folder.join("asked")).unwrap_or_default();
            if asked.lines().count() >= times {
                return asked.lines().map(str::to_owned).collect();
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("it was not asked {times} times");
    }

    #[test]
    fn a_claim_lingers_but_only_one_that_was_made() {
        let linger = Duration::from_mins(1);
        // At the start, and again after it was asked to let go.
        assert_eq!(
            Claim::Unknown.next(Need::None, linger),
            (Claim::Free, Some("done"))
        );
        for claim in [Claim::Unknown, Claim::Free] {
            assert_eq!(claim.next(Need::Some, linger), (Claim::Held, Some("need")));
        }
        let (lingers, what) = Claim::Held.next(Need::None, linger);
        assert!(matches!(lingers, Claim::Lingers(_)) && what.is_none());
        assert_eq!(lingers.next(Need::None, linger), (lingers, None));
        assert_eq!(lingers.next(Need::Some, linger), (Claim::Held, None));
        assert_eq!(
            lingers.next(Need::None, Duration::ZERO),
            (Claim::Free, Some("done"))
        );
    }

    #[test]
    fn the_network_is_there_while_anyone_needs_it() {
        let folder = test_folder("wifi-needs");
        let mut setup = Setup::from_environment();
        (setup.wifi_tool, setup.shots) = (tool(&folder), Some(folder.clone()));
        let wifi = WifiThread::start(&setup, channel().0);
        // What an earlier run left behind
        assert_eq!(asked(&folder, 1), ["done menus"]);
        let network = wifi.network();
        let (first, second) = (network.hold(), network.hold());
        assert_eq!(asked(&folder, 2).last().unwrap(), "need menus");
        drop(first);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(asked(&folder, 2).len(), 2);
        drop(second);
        assert_eq!(asked(&folder, 3).last().unwrap(), "done menus");
    }
}
