//! A console: its recent games, the letters, and all its games. The letters stay in view.

use std::time::Duration;

use super::super::area::Area;
use super::super::colour::{BACKGROUND, CHOSEN, DIM, SOLID, TEXT, WHITE, colour};
use super::super::motion::{GLIDE, Highlight, Lit, Part, Topic, Track, seen};
use super::super::pixel::Pixel;
use super::super::text::{Block, Style};
use super::super::widgets::{Follow, MARGIN, RADIUS};
use super::tile::{GAP, RING, SIDE};
use super::{MAIN, Tools, WIDTH};
use crate::menu::GAMES_ACROSS;
use crate::menu::view::{ConsoleFocus, ConsoleView};

const HEADING: i32 = 24;
/// From the recent games' heading to their tiles, so that the focus fits.
const BELOW_HEADING: i32 = 6;
const STRIP: i32 = 38;
const LETTER_HEIGHT: i32 = 31;
const LETTER_MIN_WIDTH: i32 = 26;
const LETTER_RADIUS: i32 = 6;
const FADE: i32 = 48;
const PITCH: i32 = SIDE + GAP;
/// Other games after another letter was chosen.
const OTHERS: Duration = Duration::from_millis(180);
const NO_GAMES: Pixel = colour(0x1b_1f_27);

/// Where the parts are, counted from the top of everything.
struct Places {
    /// The line above all games.
    all: i32,
    strip: i32,
    games: i32,
    height: i32,
}

impl Places {
    fn new(view: &ConsoleView) -> Self {
        let recent = view.recent.as_ref();
        let all = recent.map_or(0, |_| HEADING + BELOW_HEADING + SIDE + GAP);
        let strip = all + HEADING;
        let games = strip + STRIP + 5;
        let rows = view.total.div_ceil(GAMES_ACROSS) as i32;
        Self {
            all,
            strip,
            games,
            height: games + rows * PITCH,
        }
    }

    /// What has to be in view, with the space above it.
    fn of(&self, view: &ConsoleView) -> ((i32, i32), i32) {
        match view.focus {
            ConsoleFocus::Nothing | ConsoleFocus::Recent(_) => ((0, 0), 0),
            ConsoleFocus::Letter(_) => ((self.strip, self.strip + STRIP), 36),
            ConsoleFocus::Game(place) => {
                let last = view.total.saturating_sub(1) / GAMES_ACROSS;
                let row = place / GAMES_ACROSS;
                let top = self.games + row as i32 * PITCH;
                let start = if row == 0 && view.recent.is_none() {
                    0
                } else {
                    top
                };
                let end = if row == last {
                    self.height
                } else {
                    top + SIDE + 20
                };
                ((start, end), 90)
            }
        }
    }
}

/// Where a game is, below the top of all games.
fn tile_place(place: usize) -> (i32, i32) {
    let (row, column) = (place / GAMES_ACROSS, place % GAMES_ACROSS);
    (MARGIN + column as i32 * PITCH, row as i32 * PITCH)
}

