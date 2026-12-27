//! The menu of a paused game: a panel that slides in from the left. Its saves are a page in it, and the picture of the
//! chosen one then covers the game beside it.

use std::time::Duration;

use super::list::EDGE;
use super::{Scroll, Tools, Traces};
use crate::draw::area::{Area, SCREEN};
use crate::draw::canvas::Canvas;
use crate::draw::colour::{BACKGROUND, BAR, DIM, SOLID, TEXT, WARNING};
use crate::draw::motion::{Curve, Pace, Topic, seen};
use crate::draw::panel::{Drawer, Goal, HEIGHT, WIDTH, rows};
use crate::draw::shelf::Shelf;
use crate::draw::text::{Block, Style};
use crate::draw::widgets::{Hint, MARGIN, PADDING};
use crate::menu::view::SavesView;

/// The most room for the picture of a save.
pub const PICTURE_SIZE: (usize, usize) = (350, 262);
/// Beside the panel.
const PREVIEW: Area = Area::new(WIDTH, 0, SCREEN.w - WIDTH, HEIGHT);
/// Between the picture and what is said below it.
const NOTE_GAP: i32 = 12;
/// What is said there, and below the title.
const SMALL: Block = Block {
    width: WIDTH - 2 * MARGIN,
    line_height: 22,
    max_lines: 3,
};
const NOTE: Block = Block {
    width: PICTURE_SIZE.0 as i32,
    ..SMALL
};
/// Where the text below the title begins, and where the first row does if that is one line.
const BELOW_TITLE: i32 = 53;
const ROWS: i32 = 90;
/// The saves end a little above the bar at the bottom.
const SAVES: Area = Area::new(
    MARGIN - PADDING,
    ROWS - EDGE,
    WIDTH - 2 * (MARGIN - PADDING),
    HEIGHT - ROWS + EDGE,
);
/// Another page comes in from this far away.
const ASIDE: f32 = 24.0;
const TURNS: Duration = Duration::from_millis(160);
/// The picture of another save.
const OTHER: Duration = Duration::from_millis(160);

/// What a paused game shows.
#[derive(Clone, Debug)]
pub struct PauseView {
    /// The name of the game.
    pub game: String,
    /// What suddenly is not connected any more, if the game was paused because of that.
    pub lost: Option<String>,
    /// What can be done.
    pub page: PausePage,
}

/// A page of the menu.
#[derive(Clone, Debug)]
pub enum PausePage {
    /// What can be chosen, with values.
    Menu {
        /// The choices.
        rows: Vec<(&'static str, String)>,
        /// The one the buttons act on.
        focus: usize,
    },
    /// The saves, to load one.
    Saves {
        /// All of them, and the picture of one.
        saves: SavesView,
        /// What A does with that.
        effect: &'static str,
    },
    /// Whether to delete the chosen save.
    Delete {
        /// All of them, and its picture.
        saves: SavesView,
        /// Which one it is.
        warning: String,
        /// 0 to keep it, 1 to delete it.
        focus: usize,
    },
}

impl PausePage {
    const fn depth(&self) -> u8 {
        match self {
            Self::Menu { .. } => 0,
            Self::Saves { .. } => 1,
            Self::Delete { .. } => 2,
        }
    }
}

impl PauseView {
    /// What the buttons do.
    #[must_use]
    pub fn hints(&self) -> Vec<Hint<'static>> {
        match &self.page {
            PausePage::Menu { .. } => vec![("A", "Select"), ("B", "Resume")],
            PausePage::Saves { effect, .. } => vec![("A", *effect), ("B", "Back"), ("X", "Delete")],
            PausePage::Delete { .. } => vec![("A", "Select"), ("B", "Back")],
        }
    }

    const fn title(&self) -> &'static str {
        match &self.page {
            PausePage::Menu { .. } => "Paused",
            PausePage::Saves { .. } => "Load state",
            PausePage::Delete { .. } => "Delete this save?",
        }
    }
}

/// The menu of a paused game.
#[derive(Debug, Default)]
pub struct PausePanel {
    drawer: Drawer,
    last: Option<PauseView>,
    scroll: Scroll,
    traces: Traces,
    /// Since when this page is there, and from how far it came.
    turned: Option<(Duration, f32)>,
}

impl PausePanel {
    /// It is not there yet.
    #[must_use]
    pub fn new(pace: Pace) -> Self {
        Self {
            drawer: Drawer::new(pace),
            ..Self::default()
        }
    }

    /// Whether any of it may be on the screen.
    #[must_use]
    pub const fn is_there(&self) -> bool {
        self.last.is_some()
    }

    /// A button was pressed.
    pub const fn touch(&mut self, now: Duration) {
        self.drawer.motion.touch(now);
    }

    /// When it has to be drawn again.
    #[must_use]
    pub const fn due(&self) -> Option<Duration> {
        self.drawer.motion.due()
    }

