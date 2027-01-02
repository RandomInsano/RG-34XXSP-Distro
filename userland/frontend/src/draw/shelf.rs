//! The pictures that screens show, once they have been read from the card.

use std::collections::HashMap;
use std::path::PathBuf;

use super::picture::Picture;
use crate::library::GameId;
use crate::menu::view::{Body, Tile, View};

/// The most pictures to keep. Each takes 64 KB.
const PICTURES_MAX: usize = 300;

/// Something with a picture.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Art {
    /// The box art of a game.
    Cover(GameId),
    /// What a save state looked like: the picture's file.
    Save(PathBuf),
    /// The console with this id.
    Console(&'static str),
}

/// The pictures read so far.
#[derive(Debug, Default)]
pub struct Shelf {
    /// None if there is no picture. What is not here has not been looked for.
    pictures: HashMap<Art, Option<Picture>>,
}

impl Shelf {
    /// The picture, if it was read.
    #[must_use]
    pub fn get(&self, art: &Art) -> Option<&Picture> {
        self.pictures.get(art)?.as_ref()
    }

    /// Whether it was looked for.
    #[must_use]
    pub fn knows(&self, art: &Art) -> bool {
        self.pictures.contains_key(art)
    }

    /// Whether it was looked for, and there is none.
    #[must_use]
    pub fn is_without(&self, art: &Art) -> bool {
        matches!(self.pictures.get(art), Some(None))
    }

    /// Keeps a picture, or that there is none. One that came by itself in the meantime stays.
    pub fn put(&mut self, art: Art, picture: Option<Picture>) {
        let place = self.pictures.entry(art).or_default();
        *place = picture.or(place.take());
    }

    /// Takes a picture that came by itself, if a screen has looked for it. Otherwise it is on the drive when needed.
    pub fn deliver(&mut self, art: &Art, picture: Picture) {
        if let Some(place) = self.pictures.get_mut(art) {
            *place = Some(picture);
        }
    }

    /// Forgets everything, as other pictures may be there now.
    pub fn clear(&mut self) {
        self.pictures.clear();
    }

    /// What a screen needs and has not been looked for. Makes room for it.
    pub fn missing(&mut self, view: &View) -> Vec<Art> {
        let mut wanted = wanted(view);
        if self.pictures.len() + wanted.len() > PICTURES_MAX {
            self.pictures.retain(|art, _| wanted.contains(art));
        }
        wanted.retain(|art| !self.pictures.contains_key(art));
        wanted
    }
}

fn wanted(view: &View) -> Vec<Art> {
    let covers = |tiles: &[Tile]| {
        let tiles = tiles.iter();
        tiles.map(|tile| Art::Cover(tile.game.clone())).collect()
    };
    match &view.body {
        Body::Home(view) => {
            let mut wanted: Vec<_> = covers(&view.recent);
            wanted.extend(view.consoles.iter().map(|card| Art::Console(card.id)));
            wanted
        }
        Body::Console(view) => {
            let mut wanted: Vec<_> = covers(view.recent.as_deref().unwrap_or_default());
            wanted.extend(covers(&view.games));
            wanted
        }
        Body::Game(view) => covers(std::slice::from_ref(&view.tile)),
        Body::Saves(view) => view.picture.iter().cloned().map(Art::Save).collect(),
        Body::Versions(_)
        | Body::Ask(_)
        | Body::Rows(_)
        | Body::Search(_)
        | Body::Networks(_)
        | Body::Typing(_)
        | Body::Facts(_)
        | Body::Text(_)
        | Body::Ways(_)
        | Body::Cards(_)
        | Body::Waiting(_) => Vec::new(),
    }
}
