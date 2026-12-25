//! Removing an unpacked game, or some of its discs.

use super::make_room::Purpose;
use super::page::{Cursor, Page, Pressed, Step, ask, plain};
use super::storage::Goal;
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
    /// What the room is for, if that is why.
    goal: Option<Goal>,
    cursor: Cursor,
}

/// Something that can go: one disc or all, and the bytes that frees.
struct Part {
    disc: Option<u8>,
    size: u64,
    label: String,
}

impl RemovePage {
    pub(crate) fn new(game: &GameId, disc: Option<u8>, goal: Option<Goal>) -> Self {
        Self {
            game: game.clone(),
            disc,
            goal,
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

    /// How much more has to go for what the room is for.
    fn needed(&self, world: &World) -> u64 {
        let goal = self.goal.as_ref();
        goal.map_or(0, |goal| goal.purpose.plan(world).over)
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
        match self.goal.take() {
            Some(goal) if goal.purpose.plan(world).over == 0 => goal.purpose.fulfil(world),
            Some(_) | None => Step::Back,
        }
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
            text: self.text(world, &parts, focus),
            rows: self.rows(world, &parts),
            focus,
        };
        let game = world.game(&self.game);
        ask(game.map_or("", |game| &game.title), question)
    }

    fn rows(&self, world: &World, parts: &[Part]) -> Vec<Row> {
        if let [part] = parts {
            let goal = self.goal.as_ref();
            let goal = goal.filter(|_| part.size >= self.needed(world));
            let label = match goal.map(|goal| &goal.purpose) {
                None => part.label.clone(),
                Some(Purpose::Unpack(_)) => "Remove it and unpack".to_owned(),
                Some(purpose @ Purpose::Shrink(_)) => {
                    format!("Remove it and change to {}", purpose.what(world))
                }
            };
            return vec![plain("Keep it"), plain(label)];
        }
        let rows = parts
            .iter()
            .map(|part| Row::new(part.label.clone(), text::size(part.size)));
        std::iter::once(plain("Keep them")).chain(rows).collect()
    }

    fn text(&self, world: &World, parts: &[Part], focus: usize) -> String {
        let needed = self.needed(world);
        let part = match parts {
            [part] => Some(part),
            parts => focus.checked_sub(1).and_then(|place| parts.get(place)),
        };
        let Some(part) = part else {
            let needed = match needed {
                0 => String::new(),
                needed => format!("{} to clear. ", text::size(needed)),
            };
            return format!("{needed}You can unpack them again, and your saves are kept.");
        };
        let effect = match &self.goal {
            None => String::new(),
            Some(goal) if part.size >= needed => match goal.purpose {
                Purpose::Unpack(_) => format!(", enough for {}", goal.purpose.what(world)),
                Purpose::Shrink(_) => ", enough to fit".to_owned(),
            },
            Some(_) => {
                let more = text::size(needed.saturating_sub(part.size));
                format!(". After that, {more} more is needed")
            }
        };
        let it = if parts.len() > 1 && part.disc.is_none() {
            "them"
        } else {
            "it"
        };
        let size = text::size(part.size);
        format!("This frees {size}{effect}. You can unpack {it} again, and your saves are kept.")
    }
}
