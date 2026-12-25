//! From one screen to the next: the old one fades out and moves aside while the new one comes in. A game's box art
//! travels between its tile and its page. Only the finished pictures are mixed, so that this takes no longer than
//! painting does.

use std::time::Duration;

use super::super::area::{Area, SCREEN};
use super::super::canvas::Canvas;
use super::super::colour::{BACKGROUND, SOLID, mix};
use super::super::motion::{Curve, Motion};
use super::super::pixel::Pixel;
use super::tile::{RING, SIDE};
use super::{HEADER_HEIGHT, MAIN};
use crate::draw::SCREEN_WIDTH;
use crate::menu::view::{Body, Side, Tile, View};

/// How far the screens move.
const ASIDE: i32 = 28;
const GOES: Duration = Duration::from_millis(120);
const COMES: Duration = Duration::from_millis(200);
const FLIGHT: Duration = Duration::from_millis(240);
/// From a game back to the menus.
const APPEARS: Duration = Duration::from_millis(240);

/// Which screen it is: how far in, and what kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Name {
    depth: usize,
    title: String,
    is_search: bool,
}

impl Name {
    pub(super) fn of(view: &View) -> Self {
        // The title of the home screen depends on whether there are recent games.
        let is_home = matches!(view.body, Body::Home(_));
        Self {
            depth: view.depth,
            title: if is_home {
                String::new()
            } else {
                view.header.title.clone()
            },
            is_search: matches!(view.body, Body::Search(_)),
        }
    }

    /// How far to the right the next screen comes from.
    fn way_to(&self, next: &Self, side: Side) -> i32 {
        if self.is_search || next.is_search {
            return 0;
        }
        match (next.depth.cmp(&self.depth), side) {
            (std::cmp::Ordering::Less, _) | (std::cmp::Ordering::Equal, Side::Left) => -ASIDE,
            (std::cmp::Ordering::Greater, _) | (std::cmp::Ordering::Equal, Side::Right) => ASIDE,
        }
    }
}

/// A tile, and where it is.
pub(super) type Placed = (Tile, (i32, i32));

/// A screen that is leaving.
pub(super) struct Turn {
    old: Vec<Pixel>,
    since: Duration,
    way: i32,
    has_other_title: bool,
    /// It was no screen of the menus, so all of the picture fades over.
    is_plain: bool,
    /// Where the box art starts.
    cover: Option<Placed>,
    /// The box art was taken out of the old picture.
    is_lifted: bool,
}

impl std::fmt::Debug for Turn {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut turn = formatter.debug_struct("Turn");
        turn.field("since", &self.since).finish_non_exhaustive()
    }
}

fn hide(canvas: &mut Canvas, (x, y): (i32, i32)) {
    canvas.clip(MAIN);
    let area = Area::new(x, y, SIDE, SIDE).grown(RING);
    canvas.fill(area, BACKGROUND, SOLID);
    canvas.unclip();
}

impl Turn {
    /// Leaves what is on the canvas. `cover` is the box art the buttons acted on.
    pub(super) fn leave(
        canvas: &mut Canvas,
        (old, next): (&Name, &Name),
        side: Side,
        cover: Option<Placed>,
        now: Duration,
    ) -> Self {
        Self {
            old: canvas.pixels().to_vec(),
            since: now,
            way: old.way_to(next, side),
            has_other_title: old.title != next.title,
            is_plain: false,
            cover,
            is_lifted: false,
        }
    }

    /// Comes from a black screen.
    pub(super) fn appear(now: Duration) -> Self {
        Self {
            old: vec![[0; 4]; (SCREEN.w * SCREEN.h) as usize],
            since: now,
            way: 0,
            has_other_title: false,
            is_plain: true,
            cover: None,
            is_lifted: false,
        }
    }

    /// Mixes the new screen on the canvas with the old one. Gives where the box art is on its way, if it travels.
    pub(super) fn mix(
        &mut self,
        canvas: &mut Canvas,
        motion: &mut Motion,
        new: Option<&Placed>,
    ) -> Option<Placed> {
        if self.is_plain {
            let far = motion.since(self.since, APPEARS);
            let there = Layer { x: 0, share: 256 };
            let share = (far * 256.0) as u32;
            blend(canvas, &self.old, SCREEN, (there, Layer { x: 0, share }));
            return None;
        }
        let flight = self.cover.clone().zip(new.cloned());
        let flight = flight.filter(|(old, new)| old.0.game == new.0.game);
        if let Some((_, (_, at))) = &flight {
            hide(canvas, *at);
        }
        let gone = Curve::In.at(motion.since(self.since, GOES));
        let come = Curve::Swift.at(motion.since(self.since, COMES));
        let old = Layer {
            x: (-gone * self.way as f32).round() as i32,
            share: ((1.0 - gone) * 256.0) as u32,
        };
        let new = Layer {
            x: ((1.0 - come) * self.way as f32).round() as i32,
            share: (come * 256.0) as u32,
        };
        blend(canvas, &self.old, MAIN, (old, new));
        if self.has_other_title {
            let header = Area::new(0, 0, SCREEN.w, HEADER_HEIGHT);
            blend(canvas, &self.old, header, (Layer { x: 0, ..old }, new));
        }
        let ((_, from), (tile, to)) = flight?;
        Some((tile, self.on_way(motion, from, to)))
    }

