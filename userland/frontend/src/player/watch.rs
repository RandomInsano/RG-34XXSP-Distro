//! A speedrun that is shown in place of playing: which buttons are down in the next step.

use std::fs;

use flate2::Crc;

use super::Error;
use super::machine::Held;
use super::session::{Failure, Session};
use crate::limits::COPY_MAX_SIZE;
use crate::movie::{self, Movie};

/// Some copies of a cartridge begin with this many bytes that were never on it.
const HEADER: usize = 512;

pub(super) struct Watch {
    movie: Movie,
    /// How many steps there were.
    steps: usize,
    held: Held,
}

/// Whether a file is the game with this checksum.
fn is_game(file: &[u8], checksum: u32) -> bool {
    let has_header = file.len() % 1024 == HEADER;
    let game = file.get(if has_header { HEADER } else { 0 }..);
    let mut sum = Crc::new();
    sum.update(game.unwrap_or_default());
    sum.sum() == checksum
}

impl Watch {
    /// The speedrun of a session, if it has one. The game has to be the one it was recorded with: in any other, it soon
    /// goes wrong.
    pub(super) fn of(session: &Session) -> Result<Option<Self>, Error> {
        let Some(path) = &session.movie else {
            return Ok(None);
        };
        let movie = movie::load(path).inspect_err(|error| {
            eprintln!("rg-front: the speedrun: {error}");
        });
        let movie = movie.ok().flatten().ok_or(Failure::MovieRefused)?;
        if let Some(checksum) = movie.game {
            let is_small = fs::metadata(&session.file)?.len() <= COPY_MAX_SIZE;
            if !is_small || !is_game(&fs::read(&session.file)?, checksum) {
                return Err(Failure::MovieForOther.into());
            }
        }
        Ok(Some(Self {
            movie,
            steps: 0,
            held: Held::default(),
        }))
    }

    /// What is held in the step that comes now.
    pub(super) fn next(&mut self) -> &Held {
        self.movie.hold(self.steps, &mut self.held.keys);
        self.steps = self.steps.saturating_add(1);
        &self.held
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_with_a_header_is_the_same_game() {
        let game = vec![7; 2048];
        let mut sum = Crc::new();
        sum.update(&game);
        let with_header = [vec![0; HEADER], game.clone()].concat();
        assert!(is_game(&game, sum.sum()) && is_game(&with_header, sum.sum()));
        assert!(!is_game(&game[..1024], sum.sum()));
    }
}
