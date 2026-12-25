//! One game: its box art, how things are, and what can be done.

use super::super::area::Area;
use super::super::colour::{CARD, DIM, LIT, TEXT, WARNING};
use super::super::text::{Block, Style};
use super::super::widgets::{Focus, MARGIN};
use super::tile::SIDE;
use super::{MAIN, Tools, WIDTH};
use crate::menu::view::{GameView, Progress, Row};

const LEFT: i32 = MARGIN + SIDE + 24;
const COLUMN: i32 = WIDTH - SIDE - 24;
const GAP: i32 = 12;
const ROW_HEIGHT: i32 = 48;
const ROW_GAP: i32 = 8;
const SMALL: Block = Block {
    width: COLUMN,
    line_height: 23,
    max_lines: 3,
};

impl Tools<'_> {
    pub(super) fn game(&mut self, view: &GameView) {
        let top = MAIN.y + 4;
        self.tile(&view.tile, (MARGIN, top), Focus::Elsewhere);
        let title = Block {
            width: COLUMN,
            line_height: 32,
            max_lines: 2,
        };
        let (small, dim) = (Style::regular(18, TEXT), Style::regular(18, DIM));
        let canvas = &mut *self.canvas;
        let mut y = top;
        y += canvas.paragraph((LEFT, y), Style::bold(28, TEXT), title, &view.tile.title);
        y += canvas.paragraph((LEFT, y + 4), dim, SMALL, &view.version) + 4 + GAP;
        if let Some((what, help)) = &view.problem {
            y += canvas.paragraph((LEFT, y), small.with_colour(WARNING), SMALL, what);
            y += canvas.paragraph((LEFT, y), dim, SMALL, help) + GAP;
        }
        if let Some(progress) = &view.progress {
            self.progress(progress, y);
            y += 28 + 6 + 12 + GAP;
        }
        let room = self.canvas.paragraph_height(dim, SMALL, &view.room);
        let space = MAIN.bottom() - 6 - y - if room > 0 { room + GAP } else { 0 };
        y += self.actions(&view.rows, view.focus, y, space);
        self.canvas
            .paragraph((LEFT, y + GAP - ROW_GAP), dim, SMALL, &view.room);
    }

    fn progress(&mut self, progress: &Progress, y: i32) {
        let row = Area::new(LEFT - 16, y, COLUMN + 32, 28);
        let style = Style::regular(20, TEXT);
        self.canvas
            .label_and_value(row, &progress.what, &progress.left, (style, 20, TEXT));
        let bar = Area::new(LEFT, y + 34, COLUMN, 12);
        self.canvas.rounded(bar, 6, CARD);
        let done = COLUMN * i32::from(progress.percent.min(100)) / 100;
        // A round end needs some length.
        let done = if done > 0 { done.max(12) } else { 0 };
        self.canvas.rounded(Area { w: done, ..bar }, 6, LIT);
    }

    /// The rows are lower if they would not all fit. Gives their height.
    fn actions(&mut self, rows: &[Row], focus: usize, top: i32, space: i32) -> i32 {
        let count = (rows.len() as i32).max(1);
        let pitch = ((space + ROW_GAP) / count).min(ROW_HEIGHT + ROW_GAP);
        for ((place, row), y) in rows.iter().enumerate().zip((top..).step_by(pitch as usize)) {
            let area = Area::new(LEFT, y, COLUMN, pitch - ROW_GAP);
            let focus = Focus::at(place, focus);
            self.canvas
                .labelled_row(area, &row.label, &row.value, focus);
        }
        pitch * count
    }
}
