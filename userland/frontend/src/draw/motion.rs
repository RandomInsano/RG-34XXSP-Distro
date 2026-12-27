//! How things on the screen get from one place, or one look, to the next. A picture is painted for one moment: whoever
//! paints says where something belongs now, and learns where it is on its way there. A change on the way starts from
//! wherever it is, so nothing ever waits for a movement.

use std::collections::HashMap;
use std::time::Duration;

use super::area::Area;
use super::canvas::Canvas;
use super::colour::{BACKGROUND, DIM, INK, LIT, Opacity, SOLID, TEXT, WHITE, colour, mix, tint};
use super::pixel::Pixel;
use super::widgets::{Colours, RADIUS};
use crate::library::GameId;

const fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

/// The highlight and what scrolls with it.
pub(super) const GLIDE: (Duration, Curve) = (ms(130), Curve::Out);
/// Rows that make way for others.
pub(super) const MAKE_WAY: (Duration, Curve) = (ms(200), Curve::Swift);
/// Something that comes to a list.
const ARRIVAL: Duration = ms(240);
/// How full something is.
pub(super) const FILL: (Duration, Curve) = (ms(500), Curve::Linear);
/// A text or picture that has changed.
pub(super) const CHANGE: Duration = ms(200);
/// The name over a game's box art comes and goes.
const NAMING: (Duration, Curve) = (ms(160), Curve::Out);
/// The colour of text the highlight comes to.
const INKING: Duration = ms(90);
/// The highlight does not travel further than this, but appears where it belongs.
const FAR: (i32, i32) = (400, 290);
const FLASH: Duration = ms(600);
/// The highlight breathes: it goes this far down in this time, and back, once the buttons have rested for a while.
const EXHALED: Pixel = colour(0x74_9f_e6);
const BREATH: Duration = ms(1300);
const HELD_BREATH: Duration = ms(500);
const FLASHED: Pixel = colour(0xe3_ee_ff);
const SHAKE: Duration = ms(320);
const SHAKEN: [f32; 6] = [0.0, -7.0, 6.0, -4.0, 3.0, 0.0];
/// What moves slowly needs fewer pictures.
pub(super) const SLOW_STEP: Duration = ms(50);

/// Whether things move at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pace {
    /// Everything is where it belongs at once.
    #[default]
    Still,
    /// Things move.
    Moving,
}

/// How a movement speeds up and slows down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Curve {
    Linear,
    /// Starts slowly: for what goes.
    In,
    /// Starts and ends slowly.
    Both,
    /// Ends slowly.
    Out,
    /// Starts fast and ends slowly: for what comes.
    Swift,
}

impl Curve {
    /// How far a movement is after this part of its time.
    pub(super) fn at(self, time: f32) -> f32 {
        match self {
            Self::Linear => time,
            Self::In => bezier((0.42, 0.0), (1.0, 1.0), time),
            Self::Both => bezier((0.42, 0.0), (0.58, 1.0), time),
            Self::Out => 1.0 - (1.0 - time).powi(3),
            Self::Swift => bezier((0.2, 0.7), (0.2, 1.0), time),
        }
    }
}

/// The curve that starts at 0, 0 and ends at 1, 1, pulled towards two points: its height at `x`.
fn bezier(first: (f32, f32), second: (f32, f32), x: f32) -> f32 {
    let at = |far: f32, first: f32, second: f32| {
        let rest = 1.0 - far;
        3.0 * rest * far * (rest * first + far * second) + far.powi(3)
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..12 {
        let middle = (low + high) / 2.0;
        if at(middle, first.0, second.0) < x {
            low = middle;
        } else {
            high = middle;
        }
    }
    if x >= 1.0 {
        1.0
    } else {
        at(low, first.1, second.1)
    }
}

/// Something with a place, or a size.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Track {
    /// The highlight.
    Highlight,
    /// A list that moves up and down, the recent games, the consoles, and the letters.
    Down,
    Right,
    Consoles,
    Letters,
    /// The top of what can be done with a game.
    Actions,
    /// A row that is not always at the same place, by its label, and how many above it have the same.
    Row(String, usize),
    /// How much of a panel is on the screen.
    Panel,
    /// The cursor behind a text.
    Caret,
    /// How full a bar is.
    Bar,
    Unpacked(GameId),
    /// How much of a game's name lies over its box art.
    Name(Part, GameId),
}

