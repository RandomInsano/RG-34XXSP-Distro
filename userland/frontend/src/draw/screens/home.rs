//! The home screen: recent games, and the consoles in two rows.

use super::super::area::Area;
use super::super::colour::{CARD as CARD_COLOUR, TEXT, WHITE};
use super::super::motion::{GLIDE, Highlight, Part, Track};
use super::super::shelf::Art;
use super::super::text::{Block, Style};
use super::super::widgets::{Follow, MARGIN, RADIUS};
use super::tile::RING;
use super::{MAIN, Tools};
use crate::menu::view::{ConsoleCard, HomeFocus, HomeView};

const CARD: (i32, i32) = (160, 88);
const GAP: i32 = 10;
const ROWS: usize = 2;
/// The room for a console's name.
const NAME: Block = Block {
    width: CARD.0 - 16,
    line_height: 20,
    max_lines: 2,
};
/// The room for its number of games.
const COUNT: Block = Block {
    width: CARD.0 - 16,
    line_height: 18,
    max_lines: 1,
};
const RECENT_TOP: i32 = 54;
const HEADING_MIDDLE: i32 = 206;
const CONSOLES_TOP: i32 = 227;

impl Tools<'_> {
    pub(super) fn home(&mut self, view: &HomeView) {
        let (recent, console) = match view.focus {
            HomeFocus::Recent(place) => (Some(place), None),
            HomeFocus::Console(place) => (None, Some(place)),
        };
        // The frame around a tile reaches a little into the header.
        self.canvas.clip(MAIN.grown(RING));
        let mut top = MAIN.y;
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
    fn consoles(&mut self, consoles: &[ConsoleCard], focus: Option<usize>, top: i32) {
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
        let cards: Vec<_> = cards
            .filter(|(_, area)| area.grown(RING).is_visible())
            .collect();
        for (i, area) in cards {
            if let Some(card) = consoles.get(i) {
                self.console_card(area, card);
            }
        }
        highlight.draw_ring(self.canvas, RING);
    }

    fn console_card(&mut self, area: Area, card: &ConsoleCard) {
        if let Some(picture) = self.shelf.get(&Art::Console(card.id)) {
            self.canvas.picture(picture, (area.x, area.y), RADIUS, 0);
        } else {
            self.canvas.rounded(area, RADIUS, CARD_COLOUR);
        }
        let place = (area.x + 8, area.y + 7);
        self.canvas
            .shadowed(place, Style::bold(17, WHITE), NAME, &card.name);
        let place = (area.x + 8, area.bottom() - 7 - COUNT.line_height);
        self.canvas
            .shadowed(place, Style::regular(16, WHITE), COUNT, &card.count);
    }
}
