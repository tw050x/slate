//! The strip of panes: one row of columns that the window looks at a part of. Pure geometry, all
//! in physical pixels.

pub type PaneId = u64;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// What the strip is laid out in.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// The part of the window that panes are in.
    pub area: Rect,
    /// Thickness of the line between panes.
    pub divider: f32,
    /// The narrowest a pane can be made.
    pub min: f32,
}

#[derive(Clone, Copy, Debug)]
struct Column {
    pane: PaneId,
    /// How much of the window it takes up, so that it keeps in proportion to it.
    share: f32,
    /// What to go back to after filling the window: its share, and how far its left edge was from
    /// that of the window, also as a share.
    before: Option<(f32, f32)>,
}

impl Column {
    fn new(pane: PaneId, share: f32) -> Self {
        Column {
            pane,
            share,
            before: None,
        }
    }
}

impl Frame {
    /// The share of the window that `width` is. Shares count a line with each pane, so that ones
    /// adding up to 1 exactly fill the window.
    pub fn share(&self, width: f32) -> f32 {
        (width + self.divider) / (self.area.w + self.divider)
    }

    fn width(&self, share: f32) -> f32 {
        // Whole pixels, allowing for a share that is a hair under.
        let width = share * (self.area.w + self.divider) - self.divider;
        (width + 0.01).floor().max(self.min).min(self.area.w)
    }
}

/// Panes from left to right. Never empty.
#[derive(Debug)]
pub struct Strip {
    columns: Vec<Column>,
    /// How far the window is from the left end.
    pub scroll: f32,
}

#[derive(Debug, Default)]
pub struct Arrangement {
    pub panes: Vec<(PaneId, Rect)>,
    pub dividers: Vec<Rect>,
}

/// The whole strip in miniature.
#[derive(Debug)]
pub struct Overview {
    pub panes: Vec<(PaneId, Rect)>,
    /// The part that is in the window, unless that is all of it.
    pub window: Option<Rect>,
}

impl Overview {
    /// The pane at or nearest to `x`, if that is in the overview.
    pub fn at(&self, x: f32) -> Option<PaneId> {
        let (_, last) = self.panes.last()?;
        if x < self.panes[0].1.x || x >= last.x + last.w {
            return None;
        }
        let hit = self.panes.iter().find(|(_, r)| x < r.x + r.w);
        hit.map(|(id, _)| *id)
    }
}

/// A line between two panes being dragged, and how things were when that started.
#[derive(Clone, Copy, Debug)]
pub struct Resize {
    /// Index of the pane on its left.
    left: usize,
    mouse: f32,
    widths: [f32; 2],
}

impl Strip {
    pub fn new(pane: PaneId, share: f32) -> Self {
        Strip {
            columns: vec![Column::new(pane, share)],
            scroll: 0.0,
        }
    }

    pub fn len(&self) -> usize {
        self.columns.len()
    }

    pub fn index(&self, pane: PaneId) -> Option<usize> {
        self.columns.iter().position(|column| column.pane == pane)
    }

    pub fn pane(&self, index: usize) -> Option<PaneId> {
        self.columns.get(index).map(|column| column.pane)
    }

    /// Open `new` to the right of `pane`. One that was alone filled the window whatever its share,
    /// so it gets the same share as the new one.
    pub fn insert_after(&mut self, pane: PaneId, new: PaneId, share: f32) {
        if let [only] = &mut self.columns[..] {
            only.share = share;
        }
        let index = self.index(pane).map_or(self.len(), |index| index + 1);
        self.columns.insert(index, Column::new(new, share));
    }

    /// Returns the pane to go to instead: the one that takes its place, or else the one before.
    /// The last pane left stays, and gives `None`.
    pub fn remove(&mut self, pane: PaneId) -> Option<PaneId> {
        let index = self.index(pane).filter(|_| self.len() > 1)?;
        self.columns.remove(index);
        self.pane(index.min(self.len() - 1))
    }

    /// Widths in pixels. The last pane fills any space left.
    fn widths(&self, frame: &Frame) -> Vec<f32> {
        let mut widths: Vec<f32> = self
            .columns
            .iter()
            .map(|column| frame.width(column.share))
            .collect();
        let spare = frame.area.w - length(&widths, frame);
        if let Some(last) = widths.last_mut() {
            *last += spare.max(0.0);
        }
        widths
    }