/// Something that changes at once, and shows that.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Topic {
    Aside,
    /// The signal in the bar at the bottom.
    Signal,
    Label(usize),
    Value(usize),
    Letter,
    Tab,
    Picture,
    Notes,
    Query,
    Problem,
    Progress,
    Ready,
    Copy,
    About,
    Networks,
    /// A signal that sweeps while something goes on.
    Fan(usize),
    Layer,
}

/// The part of a screen with the highlight. It only travels within one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Part {
    Rows,
    Recent,
    Consoles,
    Letters,
    Games,
    Keys,
    Found,
}

/// Whether a game has the highlight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lit {
    Here,
    Elsewhere,
}

impl Lit {
    pub(super) fn at(place: usize, focus: Option<usize>) -> Self {
        if focus == Some(place) {
            Self::Here
        } else {
            Self::Elsewhere
        }
    }
}

type Spot = [i32; 4];

#[derive(Clone, Copy, Debug)]
struct Run {
    from: Spot,
    to: Spot,
    start: Duration,
    pace: (Duration, Curve),
}

/// How much of `length` has passed, from 0 to 1.
fn part_of(length: Duration, passed: Duration) -> f32 {
    (passed.as_secs_f32() / length.as_secs_f32()).min(1.0)
}

fn between(from: i32, to: i32, far: f32) -> i32 {
    from + ((to - from) as f32 * far).round() as i32
}

impl Run {
    fn moves(&self, now: Duration) -> bool {
        self.from != self.to && now < self.start + self.pace.0
    }

    fn at(&self, now: Duration) -> Spot {
        let time = part_of(self.pace.0, now.saturating_sub(self.start));
        let far = self.pace.1.at(time);
        let mut spot = self.to;
        for (place, from) in spot.iter_mut().zip(self.from) {
            *place = between(from, *place, far);
        }
        spot
    }
}

#[derive(Clone, Debug)]
struct Change {
    context: String,
    value: String,
    before: String,
    since: Option<Duration>,
}

/// Where the highlight is, and where it was.
#[derive(Clone, Copy, Debug)]
struct Chosen {
    part: Part,
    place: usize,
    before: Option<usize>,
    since: Option<Duration>,
    /// It fades in where it is, from then on and for so long.
    fade: Option<(Duration, Duration)>,
}

/// Everything that is on its way.
#[derive(Debug, Default)]
pub struct Motion {
    pace: Pace,
    now: Duration,
    /// When to paint again.
    due: Option<Duration>,
    runs: HashMap<Track, Run>,
    /// When something came to a list that was there already.
    arrivals: HashMap<Track, Duration>,
    changes: HashMap<Topic, Change>,
    chosen: Option<Chosen>,
    flash: Option<Duration>,
    /// The last press of a button.
    touched: Duration,
    /// Another highlight, over this one, breathes instead.
    is_below: bool,
}

impl Motion {
    /// Nothing is on its way yet.
    #[must_use]
    pub fn new(pace: Pace) -> Self {
        Self {
            pace,
            ..Self::default()
        }
    }

    /// Starts a new picture, for this moment.
    pub fn begin(&mut self, now: Duration) {
        self.now = now;
        self.due = None;
        self.is_below = false;
    }

    /// A button was pressed: the highlight holds its breath.
    pub const fn touch(&mut self, now: Duration) {
        self.touched = now;
    }

    /// In this picture, the buttons act on something over all of this.
    pub(super) const fn hold_still(&mut self) {
        self.is_below = true;
    }

    /// When to paint the next picture, if anything moves.
    #[must_use]
    pub const fn due(&self) -> Option<Duration> {
        self.due
    }

    /// Another screen: nothing of the one before goes on.
    pub(super) fn forget(&mut self) {
        self.runs.clear();
        self.arrivals.clear();
        self.changes.clear();
        (self.chosen, self.flash) = (None, None);
    }

    /// Whether things move from now on. Gives how it was before.
    pub(super) const fn set_pace(&mut self, pace: Pace) -> Pace {
        std::mem::replace(&mut self.pace, pace)
    }

    pub(super) fn moves(&self) -> bool {
        self.pace == Pace::Moving
    }

    pub(super) const fn now(&self) -> Duration {
        self.now
    }

    /// Asks to be painted again after this long.
    pub(super) fn wake(&mut self, after: Duration) {
        let at = self.now + after;
        self.due = Some(self.due.map_or(at, |due| due.min(at)));
    }

