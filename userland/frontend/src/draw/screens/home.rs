//! The home screen: recent games, and the consoles in two rows.

use super::super::area::Area;
use super::super::colour::{CARD as CARD_COLOUR, TEXT};
use super::super::motion::{GLIDE, Highlight, Part, Track};
use super::super::text::{Block, Style};
use super::super::widgets::{Colours, Follow, MARGIN};
use super::{MAIN, Tools};
use crate::menu::view::{HomeFocus, HomeView};

const CARD: (i32, i32) = (160, 88);
const GAP: i32 = 10;
const ROWS: usize = 2;
const RECENT_TOP: i32 = 56;
const HEADING_MIDDLE: i32 = 210;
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
        let scroll = self.motion.slide(Track::Consoles, scroll, GLIDE);
        let area = |i: usize| {
            let y = top + (i % ROWS) as i32 * (CARD.1 + GAP);
            Area::new(place(i), y, CARD.0, CARD.1)
        };
        let highlight = focus.map_or(Highlight::NONE, |focus| {
            let highlight = self.motion.highlight((Part::Consoles, focus), area(focus));
            highlight.moved(-scroll, 0)
        });
        let cards = (0..consoles.len()).map(|i| {
            let area = area(i);
            (i, Area::new(area.x - scroll, area.y, area.w, area.h))
        });
        let cards: Vec<_> = cards.filter(|(_, area)| area.is_visible()).collect();
        highlight.draw_with(self.canvas, cards.iter().copied(), |_| Some(CARD_COLOUR));
        for (i, area) in cards {
            if let Some((name, count)) = consoles.get(i) {
                self.console_card(area, (name, count), highlight.colours(i));
            }
        }
    }

    fn console_card(&mut self, area: Area, (name, count): (&str, &str), colours: Colours) {
        let block = Block {
            width: CARD.0 - 20,
            line_height: 23,
            max_lines: 2,
        };
        let name_style = Style::bold(20, colours.text);
        let place = (area.x + 10, area.y + 9);
        self.canvas.paragraph(place, name_style, block, name);
        let count_style = Style::regular(18, colours.dim);
        let place = (area.x + 10, area.bottom() - 18);
        self.canvas
            .text_within(place, count_style, count, block.width);
    }
}
