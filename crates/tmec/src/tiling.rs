//! A tiling: a rectangle divided into leaves by nested splits.
//!
//! The same structure serves both levels of the Flexible UI. At app level the
//! leaves are app areas (aare); inside an app they are internal areas (iare).
//! The tree is kept normalised: no split has a single child, no split has a
//! child split of the same axis, and the fractions of a split add up to one.

use crate::geom::{Axis, Rect};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Node {
    Leaf(u64),
    Split { axis: Axis, children: Vec<Child> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Child {
    pub frac: f32,
    pub node: Node,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tiling {
    pub root: Node,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TilingError {
    NoSuchLeaf(u64),
    /// The two leaves do not share a whole edge inside one split.
    NotAdjacent,
    BadPath,
    /// The only leaf of a tiling cannot be removed.
    LastLeaf,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LeafRect {
    pub leaf: u64,
    pub rect: Rect,
}

/// The gap between two neighbouring children of a split.
#[derive(Clone, Debug, PartialEq)]
pub struct Splitter {
    /// Path from the root to the split that owns this splitter.
    pub path: Vec<usize>,
    /// The splitter sits between child `index` and child `index + 1`.
    pub index: usize,
    pub axis: Axis,
    pub rect: Rect,
    /// Length shared by the children along the split, used to turn pixels into fractions.
    pub extent: f32,
    /// The leaves on each side, when the neighbours are leaves and not nested splits.
    pub before: Option<u64>,
    pub after: Option<u64>,
}

impl Node {
    fn leaf_id(&self) -> Option<u64> {
        match self {
            Node::Leaf(id) => Some(*id),
            Node::Split { .. } => None,
        }
    }

    fn collect(&self, out: &mut Vec<u64>) {
        match self {
            Node::Leaf(id) => out.push(*id),
            Node::Split { children, .. } => children.iter().for_each(|c| c.node.collect(out)),
        }
    }

    fn path_to(&self, leaf: u64, path: &mut Vec<usize>) -> bool {
        match self {
            Node::Leaf(id) => *id == leaf,
            Node::Split { children, .. } => {
                for (i, c) in children.iter().enumerate() {
                    path.push(i);
                    if c.node.path_to(leaf, path) {
                        return true;
                    }
                    path.pop();
                }
                false
            }
        }
    }

    fn normalize(&mut self) {
        let Node::Split { axis, children } = self else { return };
        let axis = *axis;
        for c in children.iter_mut() {
            c.node.normalize();
        }
        // A child split of the same axis is merged into this one.
        let mut i = 0;
        while i < children.len() {
            if matches!(&children[i].node, Node::Split { axis: a, .. } if *a == axis) {
                let Child { frac, node } = children.remove(i);
                if let Node::Split { children: inner, .. } = node {
                    let n = inner.len();
                    for (k, mut c) in inner.into_iter().enumerate() {
                        c.frac *= frac;
                        children.insert(i + k, c);
                    }
                    i += n;
                }
            } else {
                i += 1;
            }
        }
        let sum: f32 = children.iter().map(|c| c.frac).sum();
        if sum > 0.0 {
            children.iter_mut().for_each(|c| c.frac /= sum);
        }
        if children.len() == 1 {
            let only = children.pop().expect("one child").node;
            *self = only;
        }
    }
}

impl Tiling {
    pub fn single(leaf: u64) -> Self {
        Tiling { root: Node::Leaf(leaf) }
    }

    /// Restores the rules stated at the top of this file.
    pub fn normalize(&mut self) {
        self.root.normalize();
    }

    pub fn leaves(&self) -> Vec<u64> {
        let mut out = Vec::new();
        self.root.collect(&mut out);
        out
    }

    pub fn contains(&self, leaf: u64) -> bool {
        self.path_to(leaf).is_some()
    }

    pub fn path_to(&self, leaf: u64) -> Option<Vec<usize>> {
        let mut path = Vec::new();
        self.root.path_to(leaf, &mut path).then_some(path)
    }

    fn node_at_mut(&mut self, path: &[usize]) -> Option<&mut Node> {
        let mut node = &mut self.root;
        for &i in path {
            match node {
                Node::Split { children, .. } => node = &mut children.get_mut(i)?.node,
                Node::Leaf(_) => return None,
            }
        }
        Some(node)
    }

    /// Divides `leaf`, giving `new_frac` of it to `new_leaf`, which is placed
    /// before the old leaf if `new_first` is set.
    pub fn split(&mut self, leaf: u64, axis: Axis, new_leaf: u64, new_first: bool, new_frac: f32) -> Result<(), TilingError> {
        let new_frac = if new_frac.is_finite() { new_frac.clamp(0.05, 0.95) } else { 0.5 };
        let path = self.path_to(leaf).ok_or(TilingError::NoSuchLeaf(leaf))?;
        if let Some((&idx, parent_path)) = path.split_last() {
            if let Some(Node::Split { axis: parent_axis, children }) = self.node_at_mut(parent_path) {
                if *parent_axis == axis {
                    let f = children[idx].frac;
                    children[idx].frac = f * (1.0 - new_frac);
                    let child = Child { frac: f * new_frac, node: Node::Leaf(new_leaf) };
                    children.insert(if new_first { idx } else { idx + 1 }, child);
                    return Ok(());
                }
            }
        }
        let node = self.node_at_mut(&path).ok_or(TilingError::BadPath)?;
        let old = Child { frac: 1.0 - new_frac, node: Node::Leaf(leaf) };
        let new = Child { frac: new_frac, node: Node::Leaf(new_leaf) };
        *node = Node::Split { axis, children: if new_first { vec![new, old] } else { vec![old, new] } };
        Ok(())
    }

    /// Removes a leaf. Its space goes to the neighbour before it, or after it
    /// if it was the first.
    pub fn remove(&mut self, leaf: u64) -> Result<(), TilingError> {
        let path = self.path_to(leaf).ok_or(TilingError::NoSuchLeaf(leaf))?;
        let Some((&idx, parent_path)) = path.split_last() else { return Err(TilingError::LastLeaf) };
        let Some(Node::Split { children, .. }) = self.node_at_mut(parent_path) else { return Err(TilingError::BadPath) };
        let removed = children.remove(idx);
        let heir = idx.saturating_sub(1);
        children[heir].frac += removed.frac;
        self.root.normalize();
        Ok(())
    }

    /// True if the two leaves are direct neighbours in the same split,
    /// which means they share a whole edge.
    pub fn adjacent(&self, a: u64, b: u64) -> bool {
        let (Some(pa), Some(pb)) = (self.path_to(a), self.path_to(b)) else { return false };
        match (pa.split_last(), pb.split_last()) {
            (Some((ia, parent_a)), Some((ib, parent_b))) => parent_a == parent_b && ia.abs_diff(*ib) == 1,
            _ => false,
        }
    }

    /// `keep` grows over `absorb`, which disappears.
    pub fn join(&mut self, keep: u64, absorb: u64) -> Result<(), TilingError> {
        if !self.contains(keep) {
            return Err(TilingError::NoSuchLeaf(keep));
        }
        if !self.contains(absorb) {
            return Err(TilingError::NoSuchLeaf(absorb));
        }
        if !self.adjacent(keep, absorb) {
            return Err(TilingError::NotAdjacent);
        }
        let path = self.path_to(absorb).expect("checked");
        let (&idx, parent_path) = path.split_last().expect("adjacent leaves have a parent");
        let keep_idx = *self.path_to(keep).expect("checked").last().expect("has parent");
        let Some(Node::Split { children, .. }) = self.node_at_mut(parent_path) else { return Err(TilingError::BadPath) };
        let removed = children.remove(idx);
        let keep_idx = if keep_idx > idx { keep_idx - 1 } else { keep_idx };
        children[keep_idx].frac += removed.frac;
        self.root.normalize();
        Ok(())
    }

    /// Exchanges the places of two leaves.
    pub fn swap(&mut self, a: u64, b: u64) -> Result<(), TilingError> {
        let pa = self.path_to(a).ok_or(TilingError::NoSuchLeaf(a))?;
        let pb = self.path_to(b).ok_or(TilingError::NoSuchLeaf(b))?;
        *self.node_at_mut(&pa).ok_or(TilingError::BadPath)? = Node::Leaf(b);
        *self.node_at_mut(&pb).ok_or(TilingError::BadPath)? = Node::Leaf(a);
        Ok(())
    }

    /// Replaces a leaf id in place.
    pub fn replace(&mut self, old: u64, new: u64) -> Result<(), TilingError> {
        let path = self.path_to(old).ok_or(TilingError::NoSuchLeaf(old))?;
        *self.node_at_mut(&path).ok_or(TilingError::BadPath)? = Node::Leaf(new);
        Ok(())
    }

    /// Moves the splitter between child `index` and `index + 1` of the split
    /// at `path` by `delta`, a fraction of that split. Neither neighbour goes
    /// below `min`.
    pub fn move_splitter(&mut self, path: &[usize], index: usize, delta: f32, min: f32) -> Result<(), TilingError> {
        let Some(Node::Split { children, .. }) = self.node_at_mut(path) else { return Err(TilingError::BadPath) };
        if index + 1 >= children.len() || !delta.is_finite() {
            return Err(TilingError::BadPath);
        }
        let a = children[index].frac;
        let b = children[index + 1].frac;
        let lo = -(a - min).max(0.0);
        let hi = (b - min).max(0.0);
        let d = delta.clamp(lo, hi);
        children[index].frac = a + d;
        children[index + 1].frac = b - d;
        Ok(())
    }

    /// The rectangle of every leaf and every splitter inside `rect`.
    /// `gap` is the thickness of a splitter.
    pub fn layout(&self, rect: Rect, gap: f32) -> (Vec<LeafRect>, Vec<Splitter>) {
        let mut leaves = Vec::new();
        let mut splitters = Vec::new();
        let mut path = Vec::new();
        layout_node(&self.root, rect, gap, &mut path, &mut leaves, &mut splitters);
        (leaves, splitters)
    }

    /// Checks the rules stated at the top of this file.
    pub fn check(&self) -> Result<(), String> {
        fn go(node: &Node, parent_axis: Option<Axis>) -> Result<(), String> {
            if let Node::Split { axis, children } = node {
                if children.len() < 2 {
                    return Err("a split has fewer than two children".into());
                }
                if parent_axis == Some(*axis) {
                    return Err("a split is nested in a split of the same axis".into());
                }
                let sum: f32 = children.iter().map(|c| c.frac).sum();
                if (sum - 1.0).abs() > 0.001 {
                    return Err(format!("fractions add up to {sum}"));
                }
                for c in children {
                    if !(c.frac > 0.0) {
                        return Err(format!("a fraction is {}", c.frac));
                    }
                    go(&c.node, Some(*axis))?;
                }
            }
            Ok(())
        }
        go(&self.root, None)?;
        let mut leaves = self.leaves();
        let n = leaves.len();
        leaves.sort_unstable();
        leaves.dedup();
        if leaves.len() != n {
            return Err("a leaf appears twice".into());
        }
        Ok(())
    }
}

fn layout_node(node: &Node, rect: Rect, gap: f32, path: &mut Vec<usize>, leaves: &mut Vec<LeafRect>, splitters: &mut Vec<Splitter>) {
    match node {
        Node::Leaf(id) => leaves.push(LeafRect { leaf: *id, rect }),
        Node::Split { axis, children } => {
            let n = children.len();
            let (start, extent) = match axis {
                Axis::Vertical => (rect.x, rect.w),
                Axis::Horizontal => (rect.y, rect.h),
            };
            let avail = (extent - gap * (n as f32 - 1.0)).max(0.0);
            let mut pos = start;
            let mut acc = 0.0;
            for (i, c) in children.iter().enumerate() {
                acc += c.frac;
                let last = i + 1 == n;
                let end = if last { start + extent } else { (start + acc * avail + gap * i as f32).round().max(pos) };
                let r = match axis {
                    Axis::Vertical => Rect::new(pos, rect.y, end - pos, rect.h),
                    Axis::Horizontal => Rect::new(rect.x, pos, rect.w, end - pos),
                };
                path.push(i);
                layout_node(&c.node, r, gap, path, leaves, splitters);
                path.pop();
                if !last {
                    let srect = match axis {
                        Axis::Vertical => Rect::new(end, rect.y, gap, rect.h),
                        Axis::Horizontal => Rect::new(rect.x, end, rect.w, gap),
                    };
                    splitters.push(Splitter {
                        path: path.clone(),
                        index: i,
                        axis: *axis,
                        rect: srect,
                        extent: avail,
                        before: c.node.leaf_id(),
                        after: children[i + 1].node.leaf_id(),
                    });
                    pos = end + gap;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_join_and_normalise() {
        let mut t = Tiling::single(1);
        t.split(1, Axis::Vertical, 2, false, 0.5).unwrap();
        t.split(2, Axis::Vertical, 3, false, 0.5).unwrap();
        // Same axis: three children of one split, not a nested split.
        assert!(matches!(&t.root, Node::Split { children, .. } if children.len() == 3));
        t.split(3, Axis::Horizontal, 4, true, 0.25).unwrap();
        t.check().unwrap();
        assert!(t.adjacent(1, 2));
        assert!(!t.adjacent(1, 3));
        assert_eq!(t.join(1, 3), Err(TilingError::NotAdjacent));
        t.join(3, 4).unwrap();
        t.join(2, 3).unwrap();
        t.join(1, 2).unwrap();
        assert_eq!(t, Tiling::single(1));
    }

    #[test]
    fn layout_fills_the_rectangle() {
        let mut t = Tiling::single(1);
        t.split(1, Axis::Vertical, 2, false, 0.25).unwrap();
        t.split(1, Axis::Horizontal, 3, false, 0.5).unwrap();
        let rect = Rect::new(0.0, 0.0, 1000.0, 600.0);
        let (leaves, splitters) = t.layout(rect, 4.0);
        assert_eq!(leaves.len(), 3);
        assert_eq!(splitters.len(), 2);
        let area: f32 = leaves.iter().map(|l| l.rect.w * l.rect.h).sum::<f32>() + splitters.iter().map(|s| s.rect.w * s.rect.h).sum::<f32>();
        assert!((area - 1000.0 * 600.0).abs() < 1.0);
        for l in &leaves {
            assert!(rect.contains_rect(&l.rect));
        }
    }

    #[test]
    fn splitter_moves_within_limits() {
        let mut t = Tiling::single(1);
        t.split(1, Axis::Vertical, 2, false, 0.5).unwrap();
        t.move_splitter(&[], 0, 0.9, 0.1).unwrap();
        let Node::Split { children, .. } = &t.root else { panic!() };
        assert!((children[0].frac - 0.9).abs() < 1e-6);
        assert!((children[1].frac - 0.1).abs() < 1e-6);
        t.check().unwrap();
    }
}
