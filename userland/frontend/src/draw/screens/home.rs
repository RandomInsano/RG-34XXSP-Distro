//! The home screen: recent games, and the consoles in two rows.

use super::super::area::Area;
use super::super::colour::TEXT;
use super::super::text::Style;
use super::super::widgets::{Focus, Follow, MARGIN, RADIUS};
use super::{MAIN, Tools};
use crate::menu::view::{HomeFocus, HomeView};

const CARD: (i32, i32) = (160, 88);
const GAP: i32 = 10;
const ROWS: usize = 2;
const RECENT_TOP: i32 = 54;
const HEADING_MIDDLE: i32 = 208;
const CONSOLES_TOP: i32 = 238;

impl Tools<'_> {
    pub(super) fn home(&mut self, view: &HomeView) {
        let (recent, console) = match view.focus {
            HomeFocus::Recent(place) => (Some(place), None),
            HomeFocus::Console(place) => (None, Some(place)),
        };
        let mut top = MAIN.y + 8;
        if !view.recent.is_empty() {
            self.recent(&view.recent, recent, RECENT_TOP);
            let style = Style::bold(26, TEXT);
            self.canvas
                .text((MARGIN, HEADING_MIDDLE), style, "Consoles");
            top = CONSOLES_TOP;
        }
        self.consoles(&view.consoles, console, top);
    }

    /// They move sideways too. How far follows from the one with the focus, as they are few.
    fn consoles(&mut self, consoles: &[(String, String)], focus: Option<usize>, top: i32) {
        let place = |i: usize| MARGIN + (i / ROWS) as i32 * (CARD.0 + GAP);
        let follow = Follow {
            view: MAIN.w,
            length: place(consoles.len() + 1) - GAP + MARGIN,
            peek: (MARGIN + 14, MARGIN + 14),
        };
        let start = place(focus.unwrap_or_default());
        let scroll = follow.to(0, (start, start + CARD.0));
        for (i, (name, count)) in consoles.iter().enumerate() {
            let y = top + (i % ROWS) as i32 * (CARD.1 + GAP);
            let area = Area::new(place(i) - scroll, y, CARD.0, CARD.1);
            if !area.is_visible() {
                continue;
            }
            let colours = Focus::among(i, focus).colours();
            self.canvas.rounded(area, RADIUS, colours.card);
            let room = CARD.0 - 20;
            let (name_style, count_style) = (
                Style::bold(20, colours.text),
                Style::regular(18, colours.dim),
            );
            self.canvas
                .text_within((area.x + 10, y + 22), name_style, name, room);
            let bottom = area.bottom() - 20;
            self.canvas
                .text_within((area.x + 10, bottom), count_style, count, room);
        }
    }
}
