//! What is drawn over a game, and the last thing shown before the handheld is off.

use super::area::{Area, SCREEN};
use super::canvas::Canvas;
use super::colour::{BACKGROUND, DIM, SOLID, TEXT, colour};
use super::text::{Block, Style};
use super::widgets::{Focus, MARGIN};

const PANEL: Area = Area::new(0, 0, 330, SCREEN.h);
const FIRST_ROW: i32 = 94;
const ROW_HEIGHT: i32 = 48;
/// From one row to the next.
const STEP: usize = 56;

impl Canvas {
    /// Draws the panel of a paused game. Each row has a label and a value.
    pub fn pause_panel(&mut self, game: &str, rows: &[(&str, String)], focus: usize) {
        self.unclip();
        self.fill(PANEL, BACKGROUND, SOLID);
        let width = PANEL.w - 2 * MARGIN;
        self.text_within((MARGIN, 36), Style::bold(26, TEXT), "Paused", width);
        self.text_within((MARGIN, 64), Style::regular(18, DIM), game, width);
        for ((place, (label, value)), y) in rows.iter().enumerate().zip((FIRST_ROW..).step_by(STEP))
        {
            let area = Area::new(MARGIN, y, width, ROW_HEIGHT);
            self.labelled_row(area, label, value, Focus::at(place, focus));
        }
    }

    /// Fills the screen with black, and a title with a text below it in the middle.
    pub fn farewell(&mut self, title: &str, text: &str) {
        self.unclip();
        self.fill(SCREEN, colour(0), SOLID);
        let style = Style::bold(26, TEXT);
        let x = (SCREEN.w - self.text_width(style, title)) / 2;
        self.text((x, 218), style, title);
        let style = Style::regular(20, DIM);
        let width = self.text_width(style, text).min(520);
        let block = Block {
            width,
            line_height: 28,
            max_lines: 2,
        };
        self.paragraph(((SCREEN.w - width) / 2, 240), style, block, text);
    }
}