    /// Draws it on its way in, or out if there is nothing to show any more. `pictures` has those of the saves.
    pub fn draw(
        &mut self,
        (canvas, pictures): (&mut Canvas, &Shelf),
        view: Option<PauseView>,
        now: Duration,
    ) {
        let goal = if view.is_some() { Goal::In } else { Goal::Out };
        if let Some(view) = &view {
            self.turn_to(view, now);
        }
        self.last = view.or(self.last.take());
        let seen = self.drawer.seen(goal, now);
        let far = self
            .turned
            .map_or(1.0, |(since, _)| self.drawer.motion.since(since, TURNS));
        let from = self.turned.map_or(0.0, |(_, from)| from);
        let aside = (from * (1.0 - Curve::Out.at(far))).round() as i32;
        let Some(view) = self.last.as_ref().filter(|_| seen > 0 || goal == Goal::In) else {
            (self.last, self.turned) = (None, None);
            return;
        };
        let mut tools = Tools {
            canvas,
            shelf: pictures,
            scroll: &mut self.scroll,
            motion: &mut self.drawer.motion,
            traces: &mut self.traces,
        };
        // On its way out only the panel is left: the game goes on beside it.
        if let (PausePage::Saves { saves, .. } | PausePage::Delete { saves, .. }, Goal::In) =
            (&view.page, goal)
        {
            tools.preview(saves);
        }
        tools.panel(view, (seen, aside));
        tools.canvas.unclip();
    }

    /// If this is another page than the last, it comes from the side.
    fn turn_to(&mut self, view: &PauseView, now: Duration) {
        let depth = view.page.depth();
        let before = self.last.as_ref().map(|last| last.page.depth());
        if let Some(before) = before.filter(|before| *before != depth) {
            let from = if depth > before { ASIDE } else { -ASIDE };
            self.turned = Some((now, from));
            self.scroll = Scroll::default();
            self.drawer.motion.forget();
        }
    }
}

impl Tools<'_> {
    /// `seen` is how much of the panel is on the screen, and `aside` how far its page is from its place.
    fn panel(&mut self, view: &PauseView, (seen, aside): (i32, i32)) {
        let panel = Area::new(seen - WIDTH, 0, WIDTH, SCREEN.h);
        self.canvas.unclip();
        self.canvas.fill(panel, BACKGROUND, SOLID);
        self.canvas.clip(panel);
        let right = panel.x + aside;
        let x = right + MARGIN;
        let title = Style::bold(26, TEXT);
        self.canvas
            .text_within((x, 36), title, view.title(), SMALL.width);
        let height = self.below_title(view, x);
        let at = (x, ROWS + height - SMALL.line_height, SMALL.width);
        match &view.page {
            PausePage::Menu {
                rows: choices,
                focus,
            } => {
                rows(self.canvas, self.motion, at, choices, *focus);
            }
            PausePage::Saves { saves, .. } => self.save_rows(saves, SAVES, right),
            PausePage::Delete { focus, .. } => {
                let answers = ["Keep it", "Delete it"].map(|answer| (answer, String::new()));
                rows(self.canvas, self.motion, at, &answers, *focus);
            }
        }
    }

    /// Writes what stands there, from this column. Gives its height.
    fn below_title(&mut self, view: &PauseView, x: i32) -> i32 {
        let (text, colour, max_lines) = match (&view.page, &view.lost) {
            (PausePage::Delete { warning, .. }, _) => (warning.clone(), DIM, SMALL.max_lines),
            (_, Some(lost)) => (format!("{lost} disconnected"), WARNING, 1),
            (_, None) => (view.game.clone(), DIM, 1),
        };
        let block = Block { max_lines, ..SMALL };
        let style = Style::regular(18, colour);
        self.canvas.paragraph((x, BELOW_TITLE), style, block, &text)
    }

    /// The picture of the chosen save, in the middle of what the panel leaves of the screen.
    fn preview(&mut self, view: &SavesView) {
        self.canvas.unclip();
        self.canvas.fill(PREVIEW, BAR, SOLID);
        let most = (PICTURE_SIZE.0 as i32, PICTURE_SIZE.1 as i32);
        let (_, height) = self.picture_size(view, most);
        let style = Style::regular(18, DIM);
        let whole = format!("{} {}", view.note, view.room);
        let note = self.canvas.paragraph_height(style, NOTE, whole.trim());
        let gap = if note == 0 { 0 } else { NOTE_GAP };
        let y = (PREVIEW.h - height - gap - note) / 2;
        self.save_picture(view, Area::new(PREVIEW.x + MARGIN, y, most.0, height));
        let at = (PREVIEW.x + MARGIN, y + height + gap);
        let texts = (&*view.note, TEXT, &*view.room);
        self.canvas.paragraph_after(at, style, NOTE, texts);
        let place = view.focus.to_string();
        let fresh = self.motion.fresh(Topic::Picture, ("", &place), OTHER);
        self.canvas.fill(PREVIEW, BAR, SOLID - seen(0.35, fresh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::colour::WHITE;

    fn view(page: PausePage) -> PauseView {
        PauseView {
            game: "Trip".to_owned(),
            lost: None,
            page,
        }
    }

    fn saves() -> PauseView {
        view(PausePage::Saves {
            saves: SavesView {
                rows: Vec::new(),
                focus: 0,
                picture: None,
                shape: 1333,
                note: String::new(),
                room: String::new(),
            },
            effect: "Load",
        })
    }

    #[test]
    fn the_saves_cover_the_game_until_the_menu_leaves() {
        let mut panel = PausePanel::new(Pace::Moving);
        let mut canvas = Canvas::default();
        let mut beside = |time, view| {
            canvas.fill(SCREEN, WHITE, SOLID);
            let now = Duration::from_millis(time);
            panel.draw((&mut canvas, &Shelf::default()), view, now);
            (canvas.pixels()[719], panel.is_there())
        };
        let menu = view(PausePage::Menu {
            rows: vec![("Resume", String::new())],
            focus: 0,
        });
        assert_eq!(beside(1000, Some(menu)), (WHITE, true));
        assert_eq!(beside(2000, Some(saves())), (BAR, true));
        assert_eq!(beside(3000, None), (WHITE, true));
        assert_eq!(beside(3200, None), (WHITE, false));
    }
}