    pub fn arrange(&self, frame: &Frame) -> Arrangement {
        let mut out = Arrangement::default();
        let mut x = frame.area.x - self.scroll;
        for (column, w) in self.columns.iter().zip(self.widths(frame)) {
            if !out.panes.is_empty() {
                let w = frame.divider;
                out.dividers.push(Rect { x, w, ..frame.area });
                x += w;
            }
            out.panes.push((column.pane, Rect { x, w, ..frame.area }));
            x += w;
        }
        out
    }

    /// Draw the strip small enough to exactly fill `bar`, with the window `scroll` along it.
    pub fn overview(&self, scroll: f32, frame: &Frame, bar: Rect) -> Overview {
        let whole = length(&self.widths(frame), frame);
        let scale = bar.w / whole;
        let place = |x: f32, w: f32| Rect {
            x: bar.x + x * scale,
            w: w * scale,
            ..bar
        };
        let panes = self.arrange(frame).panes;
        Overview {
            panes: panes
                .iter()
                .map(|(id, r)| (*id, place(r.x - frame.area.x + self.scroll, r.w)))
                .collect(),
            window: (whole > frame.area.w).then(|| place(scroll, frame.area.w)),
        }
    }

    /// The nearest place to `scroll` that doesn't go past either end.
    pub fn clamp(&self, scroll: f32, frame: &Frame) -> f32 {
        let end = length(&self.widths(frame), frame) - frame.area.w;
        scroll.min(end).max(0.0)
    }

    /// Where to come to rest near `scroll`: at the closest place within `reach` where a pane lines
    /// up with the side of the window it is next to, if there is one. That is where it already is if
    /// one lines up there, so that lining up one pane never undoes another.
    pub fn settle(&self, scroll: f32, reach: f32, frame: &Frame) -> Option<f32> {
        let mut nearest = None;
        let mut best = reach;
        let mut left = 0.0;
        for width in self.widths(frame) {
            for place in [left, left + width - frame.area.w] {
                let away = (place - scroll).abs();
                // Out of bounds is where the strip ends before the pane could line up.
                let closer = away < best || nearest.is_none() && away <= best;
                if closer && self.clamp(place, frame) == place {
                    (nearest, best) = (Some(place), away);
                }
            }
            left += width + frame.divider;
        }
        nearest
    }

    /// Whether a pane lines up with the left and the right side of the window at `scroll`.
    pub fn lined_up(&self, scroll: f32, frame: &Frame) -> [bool; 2] {
        let mut sides = [false; 2];
        let mut left = 0.0;
        for width in self.widths(frame) {
            sides[0] |= left == scroll;
            sides[1] |= left + width - frame.area.w == scroll;
            left += width + frame.divider;
        }
        sides
    }

    /// The least scrolling from `scroll` that brings all of `pane` into view.
    pub fn reveal(&self, pane: PaneId, scroll: f32, frame: &Frame) -> f32 {
        let Some(index) = self.index(pane) else {
            return scroll;
        };
        let widths = self.widths(frame);
        let left = widths[..index].iter().map(|w| w + frame.divider).sum();
        let right = left + widths[index] - frame.area.w;
        self.clamp(scroll.max(right).min(left), frame)
    }

    /// Whether a pane is as wide as the window by its own share, not because it is the last one.
    pub fn is_full(&self, pane: PaneId, frame: &Frame) -> bool {
        let column = self.index(pane).map(|index| self.columns[index]);
        column.is_some_and(|column| frame.width(column.share) >= frame.area.w)
    }

    /// Make a pane as wide as the window, or what it was before that, which is `share` if it has
    /// never been anything else. Returns where to scroll to from `scroll`.
    pub fn toggle_full(&mut self, pane: PaneId, share: f32, scroll: f32, frame: &Frame) -> f32 {
        let Some(index) = self.index(pane).filter(|_| self.len() > 1) else {
            return scroll;
        };
        let widths = self.widths(frame);
        let left: f32 = widths[..index].iter().map(|w| w + frame.divider).sum();
        let whole = frame.area.w + frame.divider;
        let full = self.is_full(pane, frame);
        let column = &mut self.columns[index];
        let scroll = if full {
            let (share, place) = column.before.take().unwrap_or((share, 0.0));
            column.share = share;
            left - place * whole
        } else {
            column.before = Some((column.share, (left - scroll) / whole));
            column.share = 1.0;
            left
        };
        self.reveal(pane, self.clamp(scroll, frame), frame)
    }

