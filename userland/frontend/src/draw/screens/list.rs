//! Items below each other that move so that the chosen one can be seen.

use super::super::area::Area;
use super::super::canvas::Canvas;
use super::super::widgets::Follow;

/// How much of the next item can be seen.
const PEEK: i32 = 36;
/// The focus is drawn a little outside its item.
const EDGE: i32 = 4;

/// Where the items of a list are.
pub(super) struct List {
    view: Area,
    scroll: i32,
    height: i32,
    items: Vec<Area>,
}

impl List {
    /// Places items with these heights, each with a space above it, so that the one with the focus can be seen.
    pub(super) fn new(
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

    /// Shows that the list goes on. Comes after its items.
    pub(super) fn fade(&self, canvas: &mut Canvas) {
        let view = self.view.grown(EDGE);
        let area = Area::new(view.x, self.view.y, view.w, self.view.h);
        canvas.fade_edges(area, self.scroll, self.height);
    }
}
