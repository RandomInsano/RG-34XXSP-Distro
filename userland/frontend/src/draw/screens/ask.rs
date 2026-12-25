//! A question with its answers.

use super::super::area::Area;
use super::super::colour::TEXT;
use super::super::text::{Block, Style};
use super::super::widgets::{Focus, MARGIN};
use super::{MAIN, Tools, WIDTH};
use crate::menu::view::AskView;

const ROW_HEIGHT: i32 = 48;
const ROW_GAP: i32 = 8;

impl Tools<'_> {
    pub(super) fn ask(&mut self, view: &AskView) {
        let title = Block {
            width: WIDTH,
            line_height: 31,
            max_lines: 2,
        };
        let text = Block {
            width: 600,
            line_height: 27,
            max_lines: 6,
        };
        let mut y = MAIN.y + 12;
        y += self
            .canvas
            .paragraph((MARGIN, y), Style::bold(24, TEXT), title, &view.title);
        y += 12;
        y += self
            .canvas
            .paragraph((MARGIN, y), Style::regular(20, TEXT), text, &view.text);
        y += 20;
        for (place, row) in view.rows.iter().enumerate() {
            let area = Area::new(MARGIN, y, WIDTH, ROW_HEIGHT);
            let focus = Focus::at(place, view.focus);
            self.canvas
                .labelled_row(area, &row.label, &row.value, focus);
            y += ROW_HEIGHT + ROW_GAP;
        }
    }
}
