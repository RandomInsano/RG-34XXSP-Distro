//! A game's box art, or its name if there is none.

use super::super::area::Area;
use super::super::colour::{BACKGROUND, CARD, LIT, SOLID, WHITE};
use super::super::shelf::Art;
use super::super::text::{Block, Style};
use super::super::widgets::{Focus, Follow, MARGIN, RADIUS};
use super::{MAIN, Tools};
use crate::menu::view::Tile;

/// The width and height of a tile.
pub(super) const SIDE: i32 = 128;
/// Between two tiles.
pub(super) const GAP: i32 = 10;
/// The frame around the tile with the focus.
const RING: i32 = 4;
const BAR: i32 = 8;

impl Tools<'_> {
    pub(super) fn tile(&mut self, tile: &Tile, (x, y): (i32, i32), focus: Focus) {
        let area = Area::new(x, y, SIDE, SIDE);
        if let Some(cover) = self.shelf.get(&Art::Cover(tile.game.clone())) {
            self.canvas.picture(cover, (x, y), RADIUS, 0);
        } else {
            self.canvas.rounded(area, RADIUS, CARD);
            let block = Block {
                width: SIDE - 20,
                line_height: 20,
                max_lines: 5,
            };
            let style = Style::bold(18, WHITE);
            self.canvas
                .paragraph((x + 10, y + 10), style, block, &tile.title);
        }
        if let Some(percent) = tile.progress {
            let y = area.bottom() - BAR;
            self.canvas
                .fill(Area::new(x, y, SIDE, BAR), BACKGROUND, SOLID);
            let done = SIDE * i32::from(percent.min(100)) / 100;
            self.canvas.fill(Area::new(x, y, done, BAR), WHITE, SOLID);
        }
        if focus == Focus::Here {
            self.canvas.ring(area.grown(RING), RADIUS + RING, RING, LIT);
        }
    }

    /// A row of tiles that moves sideways.
    pub(super) fn recent(&mut self, tiles: &[Tile], focus: Option<usize>, y: i32) {
        let place = |i: usize| MARGIN + i as i32 * (SIDE + GAP);
        if let Some(focus) = focus {
            let follow = Follow {
                view: MAIN.w,
                length: place(tiles.len()) - GAP + MARGIN,
                peek: (MARGIN * 2, MARGIN * 2),
            };
            let start = place(focus);
            self.scroll.right = follow.to(self.scroll.right, (start, start + SIDE));
        }
        for (i, tile) in tiles.iter().enumerate() {
            let x = place(i) - self.scroll.right;
            let focus = Focus::among(i, focus);
            if Area::new(x, y, SIDE, SIDE).grown(RING).is_visible() {
                self.tile(tile, (x, y), focus);
            }
        }
    }
}
