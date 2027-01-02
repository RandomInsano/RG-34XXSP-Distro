//! The film at the start of the handheld. It has the screen while the menus read the games drive, and its last picture
//! stays until they have something to show.

use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

use crate::draw::canvas::Canvas;
use crate::draw::film::Film;
use crate::draw::pixel::Pixel;
use crate::limits::SPLASH_MAX_SIZE;

/// The film has 30 pictures a second and the screen shows 60.
const REFRESHES: usize = 2;
/// How long the last picture stays at least, to be read.
const LAST_PICTURE: Duration = Duration::from_millis(1500);
/// A card that was never looked at can take minutes, and the menus show how far that is.
const LONGEST_WAIT: Duration = Duration::from_secs(5);

/// Is there once the film was shown. The system forgets it when it is switched off.
#[cfg(target_os = "linux")]
pub(crate) const MARK: &str = "/run/rg-splash-shown";

/// What the film has to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cue {
    /// The menus have something to show.
    Ready,
    /// The film is not wanted any more.
    Stop,
}

/// Reads the film, if there is one and `mark` does not say yet that it was shown.
pub(super) fn find(path: &Path, mark: &Path) -> Option<Vec<u8>> {
    let size = fs::metadata(path).ok()?.len();
    if size > SPLASH_MAX_SIZE {
        eprintln!("rg-front: the film at the start is too large");
        return None;
    }
    File::create_new(mark).ok()?;
    fs::read(path).ok()
}

/// Shows the film. A damaged one ends early.
pub(super) fn play(
    file: &[u8],
    cues: &Receiver<Cue>,
    show: &mut dyn FnMut(&[Pixel]) -> io::Result<()>,
) -> io::Result<()> {
    let mut film = match Film::new(file) {
        Ok(film) => film,
        Err(error) => {
            eprintln!("rg-front: {error}");
            return Ok(());
        }
    };
    let mut canvas = Canvas::default();
    let mut heard = None;
    loop {
        match cues.try_recv() {
            Ok(Cue::Ready) => heard = Some(Cue::Ready),
            Ok(Cue::Stop) | Err(TryRecvError::Disconnected) => return Ok(()),
            Err(TryRecvError::Empty) => {}
        }
        match film.draw_next(canvas.pixels_mut()) {
            Ok(true) => {}
            Ok(false) => break,
            Err(error) => {
                eprintln!("rg-front: {error}");
                return Ok(());
            }
        }
        // Each waits until the one before is on the screen, so this keeps the film's pace.
        for _ in 0..REFRESHES {
            show(canvas.pixels())?;
        }
    }
    stay(cues, heard);
    Ok(())
}

/// Waits while the last picture is on the screen. `heard` is what the menus said until then.
fn stay(cues: &Receiver<Cue>, mut heard: Option<Cue>) {
    let start = Instant::now();
    loop {
        let limit = heard.map_or(LONGEST_WAIT, |_| LAST_PICTURE);
        match cues.recv_timeout(limit.saturating_sub(start.elapsed())) {
            Ok(Cue::Ready) => heard = Some(Cue::Ready),
            Ok(Cue::Stop) | Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;
    use crate::test_folder::test_folder;

    /// Three pictures.
    const FILM: &[u8] = include_bytes!("../draw/film/halves.ivf");

    /// How many pictures the screen got, and for how long the film had it.
    fn played(film: &[u8], cues: &[Cue]) -> (usize, Duration) {
        let (sender, heard) = channel();
        for cue in cues {
            sender.send(*cue).unwrap();
        }
        let (mut shown, start) = (0, Instant::now());
        play(film, &heard, &mut |_| {
            shown += 1;
            Ok(())
        })
        .unwrap();
        (shown, start.elapsed())
    }

    #[test]
    fn the_last_picture_stays_to_be_read() {
        let (shown, time) = played(FILM, &[Cue::Ready]);
        assert_eq!(shown, 3 * REFRESHES);
        assert!((LAST_PICTURE..LONGEST_WAIT).contains(&time), "{time:?}");
    }

    #[test]
    fn a_button_ends_the_film_at_once() {
        let (shown, time) = played(FILM, &[Cue::Stop]);
        assert_eq!(shown, 0);
        assert!(time < LAST_PICTURE);
        let (shown, time) = played(FILM, &[Cue::Ready, Cue::Stop]);
        assert_eq!(shown, REFRESHES);
        assert!(time < LAST_PICTURE);
    }

    #[test]
    fn a_damaged_film_does_not_keep_the_menus_away() {
        assert_eq!(played(b"no film", &[]).0, 0);
        let (shown, time) = played(&FILM[..FILM.len() - 1], &[]);
        assert!(shown < 3 * REFRESHES);
        assert!(time < LAST_PICTURE);
    }

    #[test]
    fn the_film_is_found_once() {
        let folder = test_folder("splash");
        let (path, mark) = (folder.join("film"), folder.join("mark"));
        assert_eq!(find(&path, &mark), None);
        assert!(!mark.exists());
        fs::write(&path, FILM).unwrap();
        assert_eq!(find(&path, &mark).as_deref(), Some(FILM));
        assert_eq!(find(&path, &mark), None);
    }
}