    /// How far something is that began then, from 0 to 1.
    pub(super) fn since(&mut self, start: Duration, length: Duration) -> f32 {
        let passed = self.now.saturating_sub(start);
        if !self.moves() || passed >= length {
            return 1.0;
        }
        self.wake(Duration::ZERO);
        part_of(length, passed)
    }

    /// Where something is on its way to `to`. What was not there before is there at once.
    pub(super) fn glide(&mut self, track: Track, to: Spot, pace: (Duration, Curve)) -> Spot {
        if !self.moves() {
            return to;
        }
        let (now, start) = (self.now, self.now);
        let run = self.runs.entry(track).or_insert(Run {
            from: to,
            to,
            start,
            pace,
        });
        if run.to != to {
            *run = Run {
                from: run.at(now),
                to,
                start,
                pace,
            };
        }
        let run = *run;
        if run.moves(now) {
            let is_slow = pace.1 == Curve::Linear;
            self.wake(if is_slow { SLOW_STEP } else { Duration::ZERO });
        }
        run.at(now)
    }

    /// Whether anything like this was painted before.
    pub(super) fn knows(&self, is_like_this: impl Fn(&Track) -> bool) -> bool {
        self.runs.keys().any(is_like_this)
    }

    /// Something comes to a list now. It has to be told before its place is.
    pub(super) fn arrive(&mut self, track: &Track) {
        if self.moves() && !self.runs.contains_key(track) {
            self.arrivals.insert(track.clone(), self.now);
        }
    }

    /// How far something is that came to a list, from 0 to 1.
    pub(super) fn arrived(&mut self, track: &Track) -> f32 {
        let since = self.arrivals.get(track).copied();
        since.map_or(1.0, |since| Curve::Swift.at(self.since(since, ARRIVAL)))
    }

    /// The same for one number.
    pub(super) fn slide(&mut self, track: Track, to: i32, pace: (Duration, Curve)) -> i32 {
        let [at, ..] = self.glide(track, [to, 0, 0, 0], pace);
        at
    }

    /// How much of a game's name lies over its box art: nothing once the game has the highlight.
    pub(super) fn name(&mut self, part: Part, game: &GameId, highlight: Lit) -> Opacity {
        let goal = match highlight {
            Lit::Here => 0,
            Lit::Elsewhere => SOLID,
        };
        if !self.moves() {
            return goal;
        }
        let track = Track::Name(part, game.clone());
        if !self.runs.contains_key(&track) {
            if goal == SOLID {
                return SOLID;
            }
            // On a screen that has just opened, it is gone from the start.
            if self.chosen.is_some() {
                self.slide(track.clone(), SOLID.into(), NAMING);
            }
        }
        let seen = self.slide(track.clone(), goal.into(), NAMING) as Opacity;
        if (goal, seen) == (SOLID, SOLID) {
            // Lists are long: only what moves is remembered.
            self.runs.remove(&track);
        }
        seen
    }

    /// How long ago something changed, as a part of `length`: 1 if it did not. A new context is no change.
    pub(super) fn fresh(
        &mut self,
        topic: Topic,
        (context, value): (&str, &str),
        length: Duration,
    ) -> f32 {
        if !self.moves() {
            return 1.0;
        }
        let now = self.now;
        let change = self.changes.entry(topic).or_insert_with(|| Change {
            context: context.to_owned(),
            value: value.to_owned(),
            before: value.to_owned(),
            since: None,
        });
        if change.context != context {
            (change.context, change.since) = (context.to_owned(), None);
            change.value = value.to_owned();
        } else if change.value != value {
            change.before = std::mem::replace(&mut change.value, value.to_owned());
            change.since = Some(now);
        }
        let since = change.since;
        since.map_or(1.0, |since| self.since(since, length))
    }

    /// What it was before it changed.
    pub(super) fn before(&self, topic: Topic) -> &str {
        self.changes.get(&topic).map_or("", |change| &change.before)
    }

    /// Texts that change fade over to the new one. Numbers that count do not.
    pub(super) fn words(&mut self, topic: Topic, (context, value): (&str, &str)) -> f32 {
        let is_word = |letter: &char| !letter.is_ascii_digit() && !".,:%".contains(*letter);
        let words: String = value.chars().filter(is_word).collect();
        self.fresh(topic, (context, &words), CHANGE)
    }

