//! A game's box art, or its name if there is none.

use super::super::area::Area;
use super::super::colour::{BACKGROUND, CARD, SOLID, WHITE};
use super::super::motion::{FILL, GLIDE, Highlight, Part, Track};
use super::super::shelf::Art;
use super::super::text::{Block, Style};
use super::super::widgets::{Follow, MARGIN, RADIUS};
use super::{MAIN, Tools};
use crate::menu::view::Tile;

/// The width and height of a tile.
pub(super) const SIDE: i32 = 128;
/// Between two tiles.
pub(super) const GAP: i32 = 10;
/// The frame around the tile with the focus.
pub(super) const RING: i32 = 4;
const BAR: i32 = 8;

impl Tools<'_> {
    pub(super) fn tile(&mut self, tile: &Tile, (x, y): (i32, i32)) {
        let area = Area::new(x, y, SIDE, SIDE);
        let art = Art::Cover(tile.game.clone());
        if self.shelf.is_without(&art) {
            self.traces.lacking.push(tile.game.clone());
        }
        if let Some(cover) = self.shelf.get(&art) {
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
            let track = Track::Unpacked(tile.game.clone());
            let done = self.motion.slide(track, done, FILL);
            self.canvas.fill(Area::new(x, y, done, BAR), WHITE, SOLID);
        }
    }

    /// Draws the frame around the tile the buttons act on. `place` counts from a corner that is at `corner` now.
    pub(super) fn ring(
        &mut self,
        chosen: (Part, usize),
        tile: &Tile,
        place: (i32, i32),
        corner: (i32, i32),
    ) {
        let area = Area::new(place.0, place.1, SIDE, SIDE);
        let highlight: Highlight = self.motion.highlight(chosen, area);
        highlight
            .moved(corner.0, corner.1)
            .draw_ring(self.canvas, RING);
        let place = (place.0 + corner.0, place.1 + corner.1);
        self.traces.chosen = Some((tile.clone(), place));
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
        let right = self.motion.slide(Track::Right, self.scroll.right, GLIDE);
        for (i, tile) in tiles.iter().enumerate() {
            let x = place(i) - right;
            if Area::new(x, y, SIDE, SIDE).grown(RING).is_visible() {
                self.tile(tile, (x, y));
            }
        }
        if let Some((focus, tile)) = focus.and_then(|focus| Some((focus, tiles.get(focus)?))) {
            self.ring((Part::Recent, focus), tile, (place(focus), 0), (-right, y));
        }
    }
}