    /// Start dragging the line to the right of the pane at index `left`.
    pub fn start_resize(&self, left: usize, mouse: f32, frame: &Frame) -> Resize {
        let widths = self.widths(frame);
        Resize {
            left,
            mouse,
            widths: [widths[left], widths[left + 1]],
        }
    }

    /// What the pane on one side of the line gains, the one on the other side loses, so nothing
    /// else moves.
    pub fn resize(&mut self, resize: &Resize, mouse: f32, frame: &Frame) {
        let [left, right] = resize.widths;
        let Some([a, b]) = self.columns.get_mut(resize.left..resize.left + 2) else {
            return;
        };
        let (min, max) = (frame.min, frame.area.w);
        let least = (min - left).max(right - max).min(0.0);
        let most = (right - min).min(max - left).max(0.0);
        let moved = (mouse - resize.mouse).round().clamp(least, most);
        a.share = frame.share(left + moved);
        b.share = frame.share(right - moved);
    }
}

fn length(widths: &[f32], frame: &Frame) -> f32 {
    widths.iter().sum::<f32>() + frame.divider * widths.len().saturating_sub(1) as f32
}

impl Arrangement {
    pub fn rect(&self, id: PaneId) -> Option<Rect> {
        self.panes.iter().find(|(p, _)| *p == id).map(|(_, r)| *r)
    }

    pub fn at(&self, x: f32, y: f32) -> Option<PaneId> {
        self.panes
            .iter()
            .find(|(_, r)| r.contains(x, y))
            .map(|(id, _)| *id)
    }

