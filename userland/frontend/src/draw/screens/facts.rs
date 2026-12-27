//! Rows to read under headings. They fit on the screen, and nothing has the highlight.

use super::super::area::Area;
use super::super::colour::{DIM, TEXT};
use super::super::text::Style;
use super::super::widgets::{MARGIN, PADDING, Value};
use super::{MAIN, Tools, WIDTH};
use crate::menu::view::Row;

const ROW_HEIGHT: i32 = 34;
const HEADING: i32 = 24;
/// Above every heading but the first.
const GAP: i32 = 10;

impl Tools<'_> {
    pub(super) fn facts(&mut self, groups: &[(&'static str, Vec<Row>)]) {
        let mut y = MAIN.y;
        for (heading, rows) in groups {
            self.canvas
                .text((MARGIN, y + HEADING / 2), Style::bold(18, DIM), heading);
            y += HEADING;
            for row in rows {
                let area = Area::new(MARGIN, y, WIDTH, ROW_HEIGHT).wider(PADDING);
                let value = Value::new(&row.value, 20, DIM);
                let style = Style::regular(20, TEXT);
                self.canvas.label_and_value(area, &row.label, style, &value);
                y += ROW_HEIGHT;
            }
            y += GAP;
        }
    }
}
