//! Weighted union-find over the variables of one axis.

use super::*;

/// What a union-find edge came from, for naming conflicts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Label {
    Wall,
    Constraint(Uuid),
}

/// A weighted union-find over one axis. Variable 0 is ground (value 0).
pub(super) struct Axis1 {
    pub(super) parent: Vec<usize>,
    /// value(i) - value(parent(i)).
    pub(super) offset: Vec<i128>,
    pub(super) rank: Vec<u8>,
    /// Accepted edges, in acceptance order, for path search.
    pub(super) edges: Vec<Vec<(usize, Label)>>,
}

impl Axis1 {
    pub(super) fn new(n: usize) -> Self {
        Axis1 {
            parent: (0..n).collect(),
            offset: vec![0; n],
            rank: vec![0; n],
            edges: vec![Vec::new(); n],
        }
    }

    /// The root of `i` and value(i) - value(root). A variable outside the
    /// axis has no relations, so it is its own root.
    pub(super) fn find(&mut self, i: usize) -> (usize, i128) {
        let mut path = Vec::new();
        let mut root = i;
        while let Some(&up) = self.parent.get(root) {
            if up == root {
                break;
            }
            path.push(root);
            root = up;
        }
        // Compress from the top of the path down, so each offset is to root.
        for &node in path.iter().rev() {
            let p = self.parent.get(node).copied().unwrap_or(root);
            if p != root {
                let to_root = self.offset.get(p).copied().unwrap_or(0);
                if let Some(o) = self.offset.get_mut(node) {
                    *o += to_root;
                }
            }
            if let Some(slot) = self.parent.get_mut(node) {
                *slot = root;
            }
        }
        let off = if i == root {
            0
        } else {
            self.offset.get(i).copied().unwrap_or(0)
        };
        (root, off)
    }

    /// value(b) - value(a), if `a` and `b` are in one class.
    pub(super) fn relation(&mut self, a: usize, b: usize) -> Option<i128> {
        let (ra, oa) = self.find(a);
        let (rb, ob) = self.find(b);
        (ra == rb).then_some(ob - oa)
    }

    /// Records value(b) - value(a) = d; `a` and `b` must be in different classes.
    pub(super) fn union(&mut self, a: usize, b: usize, d: i128, label: Label) {
        let (ra, oa) = self.find(a);
        let (rb, ob) = self.find(b);
        // value(rb) - value(ra) = d + oa - ob
        let delta = d + oa - ob;
        let rank = |r: usize| self.rank.get(r).copied().unwrap_or(0);
        let (rank_a, rank_b) = (rank(ra), rank(rb));
        // The lower-ranked root goes under the other, at its offset.
        let (child, root, off) = if rank_a >= rank_b {
            (rb, ra, delta)
        } else {
            (ra, rb, -delta)
        };
        if let (Some(p), Some(o)) = (self.parent.get_mut(child), self.offset.get_mut(child)) {
            *p = root;
            *o = off;
        }
        if rank_a == rank_b
            && let Some(r) = self.rank.get_mut(ra)
        {
            *r = r.saturating_add(1);
        }
        for (from, to) in [(a, b), (b, a)] {
            if let Some(list) = self.edges.get_mut(from) {
                list.push((to, label));
            }
        }
    }

    /// The constraints on the accepted path from `a` to `b`, sorted.
    pub(super) fn path(&self, a: usize, b: usize) -> Vec<Uuid> {
        let mut prev: BTreeMap<usize, (usize, Label)> = BTreeMap::new();
        let mut queue = VecDeque::from([a]);
        let mut seen = BTreeSet::from([a]);
        while let Some(v) = queue.pop_front() {
            if v == b {
                break;
            }
            for &(w, label) in self.edges.get(v).map_or(&[][..], Vec::as_slice) {
                if seen.insert(w) {
                    prev.insert(w, (v, label));
                    queue.push_back(w);
                }
            }
        }
        let mut out = BTreeSet::new();
        let mut v = b;
        while let Some(&(p, label)) = prev.get(&v) {
            if let Label::Constraint(id) = label {
                out.insert(id);
            }
            v = p;
        }
        out.into_iter().collect()
    }
}

/// The entry for `axis` in a per-axis pair (X first).
pub(super) fn on_axis<T>(pair: &mut [T; 2], axis: Axis) -> &mut T {
    let [x, y] = pair;
    match axis {
        Axis::X => x,
        Axis::Y => y,
    }
}

/// The axis a wall's reference line lies on, and the sign of its left
/// normal along that axis (6.1).
pub(super) fn wall_frame(direction: Direction) -> (Axis, i128) {
    match direction {
        Direction::PosX => (Axis::Y, 1),
        Direction::NegX => (Axis::Y, -1),
        Direction::PosY => (Axis::X, -1),
        Direction::NegY => (Axis::X, 1),
    }
}

/// Processing rank of a source: authority order of D-11 (Q-15).
pub(super) fn authority(source: Source) -> u8 {
    match source {
        Source::UserStated => 0,
        Source::Imported => 1,
        Source::Measured => 2,
        Source::Derived => 3,
        Source::Proposed => 4,
    }
}

/// `n / 2` rounded half to even.
pub(super) fn half(n: i128) -> i128 {
    let q = n / 2;
    let r = n % 2;
    if r != 0 && q % 2 != 0 { q + r } else { q }
}
