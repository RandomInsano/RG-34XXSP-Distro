//! The bar that shows the volume or the brightness for a moment, over everything else.

use std::time::Duration;

use super::area::{Area, SCREEN};
use super::canvas::Canvas;
use super::colour::{BAR, BAR_TEXT, CHOSEN, Opacity, SOLID, WHITE, mix, share};
use super::marks::Mark;
use super::motion::{Curve, Pace};
use super::pixel::Pixel;
use super::widgets::RADIUS;
use crate::levels::{Dial, HIGHEST, Level};

/// How long it stays after the last change.
const STAYS: Duration = Duration::from_millis(1800);
const COMES: Duration = Duration::from_millis(140);
const GOES: Duration = Duration::from_millis(180);
/// How far above its place it comes from.
const ABOVE: i32 = 10;

const PADDING: i32 = 14;
const ICON: i32 = 22;
const ICON_GAP: i32 = 12;
const BLOCK: (i32, i32) = (12, 10);
const BLOCK_GAP: i32 = 3;
const BLOCKS: i32 = HIGHEST as i32 * (BLOCK.0 + BLOCK_GAP) - BLOCK_GAP;
const WIDTH: i32 = 2 * PADDING + ICON + ICON_GAP + BLOCKS;
/// What it covers of what is below.
const BEHIND: Opacity = 224;

/// Its place on the screen.
pub const PLACE: Area = Area::new((SCREEN.w - WIDTH) / 2, 10, WIDTH, 36);

#[derive(Clone, Copy, Debug)]
struct Shown {
    level: Level,
    /// When it came, and when the level changed last.
    since: Duration,
    changed: Duration,
}

/// The bar, while it is there.
#[derive(Debug, Default)]
pub struct LevelBar {
    pace: Pace,
    shown: Option<Shown>,
}

impl LevelBar {
    /// It does not show yet.
    #[must_use]
    pub const fn new(pace: Pace) -> Self {
        Self { pace, shown: None }
    }

    /// The level was changed.
    pub fn show(&mut self, level: Level, now: Duration) {
        let before = self.shown.filter(|shown| now < shown.changed + STAYS);
        self.shown = Some(Shown {
            level,
            since: before.map_or(now, |shown| shown.since),
            changed: now,
        });
    }

    /// The level to show without any movement.
    #[must_use]
    pub fn level(&self, now: Duration) -> Option<Level> {
        let shown = self.shown.filter(|shown| now < shown.changed + STAYS);
        shown.map(|shown| shown.level)
    }

    /// When [`Self::level`] ends.
    #[must_use]
    pub fn end(&self, now: Duration) -> Option<Duration> {
        self.level(now)?;
        self.shown.map(|shown| shown.changed + STAYS)
    }

    /// When there is something else to paint: while it moves, as soon as the screen can.
    #[must_use]
    pub fn due(&self, now: Duration) -> Option<Duration> {
        let shown = self.shown?;
        let goes = shown.changed + STAYS;
        let moves = self.pace == Pace::Moving && (now < shown.since + COMES || now >= goes);
        Some(if moves { now } else { goes })
    }

    /// Paints it, if it is there. Says whether it was.
    pub fn draw(&mut self, canvas: &mut Canvas, now: Duration) -> bool {
        let Some(shown) = self.shown else {
            return false;
        };
        let part = |passed: Duration, whole: Duration| {
            (passed.as_secs_f32() / whole.as_secs_f32()).min(1.0)
        };
        let gone = now.checked_sub(shown.changed + STAYS);
        let gone = gone.map_or(0.0, |passed| part(passed, GOES));
        if gone >= 1.0 || (gone > 0.0 || self.level(now).is_none()) && self.pace == Pace::Still {
            self.shown = None;
            return false;
        }
        let come = match self.pace {
            Pace::Still => 1.0,
            Pace::Moving => Curve::Swift.at(part(now.saturating_sub(shown.since), COMES)),
        };
        let above = ((1.0 - come) * ABOVE as f32).round() as i32;
        let seen = come * (1.0 - gone) * f32::from(SOLID);
        let area = Area::new(PLACE.x, PLACE.y - above, PLACE.w, PLACE.h);
        canvas.unclip();
        if seen as Opacity == SOLID {
            canvas.level(area, shown.level);
        } else {
            let under = canvas.copy(area);
            canvas.level(area, shown.level);
            canvas.mix_back(area, &under, seen as Opacity);
        }
        true
    }
}

/// The bar by itself, row by row, for a layer above the screen's picture. The fourth byte of each pixel says how much it
/// covers. The canvas is only paper to draw on.
pub fn picture(canvas: &mut Canvas, level: Level) -> Vec<Pixel> {
    let mut on = |paper: Pixel| {
        canvas.unclip();
        canvas.fill(PLACE, paper, SOLID);
        canvas.level(PLACE, level);
        canvas.copy(PLACE)
    };
    let (on_black, on_white) = (on([0; 4]), on(WHITE));
    let pixels = on_black.into_iter().zip(on_white);
    pixels.map(|(black, white)| alone(black, white)).collect()
}