    /// Something went well: the highlight brightens once.
    pub(super) const fn flash(&mut self) {
        self.flash = Some(self.now);
    }

    /// Something failed: how far to the side things are, this part of a while after that.
    pub(super) fn shake(&mut self, since: Duration) -> i32 {
        let time = self.since(since, SHAKE) * (SHAKEN.len() - 1) as f32;
        let step = SHAKEN.windows(2).nth(time as usize);
        let Some([from, to]) = step else { return 0 };
        (from + (to - from) * time.fract()).round() as i32
    }

    /// When something changed last, if it did.
    pub(super) fn changed(&self, topic: Topic) -> Option<Duration> {
        self.changes.get(&topic)?.since
    }

    /// The frame around a tile waits, then fades in.
    pub(super) fn hold_ring(&mut self, until: Duration) {
        let chosen = self.chosen.as_mut();
        let is_ring = |chosen: &&mut Chosen| [Part::Recent, Part::Games].contains(&chosen.part);
        if let Some(chosen) = chosen.filter(is_ring) {
            chosen.fade = Some((until, ms(100)));
        }
    }

    /// Item `place` of a part has the highlight. Its area may count from anywhere, as long as that stays the same.
    pub(super) fn highlight(&mut self, (part, place): (Part, usize), area: Area) -> Highlight {
        let to = [area.x, area.y, area.w, area.h];
        let last = self.chosen.filter(|_| self.moves());
        let chosen = match last {
            Some(last) if (last.part, last.place) == (part, place) => last,
            Some(last) => self.choose((part, place), last, to),
            None => Chosen {
                part,
                place,
                before: None,
                since: None,
                fade: None,
            },
        };
        self.chosen = Some(chosen);
        let [x, y, w, h] = self.glide(Track::Highlight, to, GLIDE);
        let ink = chosen.since.map_or(1.0, |since| self.since(since, INKING));
        let shown = chosen
            .fade
            .map_or(1.0, |(start, length)| self.since(start, length));
        Highlight {
            place: Some(place),
            before: chosen.before,
            area: Area::new(x, y, w, h),
            ink: (ink * 256.0) as u32,
            opacity: (shown * 255.0) as Opacity,
            colour: self.highlight_colour(),
            rests: [x, y, w, h] == to && shown >= 1.0,
        }
    }

    fn choose(&mut self, (part, place): (Part, usize), last: Chosen, to: Spot) -> Chosen {
        let (now, is_same) = (self.now, last.part == part);
        let from = self
            .runs
            .get(&Track::Highlight)
            .map_or(to, |run| run.at(now));
        let is_far = (from[0] - to[0]).abs() > FAR.0 || (from[1] - to[1]).abs() > FAR.1;
        let appears = !is_same || is_far;
        if appears {
            self.runs.remove(&Track::Highlight);
        }
        Chosen {
            part,
            place,
            before: is_same.then_some(last.place),
            since: Some(now),
            fade: appears.then_some((now, GLIDE.0)),
        }
    }

    fn highlight_colour(&mut self) -> Pixel {
        let lit = self.breath();
        let Some(start) = self.flash else { return lit };
        let time = self.since(start, FLASH);
        let bright = if time < 0.3 {
            time / 0.3
        } else {
            (1.0 - time) / 0.7
        };
        mix(lit, FLASHED, (bright * 256.0) as u32)
    }

    /// A still picture never looks stuck: the highlight's colour goes down and up, slowly.
    fn breath(&mut self) -> Pixel {
        if !self.moves() || self.is_below {
            return LIT;
        }
        let start = self.touched + HELD_BREATH;
        let Some(passed) = self.now.checked_sub(start) else {
            self.wake(start - self.now);
            return LIT;
        };
        self.wake(SLOW_STEP);
        let breaths = passed.as_secs_f32() / BREATH.as_secs_f32();
        let far = 1.0 - (breaths % 2.0 - 1.0).abs();
        mix(LIT, EXHALED, (Curve::Both.at(far) * 256.0) as u32)
    }
}

/// The highlight on its way.
#[derive(Clone, Copy, Debug)]
pub(super) struct Highlight {
    place: Option<usize>,
    before: Option<usize>,
    pub(super) area: Area,
    /// How far the text below it has changed colour, of 256.
    ink: u32,
    opacity: Opacity,
    pub(super) colour: Pixel,
    /// It is where it belongs, so nothing can be seen of what is below.
    rests: bool,
}