    /// Where the box art is by now.
    fn on_way(&self, motion: &mut Motion, from: (i32, i32), to: (i32, i32)) -> (i32, i32) {
        let far = Curve::Swift.at(motion.since(self.since, FLIGHT));
        let on_way = |from: i32, to: i32| from + ((to - from) as f32 * far).round() as i32;
        (on_way(from.0, to.0), on_way(from.1, to.1))
    }

    /// Takes the box art out of the old picture if it is going to travel, and says until when.
    pub(super) fn lift(&mut self, new: Option<&Placed>) -> Option<Duration> {
        let (tile, at) = self.cover.as_ref().filter(|_| !self.is_lifted)?;
        self.is_lifted = true;
        if new?.0.game != tile.game {
            self.cover = None;
            return None;
        }
        let area = Area::new(at.0, at.1, SIDE, SIDE).grown(RING).overlap(MAIN);
        for y in area.y..area.bottom() {
            let start = y as usize * SCREEN_WIDTH + area.x as usize;
            let row = self.old.get_mut(start..start + area.w as usize);
            row.unwrap_or_default().fill(BACKGROUND);
        }
        Some(self.since + FLIGHT)
    }

    pub(super) fn is_over(&self, now: Duration) -> bool {
        now >= self.since + FLIGHT.max(APPEARS)
    }
}

/// One of the two pictures: how far to the right it is, and how much of it can be seen, of 256.
#[derive(Clone, Copy, Debug)]
struct Layer {
    x: i32,
    share: u32,
}

impl Layer {
    /// Copies a row of the picture to where it is now.
    fn place(self, row: &[Pixel], moved: &mut [Pixel; SCREEN_WIDTH]) {
        let by = (self.x.unsigned_abs() as usize).min(SCREEN_WIDTH);
        let rest = SCREEN_WIDTH - by;
        let (from, to) = if self.x < 0 { (by, 0) } else { (0, by) };
        moved.fill(BACKGROUND);
        if let (Some(to), Some(from)) = (moved.get_mut(to..to + rest), row.get(from..from + rest)) {
            to.copy_from_slice(from);
        }
    }
}

/// Mixes an area of an old picture with what is on the canvas, over the background.
fn blend(canvas: &mut Canvas, old: &[Pixel], area: Area, (gone, come): (Layer, Layer)) {
    let rows = area.y as usize * SCREEN_WIDTH..area.bottom() as usize * SCREEN_WIDTH;
    let new = canvas
        .pixels_mut()
        .get_mut(rows.clone())
        .unwrap_or_default();
    let old = old.get(rows).unwrap_or_default();
    let (mut under, mut over) = ([BACKGROUND; SCREEN_WIDTH], [BACKGROUND; SCREEN_WIDTH]);
    for (new, old) in new
        .as_chunks_mut::<SCREEN_WIDTH>()
        .0
        .iter_mut()
        .zip(old.as_chunks::<SCREEN_WIDTH>().0)
    {
        come.place(new, &mut over);
        if gone.share == 0 {
            for (new, over) in new.iter_mut().zip(&over) {
                *new = mix(BACKGROUND, *over, come.share);
            }
            continue;
        }
        gone.place(old, &mut under);
        for ((new, under), over) in new.iter_mut().zip(&under).zip(&over) {
            *new = mix(mix(BACKGROUND, *under, gone.share), *over, come.share);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::colour::{WHITE, colour};

    #[test]
    fn a_screen_moves_and_fades_as_a_whole() {
        let mut canvas = Canvas::default();
        canvas.fill(SCREEN, WHITE, SOLID);
        let old = vec![colour(0xff_00_00); SCREEN_WIDTH * 480];
        let area = Area::new(0, 100, 720, 10);
        let layers = |gone, come| {
            (
                Layer {
                    x: -20,
                    share: gone,
                },
                Layer { x: 20, share: come },
            )
        };
        blend(&mut canvas, &old, area, layers(256, 0));
        let row = &canvas.pixels()[100 * SCREEN_WIDTH..101 * SCREEN_WIDTH];
        assert_eq!((row[0], row[699], row[700]), (old[0], old[0], BACKGROUND));
        canvas.fill(SCREEN, WHITE, SOLID);
        blend(&mut canvas, &old, area, layers(0, 256));
        let row = &canvas.pixels()[109 * SCREEN_WIDTH..110 * SCREEN_WIDTH];
        assert_eq!((row[19], row[20], row[719]), (BACKGROUND, WHITE, WHITE));
        assert_eq!(canvas.pixels()[110 * SCREEN_WIDTH], WHITE);
    }

    #[test]
    fn going_back_comes_from_the_left_and_search_does_not_move() {
        let name = |depth, is_search| Name {
            depth,
            title: String::new(),
            is_search,
        };
        let (home, console) = (name(1, false), name(2, false));
        assert_eq!(home.way_to(&console, Side::Left), ASIDE);
        assert_eq!(console.way_to(&home, Side::Right), -ASIDE);
        assert_eq!(console.way_to(&console, Side::Left), -ASIDE);
        assert_eq!(home.way_to(&name(2, true), Side::Right), 0);
    }
}