impl Tools<'_> {
    pub(super) fn console(&mut self, view: &ConsoleView) {
        let places = Places::new(view);
        let (item, above) = places.of(view);
        let follow = Follow {
            view: MAIN.h,
            length: places.height,
            peek: (above, 0),
        };
        self.scroll.down = follow.to(self.scroll.down, item);
        let top = MAIN.y - self.motion.slide(Track::Down, self.scroll.down, GLIDE);
        let letter = view.letters.get(view.letter).map_or("", |letter| &**letter);
        let others = self.motion.fresh(Topic::Letter, ("", letter), OTHERS);
        if let Some(recent) = &view.recent {
            self.heading("Recent", top + 10);
            let y = top + HEADING + BELOW_HEADING;
            if recent.is_empty() {
                self.no_games_match(y);
            }
            let focus = match view.focus {
                ConsoleFocus::Recent(place) => Some(place),
                ConsoleFocus::Nothing | ConsoleFocus::Letter(_) | ConsoleFocus::Game(_) => None,
            };
            self.recent(recent, focus, y);
        }
        self.games(view, top + places.games);
        self.canvas
            .fill(MAIN, BACKGROUND, SOLID - seen(0.15, others));
        self.all_games(view, top + places.all);
        if view.total > 0 {
            self.letters(view, (top + places.strip).max(MAIN.y));
        }
    }

    fn heading(&mut self, text: &str, middle: i32) {
        let style = Style::bold(18, DIM);
        self.canvas.text((MARGIN, middle), style, text);
    }

    fn no_games_match(&mut self, y: i32) {
        self.canvas
            .rounded(Area::new(MARGIN, y, SIDE, SIDE), RADIUS, NO_GAMES);
        let style = Style::regular(18, DIM);
        for (line, middle) in ["No games", "match"].iter().zip([y + 53, y + 75]) {
            let width = self.canvas.text_width(style, line);
            let x = MARGIN + (SIDE - width) / 2;
            self.canvas.text((x, middle), style, line);
        }
    }

    fn all_games(&mut self, view: &ConsoleView, top: i32) {
        self.heading("All games", top + 10);
        let style = Style::regular(18, DIM);
        let width = self.canvas.text_width(style, &view.count);
        let x = MARGIN + WIDTH - width;
        self.canvas.text((x, top + 10), style, &view.count);
        let block = Block {
            width: 560,
            line_height: 27,
            max_lines: 6,
        };
        let place = (MARGIN, top + HEADING + 12);
        self.canvas
            .paragraph(place, Style::regular(20, TEXT), block, &view.note);
    }

    fn games(&mut self, view: &ConsoleView, top: i32) {
        let focus = match view.focus {
            ConsoleFocus::Game(place) => Some(place),
            ConsoleFocus::Nothing | ConsoleFocus::Letter(_) | ConsoleFocus::Recent(_) => None,
        };
        for (tile, place) in view.games.iter().zip(view.first..) {
            let (x, y) = tile_place(place);
            let area = Area::new(x, top + y, SIDE, SIDE);
            if area.grown(RING).overlap(MAIN).h > 0 {
                let lit = Lit::at(place, focus);
                let name = self.motion.name(Part::Games, &tile.game, lit);
                self.tile(tile, (x, top + y), name);
            }
        }
        let Some(focus) = focus else { return };
        let tile = focus
            .checked_sub(view.first)
            .and_then(|place| view.games.get(place));
        if let Some(tile) = tile {
            self.ring((Part::Games, focus), tile, tile_place(focus), (0, top));
        }
    }

    /// One line with the chosen letter, or the one with the focus, in the middle.
    fn letters(&mut self, view: &ConsoleView, y: i32) {
        self.canvas
            .fill(Area::new(0, y, MAIN.w, STRIP), BACKGROUND, SOLID);
        let focus = match view.focus {
            ConsoleFocus::Letter(place) => Some(place),
            ConsoleFocus::Nothing | ConsoleFocus::Recent(_) | ConsoleFocus::Game(_) => None,
        };
        let centre = focus.unwrap_or(view.letter);
        let buttons = self.letter_buttons(&view.letters);
        let x = buttons.last().map_or(0, |(x, width)| x + width);
        let more = (x - WIDTH).max(0);
        let middle = buttons.get(centre).map_or(0, |(x, width)| x + width / 2);
        let scroll = (middle - WIDTH / 2).clamp(0, more);
        let scroll = self.motion.slide(Track::Letters, scroll, GLIDE);
        let corner = (MARGIN - scroll, y + 2);
        let area = |(x, width)| Area::new(x, 0, width, LETTER_HEIGHT);
        let chosen = focus.and_then(|focus| Some((focus, *buttons.get(focus)?)));
        let highlight = chosen.map_or(Highlight::NONE, |(focus, button)| {
            let highlight = self.motion.highlight((Part::Letters, focus), area(button));
            highlight.moved(corner.0, corner.1)
        });
        let strip = Area::new(MARGIN, y, WIDTH, STRIP);
        self.canvas.clip(strip);
        let on_screen = |button| {
            let area = area(button);
            Area::new(area.x + corner.0, corner.1, area.w, area.h)
        };
        self.letter_row(view, buttons.into_iter().map(on_screen), highlight);
        self.fade_sides(strip, scroll, more);
        self.canvas.clip(MAIN);
    }

    fn letter_row(
        &mut self,
        view: &ConsoleView,
        buttons: impl Iterator<Item = Area> + Clone,
        highlight: Highlight,
    ) {
        if let Some(chosen) = buttons.clone().nth(view.letter)
            && !highlight.covers(view.letter)
        {
            self.canvas.rounded(chosen, LETTER_RADIUS, CHOSEN);
        }
        highlight.draw(self.canvas, LETTER_RADIUS);
        if highlight.is_at(view.letter) {
            self.canvas.ring(highlight.area, LETTER_RADIUS, 3, WHITE);
        }
        for (place, (button, letter)) in buttons.zip(&view.letters).enumerate() {
            let style = if view.letter == place {
                Style::bold(18, highlight.ink(place, WHITE))
            } else {
                Style::regular(18, highlight.ink(place, DIM))
            };
            self.letter(letter, button, style);
        }
    }

    /// Where each letter starts, and its width.
    fn letter_buttons(&mut self, letters: &[String]) -> Vec<(i32, i32)> {
        let mut x = 0;
        let mut buttons = Vec::new();
        for (place, letter) in letters.iter().enumerate() {
            let padding = if place == 0 { 8 } else { 6 };
            let text = self.canvas.text_width(Style::bold(18, WHITE), letter);
            let width = (text + 2 * padding).max(LETTER_MIN_WIDTH);
            buttons.push((x, width));
            x += width;
        }
        buttons
    }

    fn letter(&mut self, letter: &str, area: Area, style: Style) {
        let width = self.canvas.text_width(style, letter);
        let x = area.x + (area.w - width) / 2;
        self.canvas.text((x, area.middle()), style, letter);
    }

    /// Shows that there is more to the left or right.
    fn fade_sides(&mut self, area: Area, scroll: i32, more: i32) {
        for i in 0..FADE {
            let opacity = SOLID - (i * 255 / FADE) as u8;
            let column = |x| Area::new(x, area.y, 1, area.h);
            if scroll > 0 {
                self.canvas.fill(column(area.x + i), BACKGROUND, opacity);
            }
            if scroll < more {
                let x = area.right() - 1 - i;
                self.canvas.fill(column(x), BACKGROUND, opacity);
            }
        }
    }
}
