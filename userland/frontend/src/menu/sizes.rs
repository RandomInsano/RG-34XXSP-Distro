//! How much space unpacked games may take. Each size says what it would clear before it is chosen.

use super::make_room::{Purpose, SHARES, limit_for, space_text};
use super::page::{Cursor, Page, Pressed, Step, bytes_used, hints};
use super::view::{Body, ListRow, Look, Row, RowsView};
use super::world::World;
use crate::key::Key;
use crate::text;

#[derive(Clone, Debug)]
pub(crate) struct SizesPage {
    cursor: Cursor,
}

impl SizesPage {
    pub(crate) fn new(world: &World) -> Self {
        let now = world.storage.space.share;
        let place = SHARES.iter().position(|share| *share == now);
        Self {
            cursor: Cursor(place.unwrap_or_default()),
        }
    }

    pub(crate) fn press(&mut self, key: Key, world: &mut World) -> Step {
        match self.cursor.press(key, SHARES.len()) {
            Pressed::Back => Step::Back,
            Pressed::Chosen(place) => match SHARES.get(place) {
                Some(share) if *share != world.storage.space.share => {
                    Purpose::Share(*share).go_on(world)
                }
                Some(_) | None => Step::Back,
            },
            Pressed::Moved | Pressed::Other(_) => Step::Stay,
        }
    }

    pub(crate) fn page(&self, world: &World) -> Page {
        let now = world.storage.space.share;
        let row = |share: &u64| ListRow {
            row: Row::new(space_text(world, *share), format!("1/{share} of the card")),
            look: if *share == now {
                Look::On
            } else {
                Look::Instead
            },
            ..ListRow::default()
        };
        let focus = self.cursor.within(SHARES.len());
        let note = SHARES.get(focus).map(|share| note(world, *share));
        Page {
            title: "Space for unpacked games".to_owned(),
            aside: Some(format!("{} used", text::size(bytes_used(world)))),
            body: Body::Rows(RowsView {
                rows: SHARES.iter().map(row).collect(),
                focus,
                note: note.unwrap_or_default(),
                ..RowsView::default()
            }),
            hints: hints("Select"),
        }
    }
}

/// What choosing this size would do.
fn note(world: &World, share: u64) -> String {
    if share == world.storage.space.share {
        return "This is the size now.".to_owned();
    }
    let plan = world.plan_to_shrink(limit_for(world, share));
    if plan.is_free() {
        return "Nothing needs to be cleared.".to_owned();
    }
    let over = text::size(plan.over);
    format!("{over} needs to be cleared. You choose which games go.")
}