/// What a pixel is by itself, from how it looks on black and on white.
fn alone(black: Pixel, white: Pixel) -> Pixel {
    let ([blue, green, red, _], [_, on_white, ..]) = (black, white);
    let covers = SOLID - on_white.saturating_sub(green);
    if covers == 0 {
        return [0; 4];
    }
    let full = |part: u8| (u32::from(part) * 255 / u32::from(covers)).min(255) as u8;
    [full(blue), full(green), full(red), covers]
}

impl Canvas {
    fn level(&mut self, area: Area, level: Level) {
        self.faint_card(area, RADIUS, (BAR, BEHIND));
        let mark = match level {
            Level {
                dial: Dial::Light, ..
            } => Mark::Sun,
            Level {
                dial: Dial::Headphones,
                ..
            } => Mark::Headphones,
            Level { step: 0, .. } => Mark::Muted,
            Level { .. } => Mark::Speaker,
        };
        let top = area.y + (area.h - ICON) / 2;
        self.mark_of(mark, ICON, (area.x + PADDING, top), (BAR_TEXT, SOLID));
        let left = area.x + PADDING + ICON + ICON_GAP;
        let top = area.y + (area.h - BLOCK.1) / 2;
        for block in 0..HIGHEST {
            let x = left + i32::from(block) * (BLOCK.0 + BLOCK_GAP);
            let colour = if block < level.step { BAR_TEXT } else { CHOSEN };
            self.rounded(Area::new(x, top, BLOCK.0, BLOCK.1), 2, colour);
        }
    }

    /// The pixels of an area that is on the screen, row by row.
    fn copy(&mut self, area: Area) -> Vec<Pixel> {
        let mut pixels = Vec::with_capacity((area.w * area.h) as usize);
        for y in area.y..area.bottom() {
            pixels.extend_from_slice(self.row_from(area.x, y, area.w).1);
        }
        pixels
    }

    /// Lets what was there before show through again.
    fn mix_back(&mut self, area: Area, under: &[Pixel], seen: Opacity) {
        for (y, under) in (area.y..).zip(under.chunks(area.w as usize)) {
            let over = self.row_from(area.x, y, area.w).1;
            for (over, under) in over.iter_mut().zip(under) {
                *over = mix(*under, *over, share(seen));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOUD: Level = Level {
        dial: Dial::Sound,
        step: 7,
    };

    const fn at(milliseconds: u64) -> Duration {
        Duration::from_millis(milliseconds)
    }

    #[test]
    fn it_comes_stays_and_goes_without_a_trace() {
        let mut bar = LevelBar::new(Pace::Moving);
        assert_eq!((bar.due(at(0)), bar.level(at(0))), (None, None));
        bar.show(LOUD, at(1000));
        assert_eq!(bar.due(at(1000)), Some(at(1000)));
        assert_eq!(bar.due(at(1200)), Some(at(2800)));
        bar.show(LOUD, at(1200));
        assert_eq!(bar.level(at(2999)), Some(LOUD));
        assert_eq!(bar.level(at(3000)), None);
        let mut canvas = Canvas::default();
        assert!(bar.draw(&mut canvas, at(3100)));
        assert!(!bar.draw(&mut canvas, at(3180)));
        assert_eq!(bar.due(at(3180)), None);
    }

    #[test]
    fn a_layer_with_it_looks_like_the_bar_itself() {
        let (mut canvas, mut paper) = (Canvas::default(), Canvas::default());
        let under = [40, 90, 200, 0];
        canvas.pixels_mut().fill(under);
        canvas.level(PLACE, LOUD);
        let layer = picture(&mut paper, LOUD);
        assert_eq!(layer.len(), (PLACE.w * PLACE.h) as usize);
        for (seen, pixel) in canvas.copy(PLACE).into_iter().zip(layer) {
            let mixed = mix(under, pixel, share(pixel[3]));
            for (seen, mixed) in seen.iter().zip(mixed).take(3) {
                assert!(seen.abs_diff(mixed) <= 4, "{seen} {mixed}");
            }
        }
    }

    #[test]
    fn the_blocks_say_how_loud_it_is() {
        let lit = |step| {
            let mut canvas = Canvas::default();
            canvas.level(PLACE, Level { step, ..LOUD });
            let row = canvas.row_from(PLACE.x + 48, PLACE.y + 18, BLOCKS).1;
            row.iter().filter(|pixel| **pixel == BAR_TEXT).count()
        };
        assert_eq!((lit(0), lit(1), lit(10)), (0, 12, 120));
    }
}
