//! A question with its answers.

use super::super::area::Area;
use super::super::colour::TEXT;
use super::super::motion::Part;
use super::super::text::{Block, Style};
use super::super::widgets::{MARGIN, PADDING, ROW_GAP};
use super::{MAIN, Tools, WIDTH};
use crate::menu::view::AskView;

const ROW_HEIGHT: i32 = 48;
const TITLE_BLOCK: Block = Block {
    width: WIDTH,
    line_height: 31,
    max_lines: 2,
};
const TEXT_BLOCK: Block = Block {
    width: 600,
    line_height: 27,
    max_lines: 6,
};

impl Tools<'_> {
    pub(super) fn ask(&mut self, view: &AskView) {
        let mut y = MAIN.y + 12;
        y += self
            .canvas
            .paragraph((MARGIN, y), Style::bold(24, TEXT), TITLE_BLOCK, &view.title);
        y += 12;
        y += self.canvas.paragraph(
            (MARGIN, y),
            Style::regular(20, TEXT),
            TEXT_BLOCK,
            &view.text,
        );
        y += 20;
        let area = |place: usize| {
            let y = y + place as i32 * (ROW_HEIGHT + ROW_GAP);
            Area::new(MARGIN - PADDING, y, WIDTH + 2 * PADDING, ROW_HEIGHT)
        };
        let highlight = self
            .motion
            .highlight((Part::Rows, view.focus), area(view.focus));
        let cards = (0..view.rows.len()).map(|place| (place, area(place)));
        highlight.draw_with(self.canvas, cards, |_| None);
        for (place, row) in view.rows.iter().enumerate() {
            let colours = highlight.colours(place);
            self.canvas
                .row_texts(area(place), (&row.label, &row.value), colours);
        }
    }
}