impl Highlight {
    /// Nothing here has it.
    pub(super) const NONE: Self = Self {
        place: None,
        before: None,
        area: Area::new(0, 0, 0, 0),
        ink: 256,
        opacity: 0,
        colour: LIT,
        rests: true,
    };

    /// The same, counted from another place.
    pub(super) const fn moved(self, x: i32, y: i32) -> Self {
        let area = Area::new(self.area.x + x, self.area.y + y, self.area.w, self.area.h);
        Self { area, ..self }
    }

    pub(super) fn is_at(&self, place: usize) -> bool {
        self.place == Some(place)
    }

    /// Whether it covers all of an item, so that its card need not be drawn.
    pub(super) fn covers(&self, place: usize) -> bool {
        self.rests && self.is_at(place)
    }

    /// The colour of something on item `place` that is `plain` without the highlight.
    pub(super) fn ink(&self, place: usize, plain: Pixel) -> Pixel {
        if self.is_at(place) {
            mix(plain, INK, self.ink)
        } else if self.before == Some(place) {
            mix(INK, plain, self.ink)
        } else {
            plain
        }
    }

    /// The usual colours of item `place`.
    pub(super) fn colours(&self, place: usize) -> Colours {
        Colours {
            card: if self.is_at(place) {
                self.colour
            } else {
                BACKGROUND
            },
            text: self.ink(place, TEXT),
            dim: self.ink(place, DIM),
        }
    }

    pub(super) fn draw(&self, canvas: &mut Canvas, radius: i32) {
        if self.opacity > 0 {
            canvas.faint_card(self.area, radius, (self.colour, self.opacity));
        }
    }

    /// Draws it as a frame around its area.
    pub(super) fn draw_ring(&self, canvas: &mut Canvas, thickness: i32) {
        if self.opacity > 0 {
            let colours = (self.colour, self.opacity);
            canvas.faint_ring(
                self.area.grown(thickness),
                RADIUS + thickness,
                thickness,
                colours,
            );
        }
    }

    /// Draws the cards of items, and then the highlight. An item may have no card.
    pub(super) fn draw_with(
        &self,
        canvas: &mut Canvas,
        items: impl Iterator<Item = (usize, Area)>,
        card: impl Fn(usize) -> Option<Pixel>,
    ) {
        for (place, area) in items {
            if let Some(card) = card(place).filter(|_| !self.covers(place)) {
                canvas.rounded(area, RADIUS, card);
            }
        }
        self.draw(canvas, RADIUS);
    }
}

/// How much can be seen of something that is `far` on its way, when it starts from `least`.
pub(super) fn seen(least: f32, far: f32) -> Opacity {
    ((least + (1.0 - least) * far) * 255.0) as Opacity
}

