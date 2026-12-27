//! Removing an unpacked game, or some of its discs.

use super::page::{Cursor, Page, Pressed, Step, ask, plain};
use super::view::{AskView, Row};
use super::world::World;
use crate::key::Key;
use crate::library::GameId;
use crate::text;

#[derive(Clone, Debug)]
pub(crate) struct RemovePage {
    game: GameId,
    /// The disc, if it was picked before.
    disc: Option<u8>,
    cursor: Cursor,
}

/// Something that can go: one disc or all, and the bytes that frees.
struct Part {
    disc: Option<u8>,
    size: u64,
    label: String,
}

impl RemovePage {
    pub(crate) fn new(game: &GameId, disc: Option<u8>) -> Self {
        Self {
            game: game.clone(),
            disc,
            cursor: Cursor::default(),
        }
    }

    fn parts(&self, world: &World) -> Vec<Part> {
        let Some(unpacked) = world.storage.unpacked.get(&self.game) else {
            return Vec::new();
        };
        let part = |disc, size, label: String| Part { disc, size, label };
        if let Some(disc) = self.disc {
            let size = unpacked.discs.get(&disc).copied().unwrap_or_default();
            return vec![part(Some(disc), size, "Remove it".to_owned())];
        }
        let all = |label: String| part(None, unpacked.size(), label);
        let count = unpacked.discs.len();
        if count < 2 {
            return vec![all("Remove it".to_owned())];
        }
        let discs = unpacked.discs.iter();
        let discs =
            discs.map(|(disc, size)| part(Some(*disc), *size, format!("Remove disc {disc}")));
        let last = if count == 2 {
            "Remove both discs".to_owned()
        } else {
            format!("Remove all {count} discs")
        };
        discs.chain([all(last)]).collect()
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        let parts = self.parts(world);
        let place = match self.cursor.press(key, parts.len().saturating_add(1)) {
            Pressed::Back | Pressed::Chosen(0) => return Step::Back,
            Pressed::Moved | Pressed::Other(_) => return Step::Stay,
            Pressed::Chosen(place) => place.saturating_sub(1),
        };
        if let Some(part) = parts.get(place) {
            world.remove(&self.game, part.disc);
        }
        Step::Back
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let parts = self.parts(world);
        let focus = self.cursor.within(parts.len().saturating_add(1));
        let title = match (self.disc, parts.len()) {
            (Some(disc), _) => format!("Remove disc {disc} from storage?"),
            (None, 0 | 1) => "Remove this game from storage?".to_owned(),
            (None, _) => "Remove which discs from storage?".to_owned(),
        };
        let question = AskView {
            title,
            text: text(&parts, focus),
            rows: rows(&parts),
            focus,
        };
        let game = world.game(&self.game);
        ask(game.map_or("", |game| &game.title), question)
    }
}

fn rows(parts: &[Part]) -> Vec<Row> {
    if let [part] = parts {
        return vec![plain("Keep it"), plain(part.label.clone())];
    }
    let rows = parts
        .iter()
        .map(|part| Row::new(part.label.clone(), text::size(part.size)));
    std::iter::once(plain("Keep them")).chain(rows).collect()
}

fn text(parts: &[Part], focus: usize) -> String {
    let part = match parts {
        [part] => Some(part),
        parts => focus.checked_sub(1).and_then(|place| parts.get(place)),
    };
    let Some(part) = part else {
        return "You can unpack them again, and your saves are kept.".to_owned();
    };
    let it = if parts.len() > 1 && part.disc.is_none() {
        "them"
    } else {
        "it"
    };
    let size = text::size(part.size);
    format!("This frees {size}. You can unpack {it} again, and your saves are kept.")
}
