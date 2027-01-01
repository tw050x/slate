//! The tabs and the tree of split panes in each. Pure geometry, all in physical pixels.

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Split {
    /// Vertical divider, panes side by side (cmd+d).
    Vertical,
    /// Horizontal divider, panes stacked (cmd+shift+d).
    Horizontal,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug)]
pub enum Node {
    Pane(PaneId),
    Split(Split, Box<Node>, Box<Node>),
}

/// Where each of `count` tabs goes in `bar`: side by side from the left, all equally wide.
pub fn tabs(bar: Rect, count: usize, max_width: f32, gap: f32) -> Vec<Rect> {
    let share = (bar.w + gap) / count.max(1) as f32 - gap;
    let w = share.min(max_width).floor().max(0.0);
    (0..count)
        .map(|i| Rect {
            x: bar.x + i as f32 * (w + gap),
            w,
            ..bar
        })
        .collect()
}

#[derive(Debug, Default)]
pub struct Arrangement {
    pub panes: Vec<(PaneId, Rect)>,
    pub dividers: Vec<Rect>,
}

impl Node {
    pub fn contains(&self, target: PaneId) -> bool {
        match self {
            Node::Pane(id) => *id == target,
            Node::Split(_, a, b) => a.contains(target) || b.contains(target),
        }
    }

    /// Replace `target` with a split holding `target` and then `new`.
    pub fn split(&mut self, target: PaneId, split: Split, new: PaneId) -> bool {
        match self {
            Node::Pane(id) if *id == target => {
                *self = Node::Split(
                    split,
                    Box::new(Node::Pane(target)),
                    Box::new(Node::Pane(new)),
                );
                true
            }
            Node::Pane(_) => false,
            Node::Split(_, a, b) => a.split(target, split, new) || b.split(target, split, new),
        }
    }

    /// Remove `target`, giving its space to its sibling. Returns the pane that should take
    /// focus, or `None` if `target` is absent or is the only pane left.
    pub fn remove(&mut self, target: PaneId) -> Option<PaneId> {
        let Node::Split(_, a, b) = self else {
            return None;
        };
        let survivor = if matches!(**a, Node::Pane(id) if id == target) {
            b
        } else if matches!(**b, Node::Pane(id) if id == target) {
            a
        } else {
            return a.remove(target).or_else(|| b.remove(target));
        };
        let survivor = std::mem::replace(&mut **survivor, Node::Pane(target));
        *self = survivor;
        Some(self.first())
    }

    fn first(&self) -> PaneId {
        match self {
            Node::Pane(id) => *id,
            Node::Split(_, a, _) => a.first(),
        }
    }

    pub fn arrange(&self, area: Rect, divider: f32) -> Arrangement {
        let mut out = Arrangement::default();
        self.arrange_into(area, divider, &mut out);
        out
    }

    fn arrange_into(&self, r: Rect, divider: f32, out: &mut Arrangement) {
        match self {
            Node::Pane(id) => out.panes.push((*id, r)),
            Node::Split(Split::Vertical, a, b) => {
                let w = ((r.w - divider) / 2.0).floor().max(0.0);
                let x = r.x + w;
                a.arrange_into(Rect { w, ..r }, divider, out);
                out.dividers.push(Rect { x, w: divider, ..r });
                let (x, w) = (x + divider, (r.w - w - divider).max(0.0));
                b.arrange_into(Rect { x, w, ..r }, divider, out);
            }
            Node::Split(Split::Horizontal, a, b) => {
                let h = ((r.h - divider) / 2.0).floor().max(0.0);
                let y = r.y + h;
                a.arrange_into(Rect { h, ..r }, divider, out);
                out.dividers.push(Rect { y, h: divider, ..r });
                let (y, h) = (y + divider, (r.h - h - divider).max(0.0));
                b.arrange_into(Rect { y, h, ..r }, divider, out);
            }
        }
    }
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

    /// The pane next to `from`, level with its middle.
    pub fn neighbour(&self, from: PaneId, direction: Direction, divider: f32) -> Option<PaneId> {
        let r = self.rect(from)?;
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        // Step just past the divider. If that lands exactly on a perpendicular divider, the
        // second probe to one side of it finds a pane.
        let step = divider + 1.0;
        [0.0, step].into_iter().find_map(|nudge| match direction {
            Direction::Left => self.at(r.x - step, cy - nudge),
            Direction::Right => self.at(r.x + r.w + step, cy - nudge),
            Direction::Up => self.at(cx - nudge, r.y - step),
            Direction::Down => self.at(cx - nudge, r.y + r.h + step),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 101.0,
        h: 101.0,
    };

    /// 1 on the left, 2 top right, 3 bottom right.
    fn sample() -> Node {
        let mut root = Node::Pane(1);
        assert!(root.split(1, Split::Vertical, 2));
        assert!(root.split(2, Split::Horizontal, 3));
        root
    }

    #[test]
    fn vertical_split_is_side_by_side() {
        let mut root = Node::Pane(1);
        root.split(1, Split::Vertical, 2);
        let a = root.arrange(AREA, 1.0);
        let left = Rect { w: 50.0, ..AREA };
        assert_eq!(a.rect(1), Some(left));
        assert_eq!(a.rect(2), Some(Rect { x: 51.0, ..left }));
        assert_eq!(
            a.dividers,
            [Rect {
                x: 50.0,
                w: 1.0,
                ..AREA
            }]
        );
    }

    #[test]
    fn splitting_an_unknown_pane_does_nothing() {
        assert!(!sample().split(9, Split::Vertical, 10));
    }

    #[test]
    fn focus_moves_by_position() {
        let a = sample().arrange(AREA, 1.0);
        assert_eq!(a.neighbour(2, Direction::Left, 1.0), Some(1));
        assert_eq!(a.neighbour(3, Direction::Left, 1.0), Some(1));
        assert_eq!(a.neighbour(2, Direction::Down, 1.0), Some(3));
        assert_eq!(a.neighbour(3, Direction::Up, 1.0), Some(2));
        // Level with the divider between 2 and 3: still finds one of them.
        assert_eq!(a.neighbour(1, Direction::Right, 1.0), Some(2));
        assert_eq!(a.neighbour(1, Direction::Left, 1.0), None);
    }

    #[test]
    fn closing_a_pane_gives_its_space_to_the_sibling() {
        let mut root = sample();
        assert_eq!(root.remove(1), Some(2));
        let a = root.arrange(AREA, 1.0);
        assert_eq!(a.panes.len(), 2);
        assert_eq!(a.rect(2), Some(Rect { h: 50.0, ..AREA }));
        assert_eq!(root.remove(2), Some(3));
        assert_eq!(root.arrange(AREA, 1.0).panes, [(3, AREA)]);
        assert_eq!(root.remove(3), None);
    }

    #[test]
    fn tabs_shrink_to_fit() {
        let bar = Rect { x: 10.0, ..AREA };
        let xw = |count| -> Vec<(f32, f32)> {
            let tabs = tabs(bar, count, 40.0, 1.0);
            tabs.iter().map(|r| (r.x, r.w)).collect()
        };
        assert_eq!(xw(2), [(10.0, 40.0), (51.0, 40.0)]);
        assert_eq!(xw(3), [(10.0, 33.0), (44.0, 33.0), (78.0, 33.0)]);
    }

    #[test]
    fn finds_panes_in_splits() {
        assert!(sample().contains(3));
        assert!(!sample().contains(4));
    }
}
