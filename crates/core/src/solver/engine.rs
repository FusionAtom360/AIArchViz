//! The solving engine: its state and how a constraint becomes a relation.

use super::*;

/// A linear relation between two references: value(b) - value(a) = d.
pub(super) struct Relation {
    pub(super) axis: Axis,
    pub(super) a: usize,
    pub(super) b: usize,
    /// Constant parts: coordinate(ref) = value(var) + constant.
    pub(super) ca: i128,
    pub(super) cb: i128,
}

pub(super) struct Engine<'d> {
    pub(super) doc: &'d Document,
    pub(super) tolerance: i128,
    pub(super) nodes: BTreeMap<Uuid, usize>,
    /// Each opening's variable: its start edge on the host's along axis.
    pub(super) openings: BTreeMap<Uuid, usize>,
    /// Each occurrence's variable: its center (both axes for floor and
    /// ceiling items, the host's along axis for wall-mounted items).
    pub(super) items: BTreeMap<Uuid, usize>,
    pub(super) axes: [Axis1; 2],
}

pub(super) fn from_geometry(e: crate::geometry::GeometryError) -> SolveError {
    match e {
        crate::geometry::GeometryError::UnknownEntity { id } => SolveError::UnknownEntity { id },
        _ => SolveError::Overflow,
    }
}

pub(super) fn direction_axis(d: Direction) -> (Axis, i128) {
    along_frame(d)
}

/// The axis a wall runs along and the sign of its direction on it.
pub(super) fn along_frame(direction: Direction) -> (Axis, i128) {
    match direction {
        Direction::PosX => (Axis::X, 1),
        Direction::NegX => (Axis::X, -1),
        Direction::PosY => (Axis::Y, 1),
        Direction::NegY => (Axis::Y, -1),
    }
}

/// How far an opening edge is from its start edge, along the host's axis.
pub(super) fn edge_shift(edge: OpeningEdge, dir: i128, width: i128) -> i128 {
    match edge {
        OpeningEdge::Start => 0,
        OpeningEdge::End => dir * width,
        OpeningEdge::Center => dir * half(width),
    }
}

impl<'d> Engine<'d> {
    pub(super) fn new(doc: &'d Document, tolerance: Length) -> Result<Self, SolveError> {
        let nodes: BTreeMap<Uuid, usize> = doc
            .nodes
            .keys()
            .enumerate()
            .map(|(i, id)| (*id, i + 1))
            .collect();
        let openings: BTreeMap<Uuid, usize> = doc
            .openings
            .keys()
            .enumerate()
            .map(|(i, id)| (*id, nodes.len() + 1 + i))
            .collect();
        let items: BTreeMap<Uuid, usize> = doc
            .occurrences
            .keys()
            .enumerate()
            .map(|(i, id)| (*id, nodes.len() + openings.len() + 1 + i))
            .collect();
        let n = nodes.len() + openings.len() + items.len() + 1;
        let mut engine = Engine {
            doc,
            tolerance: i128::from(tolerance.nanometers()),
            nodes,
            openings,
            items,
            axes: [Axis1::new(n), Axis1::new(n)],
        };
        for wall in doc.walls.values() {
            let a = engine.node(wall.node_a)?;
            let b = engine.node(wall.node_b)?;
            let (axis, _) = wall_frame(wall.direction);
            let ax = on_axis(&mut engine.axes, axis);
            if ax.relation(a, b).is_none() {
                ax.union(a, b, 0, Label::Wall);
            }
        }
        Ok(engine)
    }

    /// The variable and constant giving an item's center on `axis`.
    pub(super) fn item_center(&self, id: Uuid, axis: Axis) -> Result<(usize, i128), SolveError> {
        let o = self
            .doc
            .occurrences
            .get(&id)
            .ok_or(SolveError::UnknownEntity { id })?;
        let var = self
            .items
            .get(&id)
            .copied()
            .ok_or(SolveError::UnknownEntity { id })?;
        let crate::document::Placement::WallMounted { wall, side, .. } = &o.placement else {
            return Ok((var, 0));
        };
        let w = self
            .doc
            .walls
            .get(wall)
            .ok_or(SolveError::UnknownEntity { id: *wall })?;
        let (line_axis, sign) = wall_frame(w.direction);
        if axis != line_axis {
            return Ok((var, 0));
        }
        let set = self
            .doc
            .layer_sets
            .get(&w.layer_set)
            .ok_or(SolveError::UnknownEntity { id: w.layer_set })?;
        let total: i128 = set
            .layers
            .iter()
            .map(|l| i128::from(l.thickness.value.nanometers()))
            .sum();
        let left = i128::from(w.left_extent.value.nanometers());
        let (face, normal) = match side {
            WallSide::Left => (sign * left, sign),
            WallSide::Right => (-sign * (total - left), -sign),
        };
        let (sx, sy) = crate::items::world_size(self.doc, id).map_err(from_geometry)?;
        let depth = if axis == Axis::X { sx } else { sy };
        let min = if normal > 0 { face } else { face - depth };
        Ok((self.node(w.node_a)?, min + half(depth)))
    }

