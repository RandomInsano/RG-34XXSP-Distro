//! `rg-bluetooth`, the distribution's program for Bluetooth, on a thread of its own. See its first lines for what it can
//! do. Whatever takes long goes on beside that thread, so that news about other devices still come through.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use super::Message;
use crate::bluetooth::{News, Outcome, Status, Wish, read_status};
use crate::menu::request::Event;
use crate::setup::Setup;

/// Held by everything that will still have news. For tests, which wait for that.
type Ticket = Arc<()>;

enum Task {
    Do(Wish, Ticket),
    Ended(Wish, Outcome, Ticket),
    /// Something may have changed.
    Look(Ticket),
}

/// The way to the thread.
#[derive(Debug)]
pub(super) struct BluetoothThread {
    tasks: Sender<Task>,
    ticket: Ticket,
}

/// Tells the thread to look again.
#[cfg(target_os = "linux")]
#[derive(Debug)]
pub(super) struct Nudge(Sender<Task>);

#[cfg(target_os = "linux")]
impl Nudge {
    /// False when the thread has died, and there are no more news.
    pub(super) fn send(&self) -> bool {
        self.0.send(Task::Look(Ticket::default())).is_ok()
    }
}

impl BluetoothThread {
    pub(super) fn start(setup: &Setup, messages: Sender<Message>) -> Self {
        let (tasks, orders) = channel();
        let worker = Worker {
            tool: setup.bluetooth_tool.clone(),
            state: setup.bluetooth_state.clone(),
            messages,
            tasks: tasks.clone(),
            told: None,
        };
        thread::spawn(move || worker.run(&orders));
        Self {
            tasks,
            ticket: Ticket::default(),
        }
    }

    pub(super) fn send(&self, wish: Wish) {
        // An error means that the thread has died, and then Bluetooth stays as it is.
        let _ = self.tasks.send(Task::Do(wish, self.ticket.clone()));
    }

    /// Someone can see now how things are.
    pub(super) fn look(&self) {
        let _ = self.tasks.send(Task::Look(self.ticket.clone()));
    }

    #[cfg(target_os = "linux")]
    pub(super) fn nudge(&self) -> Nudge {
        Nudge(self.tasks.clone())
    }

    /// Whether everything asked for was done and told.
    pub(super) fn is_done(&self) -> bool {
        Arc::strong_count(&self.ticket) == 1
    }
}

struct Worker {
    tool: PathBuf,
    /// What the tool would say, for as long as Bluetooth runs.
    state: PathBuf,
    messages: Sender<Message>,
    tasks: Sender<Task>,
    told: Option<Status>,
}

/// What to tell the tool.
fn words(wish: Wish) -> Vec<String> {
    let (what, address) = match wish {
        Wish::TurnOn => ("on", None),
        Wish::TurnOff => ("off", None),
        Wish::Prepare => ("start", None),
        Wish::Look => ("look", None),
        Wish::Rest => ("still", None),
        Wish::Leave => ("leave", None),
        Wish::Pair(address) => ("pair", Some(address)),
        Wish::Connect(address) => ("connect", Some(address)),
        Wish::Disconnect(address) => ("disconnect", Some(address)),
        Wish::Forget(address) => ("forget", Some(address)),
    };
    let address = address.map(|address| address.to_string());
    std::iter::once(what.to_owned()).chain(address).collect()
}

impl Worker {
    fn run(mut self, orders: &Receiver<Task>) {
        while let Ok(task) = orders.recv() {
            match task {
                Task::Do(wish, ticket) => self.fulfil(wish, ticket),
                Task::Ended(wish, outcome, ticket) => {
                    let status = self.status();
                    self.told = Some(status.clone());
                    self.tell(News::Ended(wish, outcome, status));
                    drop(ticket);
                }
                Task::Look(ticket) => {
                    let status = self.status();
                    if self.told.as_ref() != Some(&status) {
                        self.told = Some(status.clone());
                        self.tell(News::Status(status));
                    }
                    drop(ticket);
                }
            }
        }
    }

    fn tell(&self, news: News) {
        // Without the menus, there is no one left to tell.
        let _ = self.messages.send(Message::Event(Event::Bluetooth(news)));
    }

    /// A device that is off is only given up on after half a minute.
    fn fulfil(&self, wish: Wish, ticket: Ticket) {
        let (tool, tasks) = (self.tool.clone(), self.tasks.clone());
        thread::spawn(move || {
            let mut command = Command::new(&tool);
            command.args(words(wish)).stdin(Stdio::null());
            let outcome = match command.output() {
                Ok(output) if output.status.success() => Outcome::Done,
                Ok(output) => {
                    eprint!("rg-front: {}", String::from_utf8_lossy(&output.stderr));
                    Outcome::Failed
                }
                Err(error) => {
                    eprintln!("rg-front: {}: {error}", tool.display());
                    Outcome::Failed
                }
            };
            let _ = tasks.send(Task::Ended(wish, outcome, ticket));
        });
    }

    fn status(&self) -> Status {
        if let Ok(text) = fs::read(&self.state) {
            return read_status(&String::from_utf8_lossy(&text));
        }
        let mut command = Command::new(&self.tool);
        let output = command.arg("state").stdin(Stdio::null()).output();
        let text = output.map(|output| output.stdout).unwrap_or_default();
        read_status(&String::from_utf8_lossy(&text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bluetooth::Address;

    #[test]
    fn the_tool_hears_the_address_as_it_is_written() {
        let address = Address::parse("00:aa:01:01:00:43").unwrap();
        assert_eq!(words(Wish::Pair(address)), ["pair", "00:AA:01:01:00:43"]);
        assert_eq!(words(Wish::Look), ["look"]);
    }
}