/// White that fades to this colour, after a key was pressed.
pub(super) fn pressed(to: Pixel, far: f32) -> Pixel {
    tint(WHITE, to, Curve::Out.at(far))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_goes_and_comes_back_with_the_highlight() {
        let mut motion = Motion::new(Pace::Moving);
        let (one, other) = (GameId::new("nes/One"), GameId::new("nes/Other"));
        let mut paint = |at: u64, lit: &GameId| {
            motion.begin(ms(at));
            let mut name = |game: &GameId| {
                let place = usize::from(game != lit);
                motion.name(Part::Games, game, Lit::at(place, Some(0)))
            };
            let names = (name(&one), name(&other));
            motion.highlight((Part::Games, 0), Area::new(0, 0, 9, 9));
            (names, motion.due(), motion.runs.len())
        };
        // Gone at once on a new screen.
        assert_eq!(paint(0, &one).0, (0, SOLID));
        assert_eq!(paint(1000, &other).0, (0, SOLID));
        let ((first, second), due, _) = paint(1080, &other);
        assert!((1..SOLID).contains(&first) && (1..SOLID).contains(&second));
        assert!(due.is_some());
        let (names, _, kept) = paint(2000, &other);
        assert_eq!(names, (SOLID, 0));
        // The highlight and the one name that is gone.
        assert_eq!(kept, 2);
    }

    fn moving() -> Motion {
        let mut motion = Motion::new(Pace::Moving);
        motion.begin(ms(1000));
        motion
    }

    #[test]
    fn a_movement_that_changes_its_mind_starts_from_where_it_is() {
        let mut motion = moving();
        let mut at = |time, to| {
            motion.begin(ms(time));
            (motion.slide(Track::Down, to, GLIDE), motion.due())
        };
        assert_eq!(at(1000, 0), (0, None));
        assert_eq!(at(2000, 100), (0, Some(ms(2000))));
        let (half, _) = at(2065, 100);
        assert!((80..95).contains(&half), "{half}");
        assert_eq!(at(2065, 0).0, half);
        assert!(at(2100, 0).0 < half);
        assert_eq!(at(2195, 0), (0, None));
    }

    #[test]
    fn nothing_moves_when_it_should_not() {
        let mut motion = Motion::new(Pace::Still);
        for place in [0, 5] {
            motion.begin(ms(10));
            assert_eq!(motion.slide(Track::Down, place, GLIDE), place);
            let area = Area::new(0, place, 10, 10);
            let highlight = motion.highlight((Part::Rows, 0), area);
            assert!(highlight.covers(0) && highlight.area == area);
            let value = place.to_string();
            let fresh = motion.fresh(Topic::Aside, ("", &value), CHANGE);
            assert!(fresh >= 1.0 && motion.due().is_none());
        }
    }

    #[test]
    fn the_highlight_travels_a_short_way_and_appears_after_a_long_one() {
        let mut motion = moving();
        let mut at = |time, place: (Part, usize), y| {
            motion.begin(ms(time));
            motion.highlight(place, Area::new(20, y, 100, 48))
        };
        at(1000, (Part::Rows, 0), 0);
        let near = at(2000, (Part::Rows, 1), 54);
        assert_eq!((near.area.y, near.opacity, near.covers(1)), (0, 255, false));
        assert_eq!(near.ink(1, TEXT), TEXT);
        assert_eq!(near.ink(0, TEXT), INK);
        assert!(at(2130, (Part::Rows, 1), 54).covers(1));
        let far = at(3000, (Part::Rows, 9), 400);
        assert_eq!((far.area.y, far.opacity), (400, 0));
        let other = at(4000, (Part::Recent, 0), 380);
        assert_eq!((other.area.y, other.opacity), (380, 0));
    }

    #[test]
    fn a_change_shows_only_in_the_same_context_and_not_for_numbers() {
        let mut motion = moving();
        assert!(motion.words(Topic::Value(1), ("Region", "USA")) >= 1.0);
        assert!(motion.words(Topic::Value(1), ("Region", "Europe")) <= 0.0);
        assert_eq!(motion.before(Topic::Value(1)), "USA");
        assert!(motion.words(Topic::Value(1), ("Other", "12%")) >= 1.0);
        assert!(motion.words(Topic::Value(1), ("Other", "13%")) >= 1.0);
    }

    #[test]
    fn curves_start_and_end_where_they_should() {
        for curve in [
            Curve::Linear,
            Curve::In,
            Curve::Both,
            Curve::Out,
            Curve::Swift,
        ] {
            assert!(curve.at(0.0).abs() < 0.01 && (curve.at(1.0) - 1.0).abs() < 0.001);
        }
        assert!(Curve::In.at(0.3) < 0.3 && Curve::Swift.at(0.3) > 0.6);
    }

    #[test]
    fn the_highlight_breathes_once_the_buttons_rest() {
        let mut motion = moving();
        motion.touch(ms(1000));
        let mut at = |time| {
            motion.begin(ms(time));
            let highlight = motion.highlight((Part::Rows, 0), Area::new(0, 0, 9, 9));
            (highlight.colour, motion.due())
        };
        assert_eq!(at(1000), (LIT, Some(ms(1500))));
        assert_eq!(at(1500), (LIT, Some(ms(1550))));
        assert_eq!(at(2800).0, EXHALED);
        assert_eq!(at(4100).0, LIT);
        assert_eq!(at(5400).0, EXHALED);
        motion.touch(ms(5450));
        motion.begin(ms(5450));
        assert_eq!(motion.highlight_colour(), LIT);
        motion.begin(ms(9000));
        motion.hold_still();
        assert_eq!((motion.highlight_colour(), motion.due()), (LIT, None));
    }

    #[test]
    fn a_shake_goes_both_ways_and_ends() {
        let mut motion = moving();
        let mut at = |time| {
            motion.begin(ms(time));
            motion.shake(ms(1000))
        };
        assert_eq!((at(1000), at(1064), at(1128), at(1400)), (0, -7, 6, 0));
    }
}