    /// An opening's variable, its host's along axis and direction, and its width.
    pub(super) fn opening(&self, id: Uuid) -> Result<(usize, Axis, i128, i128), SolveError> {
        let o = self
            .doc
            .openings
            .get(&id)
            .ok_or(SolveError::UnknownEntity { id })?;
        let host = self
            .doc
            .walls
            .get(&o.host)
            .ok_or(SolveError::UnknownEntity { id: o.host })?;
        let var = self
            .openings
            .get(&id)
            .copied()
            .ok_or(SolveError::UnknownEntity { id })?;
        let (along, dir) = along_frame(host.direction);
        Ok((var, along, dir, i128::from(o.width.value.nanometers())))
    }

    pub(super) fn node(&self, id: Uuid) -> Result<usize, SolveError> {
        self.nodes
            .get(&id)
            .copied()
            .ok_or(SolveError::UnknownEntity { id })
    }

    /// The variable and constant that give `r`'s coordinate on `axis`.
    pub(super) fn resolve(
        &self,
        r: &Reference,
        axis: Axis,
        constraint: Uuid,
    ) -> Result<(usize, i128), SolveError> {
        let wrong = SolveError::WrongAxis { constraint };
        match *r {
            Reference::Node { node } => Ok((self.node(node)?, 0)),
            Reference::Datum { datum } => {
                let d = self
                    .doc
                    .datums
                    .get(&datum)
                    .ok_or(SolveError::UnknownEntity { id: datum })?;
                let value = match (d.geometry, axis) {
                    (DatumGeometry::Point { x, .. }, Axis::X)
                    | (DatumGeometry::XLine { x }, Axis::X) => x,
                    (DatumGeometry::Point { y, .. }, Axis::Y)
                    | (DatumGeometry::YLine { y }, Axis::Y) => y,
                    _ => return Err(wrong),
                };
                Ok((0, i128::from(value.nanometers())))
            }
            Reference::WallCenter { wall } | Reference::WallFace { wall, .. } => {
                let w = self
                    .doc
                    .walls
                    .get(&wall)
                    .ok_or(SolveError::UnknownEntity { id: wall })?;
                let (line_axis, sign) = wall_frame(w.direction);
                if line_axis != axis {
                    return Err(wrong);
                }
                let set = self
                    .doc
                    .layer_sets
                    .get(&w.layer_set)
                    .ok_or(SolveError::UnknownEntity { id: w.layer_set })?;
                let t: Vec<i128> = set
                    .layers
                    .iter()
                    .map(|l| i128::from(l.thickness.value.nanometers()))
                    .collect();
                let total: i128 = t.iter().sum();
                let left = i128::from(w.left_extent.value.nanometers());
                let toward_left = match *r {
                    Reference::WallFace { side, boundary, .. } => {
                        let k = usize::try_from(boundary).unwrap_or(usize::MAX);
                        if k > t.len() {
                            return Err(SolveError::NoSuchBoundary { constraint });
                        }
                        match side {
                            WallSide::Left => left - t.iter().take(k).sum::<i128>(),
                            WallSide::Right => left - total + t.iter().rev().take(k).sum::<i128>(),
                        }
                    }
                    _ => left - half(total),
                };
                Ok((self.node(w.node_a)?, sign * toward_left))
            }
            Reference::OpeningEdge { opening, edge } => {
                let (var, along, dir, width) = self.opening(opening)?;
                if along != axis {
                    return Err(wrong);
                }
                Ok((var, edge_shift(edge, dir, width)))
            }
            Reference::ItemCenter { item } => self.item_center(item, axis),
            Reference::ItemEdge { item, side } => {
                let (var, c) = self.item_center(item, axis)?;
                let q = crate::items::rotation(self.doc, item).map_err(from_geometry)?;
                let (edge_axis, sign) = direction_axis(crate::items::side_direction(q, side));
                if edge_axis != axis {
                    return Err(wrong);
                }
                let (sx, sy) = crate::items::world_size(self.doc, item).map_err(from_geometry)?;
                let size = if axis == Axis::X { sx } else { sy };
                Ok((
                    var,
                    if sign > 0 {
                        c - half(size) + size
                    } else {
                        c - half(size)
                    },
                ))
            }
        }
    }

    /// The relation a constraint states, if Layer A solves it.
    pub(super) fn relation(
        &self,
        id: Uuid,
        c: &Constraint,
    ) -> Result<Option<Relation>, SolveError> {
        let rel = |a: &Reference, b: &Reference, axis: Axis| -> Result<Relation, SolveError> {
            let (va, ca) = self.resolve(a, axis, id)?;
            let (vb, cb) = self.resolve(b, axis, id)?;
            Ok(Relation {
                axis,
                a: va,
                b: vb,
                ca,
                cb,
            })
        };
        Ok(match &c.kind {
            ConstraintKind::Distance { a, b, axis, .. } | ConstraintKind::Align { a, b, axis } => {
                Some(rel(a, b, *axis)?)
            }
            ConstraintKind::Fixed {
                reference, axis, ..
            } => {
                let (v, cv) = self.resolve(reference, *axis, id)?;
                Some(Relation {
                    axis: *axis,
                    a: 0,
                    b: v,
                    ca: 0,
                    cb: cv,
                })
            }
            ConstraintKind::Equal { .. }
            | ConstraintKind::MinClearance { .. }
            | ConstraintKind::Diagonal { .. } => None,
        })
    }
}
