//! `rg-wifi`, the distribution's program for Wi-Fi, on a thread of its own. See its first lines for what it can do.
//! There is no news without asking, so it is asked now and then: only while a network is being joined, or while someone
//! can see the answer.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;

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

/// Held by everything that will still have news. For tests, which wait for that.
type Ticket = Arc<()>;

/// Whether someone can see how things are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Audience {
    There,
    Gone,
}

enum Task {
    Do(u32, Wish, Ticket),
    Watch(Audience, Ticket),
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
        };
        thread::spawn(move || worker.run(&orders));
        Self {
            tasks,
            ticket: Ticket::default(),
            audience: Audience::Gone,
        }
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

struct Worker {
    tool: Tool,
    messages: Sender<Message>,
    is_test: bool,
    audience: Audience,
    joining: Option<Joining>,
    /// The last wish.
    number: u32,
    told: Option<(u32, Status)>,
}

impl Worker {
    fn run(mut self, orders: &Receiver<Task>) {
        loop {
            let next = match self.pause() {
                Some(pause) => orders.recv_timeout(pause),
                None => orders.recv().map_err(RecvTimeoutError::from),
            };
            let ticket = match next {
                Ok(Task::Do(number, wish, ticket)) => {
                    self.number = number;
                    self.fulfil(wish, &ticket);
                    Some(ticket)
                }
                Ok(Task::Watch(audience, ticket)) => {
                    self.audience = audience;
                    if audience == Audience::Gone {
                        self.tool.run(&["leave"]);
                    }
                    Some(ticket)
                }
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if self.audience == Audience::There || self.joining.is_some() {
                self.look();
            }
            drop(ticket);
        }
    }

    /// How long until the next look. None: there is nothing to see.
    fn pause(&self) -> Option<Duration> {
        let pause = match (&self.joining, self.audience) {
            (Some(_), _) => JOINING,
            // In a test, nothing changes by itself.
            (None, Audience::There) if !self.is_test => WATCHING,
            (None, _) => return None,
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
