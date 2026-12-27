//! Items below each other that move so that the chosen one can be seen.

use super::super::area::Area;
use super::super::canvas::Canvas;
use super::super::motion::{GLIDE, Highlight, MAKE_WAY, Part, Track};
use super::super::widgets::Follow;
use super::Tools;

/// How much of the next item can be seen.
const PEEK: i32 = 36;
/// The focus is drawn a little outside its item.
pub(super) const EDGE: i32 = 4;
/// How far below its place an item comes from.
const BELOW: f32 = 14.0;

/// Where the items of a list are.
pub(super) struct List {
    view: Area,
    scroll: i32,
    height: i32,
    items: Vec<Area>,
}

impl Tools<'_> {
    /// Places items with these heights, each with a space above it, on their way to where the one with the focus can
    /// be seen.
    pub(super) fn list(
        &mut self,
        view: Area,
        sizes: impl Iterator<Item = (i32, i32)>,
        focus: usize,
    ) -> List {
        let mut list = List::new(view, sizes, focus, &mut self.scroll.down);
        list.scroll = self.motion.slide(Track::Down, list.scroll, GLIDE);
        list
    }

    /// The highlight on one of the first `count` items of the list. After those come notes.
    pub(super) fn highlight(
        &mut self,
        part: Part,
        (list, count): (&List, usize),
        focus: usize,
    ) -> Highlight {
        let Some(item) = list.items.get(focus).filter(|_| focus < count) else {
            return Highlight::NONE;
        };
        let highlight = self.motion.highlight((part, focus), *item);
        highlight.moved(0, list.view.y - list.scroll)
    }
}

impl List {
    /// Items that have a name make way when others come or go. Says how far each is that has just come, from 0 to 1.
    pub(super) fn make_way<'a>(
        &mut self,
        tools: &mut Tools<'_>,
        names: impl Iterator<Item = &'a str>,
    ) -> Vec<f32> {
        let is_old = tools.motion.knows(|track| matches!(track, Track::Row(..)));
        let mut before = std::collections::HashMap::new();
        let mut arrived = Vec::new();
        for (item, name) in self.items.iter_mut().zip(names) {
            let same = before.entry(name).or_insert(0_usize);
            let track = Track::Row(name.to_owned(), *same);
            *same += 1;
            if is_old {
                tools.motion.arrive(&track);
            }
            let far = tools.motion.arrived(&track);
            arrived.push(far);
            let below = (BELOW * (1.0 - far)).round() as i32;
            item.y = tools.motion.slide(track, item.y, MAKE_WAY) + below;
        }
        arrived
    }

    /// Places items with these heights, each with a space above it, so that the one with the focus can be seen.
    fn new(
        view: Area,
        sizes: impl Iterator<Item = (i32, i32)>,
        focus: usize,
        scroll: &mut i32,
    ) -> Self {
        let mut y = EDGE;
        let items = sizes.map(|(space, height)| {
            let top = y + space;
            y = top + height;
            Area::new(view.x, top, view.w, height)
        });
        let items: Vec<_> = items.collect();
        let height = y + EDGE;
        let follow = Follow {
            view: view.h,
            length: height,
            peek: (PEEK, PEEK),
        };
        if let Some(item) = items.get(focus) {
            let is_last = focus + 1 == items.len();
            // The first item goes with what is above it, such as a heading.
            let start = if focus == 0 { 0 } else { item.y };
            let end = if is_last { height } else { item.bottom() };
            *scroll = follow.to(*scroll, (start, end));
        }
        Self {
            view,
            scroll: *scroll,
            height,
            items,
        }
    }

    /// Where the items are on the screen, for those that can be seen.
    pub(super) fn seen(&self) -> impl Iterator<Item = (usize, Area)> {
        let view = self.view.grown(PEEK);
        let items = self.items.iter().enumerate();
        items.filter_map(move |(place, item)| {
            let y = self.view.y + item.y - self.scroll;
            let area = Area::new(item.x, y, item.w, item.h);
            (area.overlap(view).h > 0).then_some((place, area))
        })
    }

    /// The same list, this far to the right.
    pub(super) fn moved(mut self, right: i32) -> Self {
        self.view.x += right;
        self.items.iter_mut().for_each(|item| item.x += right);
        self
    }

    /// Shows that the list goes on. Comes after its items.
    pub(super) fn fade(&self, canvas: &mut Canvas) {
        let view = self.view.grown(EDGE);
        let area = Area::new(view.x, self.view.y, view.w, self.view.h);
        canvas.fade_edges(area, self.scroll, self.height);
    }
}
