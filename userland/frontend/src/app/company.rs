//! Keeps a game company while it runs: passes the buttons on to it, and closes it when it has frozen.

use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, ExitStatus};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use super::Ending;
use super::watch::{Step, Watch};
use crate::key::{Action, Key};
use crate::player::link::{Answer, Signal};

/// Sending takes no time unless all of the game stands still.
const SEND_LIMIT: Duration = Duration::from_millis(100);
/// A game that has let go of its link has nothing left to do.
const END_LIMIT: Duration = Duration::from_secs(5);
const GLANCE: Duration = Duration::from_millis(5);

/// What happens while a game runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum News {
    /// The buttons or sticks have something to say to the game.
    Pass(Signal),
    Answer(Answer),
    /// The game has let go of its link.
    Gone,
}

/// Runs a game until it ends or has to be closed. The buttons come through the channel too.
pub(super) fn keep(
    mut command: Command,
    (sender, news): (Sender<News>, &Receiver<News>),
) -> io::Result<Ending> {
    let (link, theirs) = UnixStream::pair()?;
    link.set_write_timeout(Some(SEND_LIMIT))?;
    let mut child = command.stdin(OwnedFd::from(theirs)).spawn()?;
    // It has our copy of the game's end, and with that the link would never close.
    drop(command);
    let answers = link.try_clone()?;
    thread::spawn(move || {
        while let Ok(answer) = Answer::receive(&answers) {
            if sender.send(News::Answer(answer)).is_err() {
                return;
            }
        }
        let _ = sender.send(News::Gone);
    });
    if watch(&link, news) {
        return end(&mut child).map(Ending::ByItself);
    }
    eprintln!("rg-front: the game does not answer");
    child.kill()?;
    child.wait()?;
    Ok(Ending::Closed)
}

/// Comes back when the game has let go of its link (true) or has to be closed (false).
fn watch(link: &UnixStream, news: &Receiver<News>) -> bool {
    let start = Instant::now();
    let mut watch = Watch::default();
    // After an error the game may have half a signal, and would misunderstand the next. It is closed soon anyway.
    let mut link = Some(link);
    let mut send = |signal: Signal| link = link.filter(|link| signal.send(link).is_ok());
    loop {
        let wait = match watch.next(start.elapsed()) {
            Step::Close => return false,
            Step::Ask => {
                send(Signal::AreYouThere);
                continue;
            }
            Step::Wait(wait) => wait,
        };
        match news.recv_timeout(wait) {
            Ok(News::Pass(signal)) => {
                note(signal, &mut watch, start.elapsed());
                send(signal);
            }
            Ok(News::Answer(answer)) => watch.hear(answer, start.elapsed()),
            Ok(News::Gone) => return true,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return true,
        }
    }
}

/// Menu and Power are meant to be answered, whatever goes on.
fn note(signal: Signal, watch: &mut Watch, now: Duration) {
    match signal {
        Signal::Button(_, Key::Menu, action) => watch.note_menu(action, now),
        Signal::Button(_, Key::Power, Action::Pressed) => watch.note_power(now),
        Signal::Button(..)
        | Signal::Sticks(..)
        | Signal::Level(_)
        | Signal::Unplugged
        | Signal::AreYouThere => {}
    }
}

fn end(child: &mut Child) -> io::Result<ExitStatus> {
    let start = Instant::now();
    while start.elapsed() < END_LIMIT {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        thread::sleep(GLANCE);
    }
    child.kill()?;
    child.wait()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seats::Player;
    use std::sync::mpsc::channel;

    #[test]
    fn a_game_that_ends_says_how() {
        let mut command = Command::new("sh");
        command.args(["-c", "exit 4"]);
        let (sender, news) = channel();
        let ending = keep(command, (sender, &news)).unwrap();
        assert!(matches!(ending, Ending::ByItself(status) if status.code() == Some(4)));
    }

    #[test]
    fn holding_menu_closes_a_program_that_never_answers() {
        let mut command = Command::new("sleep");
        command.arg("60");
        let (sender, news) = channel();
        let menu = Signal::Button(Player::One, Key::Menu, Action::Pressed);
        sender.send(News::Pass(menu)).unwrap();
        let start = Instant::now();
        let ending = keep(command, (sender, &news)).unwrap();
        assert!(matches!(ending, Ending::Closed));
        assert!(start.elapsed() < Duration::from_secs(10));
    }
}
