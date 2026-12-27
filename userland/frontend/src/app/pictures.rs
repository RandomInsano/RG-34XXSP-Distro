//! Reads pictures from the drive. On the handheld a thread of its own does that.

use std::path::PathBuf;

use crate::draw::consoles;
use crate::draw::picture::{COVER, Picture};
use crate::draw::screens::saves::PICTURE_SIZE;
use crate::draw::shelf::Art;
use crate::drive::Drive;
use crate::files;

/// Gives the thread's letterbox: what is asked for comes back as a message.
#[cfg(target_os = "linux")]
pub(super) fn start(
    drive: Drive,
    messages: std::sync::mpsc::Sender<super::Message>,
) -> std::sync::mpsc::Sender<Art> {
    let (wanted, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(art) = received.recv() {
            let picture = load(&drive, &art);
            if messages
                .send(super::Message::Picture(art, picture))
                .is_err()
            {
                return;
            }
        }
    });
    wanted
}

/// A picture at the size it is shown, or `None` if there is none that can be read.
pub(super) fn load(drive: &Drive, art: &Art) -> Option<Picture> {
    let path: PathBuf = match art {
        Art::Console(id) => return consoles::picture(id),
        Art::Cover(game) => drive.covers().join(format!("{game}.jpg")),
        Art::Save(path) => path.clone(),
    };
    let picture = Picture::decode(&files::load(&path).ok()??).ok()?;
    let (width, height) = (picture.width(), picture.height());
    Some(match art {
        Art::Cover(_) if (width, height) != (COVER, COVER) => picture.as_cover(),
        Art::Save(_) if width > PICTURE_SIZE.0 || height > PICTURE_SIZE.1 => {
            picture.fitted(PICTURE_SIZE.0, PICTURE_SIZE.1)
        }
        Art::Cover(_) | Art::Save(_) | Art::Console(_) => picture,
    })
}