    /// Index of the line within `reach` of the mouse.
    pub fn divider_at(&self, x: f32, y: f32, reach: f32) -> Option<usize> {
        let near = |r: &Rect| (x - r.x - r.w / 2.0).abs() <= reach && y >= r.y && y < r.y + r.h;
        self.dividers.iter().position(near)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Frame = Frame {
        area: Rect {
            x: 0.0,
            y: 10.0,
            w: 1000.0,
            h: 500.0,
        },
        divider: 2.0,
        min: 200.0,
    };

    fn strip(widths: &[f32]) -> Strip {
        let columns = (1..)
            .zip(widths)
            .map(|(pane, width)| Column::new(pane, FRAME.share(*width)));
        Strip {
            columns: columns.collect(),
            scroll: 0.0,
        }
    }

    /// Left edge and width of every pane.
    fn places(strip: &Strip) -> Vec<(f32, f32)> {
        let panes = strip.arrange(&FRAME).panes;
        panes.iter().map(|(_, r)| (r.x, r.w)).collect()
    }

    #[test]
    fn the_last_pane_fills_the_window() {
        assert_eq!(places(&strip(&[600.0])), [(0.0, 1000.0)]);
        assert_eq!(
            places(&strip(&[300.0, 300.0])),
            [(0.0, 300.0), (302.0, 698.0)]
        );
    }

    #[test]
    fn a_new_pane_makes_the_strip_longer() {
        let mut strip = strip(&[600.0, 600.0]);
        strip.insert_after(1, 9, FRAME.share(700.0));
        assert_eq!(
            places(&strip),
            [(0.0, 600.0), (602.0, 700.0), (1304.0, 600.0)]
        );
        assert_eq!(strip.pane(1), Some(9));
    }

    #[test]
    fn no_pane_is_wider_than_the_window() {
        assert_eq!(
            places(&strip(&[3000.0, 600.0])),
            [(0.0, 1000.0), (1002.0, 600.0)]
        );
    }

    #[test]
    fn panes_keep_in_proportion_to_the_window() {
        let widths = |strip: &Strip, w: f32| -> Vec<f32> {
            let area = Rect { w, ..FRAME.area };
            let panes = strip.arrange(&Frame { area, ..FRAME }).panes;
            panes.iter().map(|(_, r)| r.w).collect()
        };
        let strip = strip(&[499.0, 499.0, 249.0]);
        assert_eq!(widths(&strip, 1000.0), [499.0, 499.0, 249.0]);
        assert_eq!(widths(&strip, 2002.0), [1000.0, 1000.0, 500.0]);
        // Down to the narrowest allowed, and back.
        assert_eq!(widths(&strip, 502.0), [250.0, 250.0, 200.0]);
        assert_eq!(widths(&strip, 1000.0), [499.0, 499.0, 249.0]);
        // Halves fit whatever the width, without making the strip longer than the window.
        let mut halves = Strip::new(1, 0.7);
        halves.insert_after(1, 2, 0.5);
        for w in 500..1500 {
            let total: f32 = widths(&halves, w as f32).iter().sum();
            assert_eq!(total + FRAME.divider, w as f32);
        }
    }

    #[test]
    fn scrolls_only_as_far_as_needed() {
        let strip = strip(&[600.0, 600.0, 600.0]);
        assert_eq!(strip.reveal(1, 0.0, &FRAME), 0.0);
        assert_eq!(strip.reveal(2, 0.0, &FRAME), 202.0);
        assert_eq!(strip.reveal(3, 0.0, &FRAME), 804.0);
        assert_eq!(strip.reveal(2, 804.0, &FRAME), 602.0);
        assert_eq!(strip.reveal(2, 400.0, &FRAME), 400.0);
        assert_eq!(strip.clamp(5000.0, &FRAME), 804.0);
        assert_eq!(strip.clamp(-5.0, &FRAME), 0.0);
    }

    #[test]
    fn settles_once_on_the_nearest_edge() {
        // Left edges at 0, 602 and 1204, and right edges at the window's at 202 and 804.
        let wide = strip(&[600.0, 600.0, 600.0]);
        assert_eq!(wide.settle(580.0, 50.0, &FRAME), Some(602.0));
        assert_eq!(wide.settle(640.0, 50.0, &FRAME), Some(602.0));
        assert_eq!(wide.settle(230.0, 50.0, &FRAME), Some(202.0));
        assert_eq!(wide.settle(30.0, 50.0, &FRAME), Some(0.0));
        assert_eq!(wide.settle(780.0, 50.0, &FRAME), Some(804.0));
        // Nothing near.
        assert_eq!(wide.settle(400.0, 50.0, &FRAME), None);

        assert_eq!(wide.lined_up(602.0, &FRAME), [true, false]);
        assert_eq!(wide.lined_up(202.0, &FRAME), [false, true]);
        assert_eq!(wide.lined_up(400.0, &FRAME), [false, false]);

        // As wide as the window, so both edges line up at once.
        let full = strip(&[1000.0, 1000.0, 1000.0]);
        assert_eq!(full.settle(970.0, 50.0, &FRAME), Some(1002.0));
        assert_eq!(full.settle(1040.0, 50.0, &FRAME), Some(1002.0));
        assert_eq!(full.lined_up(1002.0, &FRAME), [true, true]);

        // Edges close together pull different ways. Wherever it settles, it stays.
        let uneven = strip(&[400.0, 620.0, 590.0, 980.0]);
        for scroll in 0..1600 {
            let Some(once) = uneven.settle(scroll as f32, 50.0, &FRAME) else {
                continue;
            };
            assert!((once - scroll as f32).abs() <= 50.0);
            assert_eq!(uneven.settle(once, 50.0, &FRAME), Some(once), "{scroll}");
        }
    }

    #[test]
    fn fills_the_window_and_goes_back() {
        let mut strip = strip(&[600.0, 600.0, 600.0]);
        assert!(!strip.is_full(2, &FRAME));
        // Seen from 300 along, the second pane is 302 from the left.
        assert_eq!(strip.toggle_full(2, 0.5, 300.0, &FRAME), 602.0);
        assert!(strip.is_full(2, &FRAME));
        assert_eq!(
            places(&strip),
            [(0.0, 600.0), (602.0, 1000.0), (1604.0, 600.0)]
        );
        // Back to the same place, wherever the strip has been since.
        assert_eq!(strip.toggle_full(2, 0.5, 1204.0, &FRAME), 300.0);
        assert_eq!(
            places(&strip),
            [(0.0, 600.0), (602.0, 600.0), (1204.0, 600.0)]
        );

        // The last one leaves no space after it.
        assert_eq!(strip.toggle_full(3, 0.5, 804.0, &FRAME), 1204.0);
        assert_eq!(strip.toggle_full(3, 0.5, 1204.0, &FRAME), 804.0);

        // One that was never narrower gets the share it is given, and one alone stays.
        let mut wide = self::strip(&[1000.0, 600.0]);
        wide.toggle_full(1, FRAME.share(499.0), 0.0, &FRAME);
        assert_eq!(places(&wide), [(0.0, 499.0), (501.0, 600.0)]);
        let mut alone = Strip::new(1, 0.6);
        assert_eq!(alone.toggle_full(1, 0.5, 0.0, &FRAME), 0.0);
        assert!(!alone.is_full(1, &FRAME));
    }

    #[test]
    fn removing_goes_to_a_neighbour() {
        let mut strip = strip(&[600.0, 600.0, 600.0]);
        assert_eq!(strip.remove(2), Some(3));
        assert_eq!(strip.remove(3), Some(1));
        assert_eq!(strip.remove(1), None);
        assert_eq!(strip.len(), 1);
    }

    #[test]
    fn dragging_a_line_trades_space() {
        let mut strip = strip(&[499.0, 499.0]);
        let resize = strip.start_resize(0, 500.0, &FRAME);
        strip.resize(&resize, 700.0, &FRAME);
        assert_eq!(places(&strip), [(0.0, 699.0), (701.0, 299.0)]);
        // All measured from the start, so going back undoes it.
        strip.resize(&resize, 500.0, &FRAME);
        assert_eq!(places(&strip), [(0.0, 499.0), (501.0, 499.0)]);
        // Neither can get too narrow.
        strip.resize(&resize, -100.0, &FRAME);
        assert_eq!(places(&strip), [(0.0, 200.0), (202.0, 798.0)]);
        strip.resize(&resize, 1100.0, &FRAME);
        assert_eq!(places(&strip), [(0.0, 798.0), (800.0, 200.0)]);
    }

    #[test]
    fn dragging_a_line_moves_nothing_else() {
        let mut strip = strip(&[600.0, 600.0, 600.0]);
        strip.scroll = 300.0;
        assert_eq!(
            places(&strip),
            [(-300.0, 600.0), (302.0, 600.0), (904.0, 600.0)]
        );
        let resize = strip.start_resize(0, 301.0, &FRAME);
        strip.resize(&resize, 151.0, &FRAME);
        assert_eq!(
            places(&strip),
            [(-300.0, 450.0), (152.0, 750.0), (904.0, 600.0)]
        );
        // Nor can one get wider than the window.
        strip.resize(&resize, -900.0, &FRAME);
        assert_eq!(places(&strip)[1], (-98.0, 1000.0));
        assert_eq!(places(&strip)[2], (904.0, 600.0));
    }

    #[test]
    fn the_overview_shows_the_whole_strip() {
        let bar = Rect {
            x: 50.0,
            y: 0.0,
            w: 200.0,
            h: 30.0,
        };
        let places = |overview: &Overview| -> Vec<_> {
            let panes = overview.panes.iter();
            panes.map(|(_, r)| (r.x.round(), r.w.round())).collect()
        };
        let mut strip = strip(&[600.0, 598.0, 798.0]);
        strip.scroll = 500.0;
        let overview = strip.overview(500.0, &FRAME, bar);
        assert_eq!(
            places(&overview),
            [(50.0, 60.0), (110.0, 60.0), (170.0, 80.0)]
        );
        let window = overview.window.unwrap();
        assert_eq!((window.x, window.w), (100.0, 100.0));
        assert_eq!(overview.at(49.0), None);
        assert_eq!(overview.at(60.0), Some(1));
        assert_eq!(overview.at(110.1), Some(2));
        assert_eq!(overview.at(249.0), Some(3));
        assert_eq!(overview.at(260.0), None);

        // One pane fills it too, and being all in view needs no outline.
        let overview = Strip::new(1, 0.6).overview(0.0, &FRAME, bar);
        assert_eq!(places(&overview), [(50.0, 200.0)]);
        assert_eq!(overview.window, None);
    }

    #[test]
    fn finds_panes_and_lines() {
        let found = strip(&[499.0, 499.0]).arrange(&FRAME);
        assert_eq!(found.at(100.0, 100.0), Some(1));
        assert_eq!(found.at(600.0, 100.0), Some(2));
        assert_eq!(found.at(100.0, 5.0), None);
        assert_eq!(found.divider_at(503.0, 100.0, 4.0), Some(0));
        assert_eq!(found.divider_at(510.0, 100.0, 4.0), None);
        assert_eq!(found.divider_at(500.0, 5.0, 4.0), None);
    }
}
