//! The echo text of a proposal (spec 9.4; Q-76).
//!
//! Every command renders as one canonical plain-language sentence, built
//! only from labels, names, directions and lengths in feet-inches-fractions,
//! never from ids. Naming (Q-76): a label where one exists (W-002, EQ-012);
//! otherwise a name in quotes with its kind (datum "West"); otherwise a
//! description from labeled or named things (`the door in W-002 at 3'-6"
//! from W-001 left face`, `node at (10'-0", 4'-0")`). Directions are axis
//! terms (`toward +X`); view-relative wording is the app's (9.3). Values
//! with source Proposed are marked `(Proposed)`.
//!
//! A move reads as the move, then the dimensions it sets and what moves
//! with it, so the user sees both the intent and what is committed.

use std::collections::{BTreeMap, BTreeSet};

use crate::acknowledge::AcknowledgeViolations;
use crate::asset::{PackageForm, package_form};
use crate::command::{Action, Command, DimensionTarget, Motion, SetConstraintValue};
use crate::create::{AddConstraint, CreateRoof, CreateWall, PlaceOccurrence};
use crate::delete::DeleteEntity;
use crate::document::{
    Authority, Axis, Boundary, ConstraintKind, ConstraintStatus, CoveringHost, CoveringKind,
    DatumGeometry, Direction, Document, Function, ItemSide, KnownDistance, Layer, LightKind,
    OpeningEdge, OpeningKind, Placement, Point, PropertyValue, Provenance, Reference, Source,
    Sourced, TileSize, VariantKind, ViolationKey, ViolationKind, WallSide, WallTop,
};
use crate::edit::{MoveOutcome, displacement, request_for};
use crate::identity::Uuid;
use crate::length::Length;
use crate::opening_size::SetOpeningSize;
use crate::operator::{ApplyOperator, RemoveOperator};
use crate::roof_edit::SetRoof;
use crate::room_edit::SetSpace;
use crate::rotate::RotateOccurrence;
use crate::split::{MergeWalls, SplitWall, WallEnd};
use crate::units::{ProjectUnit, format_length};
use crate::variant_slot::SetVariantSlot;

/// Beyond this nesting a referenced entity is named only by its kind, so a
/// cycle of references (an Equal naming itself) cannot recurse forever.
const MAX_DEPTH: u8 = 3;

/// Looks names up in the document before a command, then in the one after
/// it (for entities the command creates).
#[derive(Clone, Copy)]
struct Names<'a> {
    before: &'a Document,
    after: &'a Document,
}

/// The echo of `command`, which turns `before` into `after` (Q-76).
pub(crate) fn render(before: &Document, after: &Document, command: &Command) -> String {
    Names { before, after }.command(command)
}

/// The echo of a move resolved on `current`: the move, the dimensions it
/// sets, and what moves with it (Q-76 (b)).
pub(crate) fn move_entry(current: &Document, command: &Command, outcome: &MoveOutcome) -> String {
    let n = Names {
        before: current,
        after: current,
    };
    let head = n.command(command);
    match outcome {
        MoveOutcome::Edits { edits, moved, .. } => {
            let mut parts: Vec<String> = edits
                .iter()
                .map(|e| format!("set {}", n.dimension_change(e)))
                .collect();
            let names: BTreeSet<String> = moved.iter().map(|id| n.entity(*id, 0)).collect();
            if !names.is_empty() {
                let verb = if names.len() == 1 { "moves" } else { "move" };
                parts.push(format!("{} {verb} with it", join(names)));
            }
            if parts.is_empty() {
                head
            } else {
                format!("{head}: {}", parts.join("; "))
            }
        }
        MoveOutcome::Ambiguous { .. } => {
            format!("{head}: which dimension changes is not chosen")
        }
        MoveOutcome::Obstructed { fixed, .. } => {
            let names: BTreeSet<String> = fixed.iter().map(|id| n.entity(*id, 0)).collect();
            format!("{head}: blocked by Fixed {}", join(names))
        }
    }
}

/// Any entity of `before` or `after` as an echo names it; never by id.
pub(crate) fn name(before: &Document, after: &Document, id: Uuid) -> String {
    Names { before, after }.entity(id, 0)
}

/// The dimension `edit` sets, in the echo's words, and its value in `doc`.
pub(crate) fn dimension(doc: &Document, edit: &SetConstraintValue) -> (String, Option<Length>) {
    Names {
        before: doc,
        after: doc,
    }
    .dimension(edit)
}

/// A constraint of `doc`, or one proposed on it, in the echo's words:
/// `the distance from W-001 left face to W-003 right face along X` (Q-76).
pub fn describe_constraint(doc: &Document, kind: &ConstraintKind) -> String {
    Names {
        before: doc,
        after: doc,
    }
    .constraint(kind, 0)
}

/// One reference of `doc` in the echo's words: `W-001 left face`.
pub fn describe_reference(doc: &Document, reference: &Reference) -> String {
    Names {
        before: doc,
        after: doc,
    }
    .reference(reference, 0)
}

/// The echo of an undo or redo of commit `sequence`, or of `count` commits
/// from `first` to `last` when one step takes a whole group (T-323).
pub(crate) fn undo_redo(verb: &str, count: usize, first: Option<u64>, last: Option<u64>) -> String {
    match (count, first, last) {
        (2.., Some(a), Some(b)) => {
            format!("{verb} {count} commits: {} to {}", a.min(b), a.max(b))
        }
        (_, Some(s), _) => format!("{verb} commit {s}"),
        _ => format!("{verb} the last commit"),
    }
}

fn join(items: impl IntoIterator<Item = String>) -> String {
    items.into_iter().collect::<Vec<_>>().join(", ")
}

fn len(l: Length) -> String {
    format_length(l)
}

/// A length with `(Proposed)` after it when its source is Proposed.
fn sourced(s: &Sourced<Length>) -> String {
    format!("{}{}", len(s.value), proposed(s.source))
}

/// A tile size: one length for a square tile, else width by height.
fn tile(t: &TileSize) -> String {
    let marker = if t.authority == Authority::ProposedDefault {
        " (Proposed)"
    } else {
        ""
    };
    if t.width == t.height {
        format!("{}{marker}", len(t.width))
    } else {
        format!("{} by {}{marker}", len(t.width), len(t.height))
    }
}

fn proposed(source: Source) -> &'static str {
    if source == Source::Proposed {
        " (Proposed)"
    } else {
        ""
    }
}

fn point(p: &Point) -> String {
    format!("({}, {})", len(p.x), len(p.y))
}

fn known(k: &KnownDistance) -> String {
    format!(
        "{} between pixels ({}, {}) and ({}, {})",
        sourced(&k.distance),
        k.pixel_a.x,
        k.pixel_a.y,
        k.pixel_b.x,
        k.pixel_b.y
    )
}

/// `20'-0" between pixels (120, 88) and (2520, 88), toward +X from (0'-0",
/// 0'-0"); check 12'-0" between ..., residual 0'-1/4"`.
fn calibration(
    c: &KnownDistance,
    origin: &Point,
    heading: Direction,
    check: &Option<KnownDistance>,
) -> String {
    let mut text = format!(
        "{}, toward {} from {}",
        known(c),
        direction(heading),
        point(origin)
    );
    if let Some(k) = check {
        text.push_str(&format!("; check {}", known(k)));
        if let Ok(r) = crate::underlay::residual(c, k) {
            text.push_str(&format!(", residual {}", len(r)));
        }
    }
    text
}

fn axis(a: Axis) -> &'static str {
    match a {
        Axis::X => "X",
        Axis::Y => "Y",
    }
}

fn direction(d: Direction) -> &'static str {
    match d {
        Direction::PosX => "+X",
        Direction::NegX => "-X",
        Direction::PosY => "+Y",
        Direction::NegY => "-Y",
    }
}

/// `4" toward +X` for a signed displacement along `a`.
fn toward(a: Axis, d: Length) -> String {
    let n = d.nanometers();
    let sign = if n < 0 { "-" } else { "+" };
    let magnitude = Length::from_nanometers(n.checked_abs().unwrap_or(i64::MAX));
    format!("{} toward {sign}{}", len(magnitude), axis(a))
}

fn side(s: WallSide) -> &'static str {
    match s {
        WallSide::Left => "left",
        WallSide::Right => "right",
    }
}

fn opening_kind(k: OpeningKind) -> &'static str {
    match k {
        OpeningKind::Opening => "opening",
        OpeningKind::Door => "door",
        OpeningKind::Window => "window",
    }
}

fn anchor(e: OpeningEdge) -> &'static str {
    match e {
        OpeningEdge::Start => "start edge",
        OpeningEdge::End => "end edge",
        OpeningEdge::Center => "center",
    }
}

fn function(f: Function) -> &'static str {
    match f {
        Function::Existing => "existing",
        Function::New => "new",
        Function::Demolished => "demolished",
    }
}

/// An operator id as words: `ceiling_light_grid` is `ceiling light grid`.
fn operator_words(operator: &str) -> String {
    operator.replace('_', " ")
}

fn turns(n: u8) -> String {
    if n == 1 {
        "rotated 1 quarter turn".into()
    } else {
        format!("rotated {n} quarter turns")
    }
}

impl<'a> Names<'a> {
    fn get<T>(&self, pick: fn(&Document) -> &BTreeMap<Uuid, T>, id: Uuid) -> Option<&'a T> {
        pick(self.before)
            .get(&id)
            .or_else(|| pick(self.after).get(&id))
    }

    /// The first entity of a collection that `after` holds and `before` does not.
    fn created<T>(&self, pick: fn(&Document) -> &BTreeMap<Uuid, T>) -> Option<&'a T> {
        let before = pick(self.before);
        pick(self.after)
            .iter()
            .find(|(id, _)| !before.contains_key(id))
            .map(|(_, t)| t)
    }

    /// Any entity, by label, name or description; never by id.
    fn entity(&self, id: Uuid, depth: u8) -> String {
        if depth > MAX_DEPTH {
            return "another entity".into();
        }
        let d = depth.saturating_add(1);
        if let Some(w) = self.get(|x| &x.walls, id) {
            return w.label.to_string();
        }
        if let Some(o) = self.get(|x| &x.occurrences, id) {
            return o.label.to_string();
        }
        if let Some(x) = self.get(|x| &x.datums, id) {
            return format!("datum {:?}", x.name);
        }
        if let Some(x) = self.get(|x| &x.storeys, id) {
            return format!("storey {:?}", x.name);
        }
        if let Some(x) = self.get(|x| &x.spaces, id) {
            return format!("space {:?}", x.name);
        }
        if let Some(x) = self.get(|x| &x.materials, id) {
            return format!("material {:?}", x.name);
        }
        if let Some(x) = self.get(|x| &x.element_types, id) {
            return format!("type {:?}", x.name);
        }
        if let Some(x) = self.get(|x| &x.layer_sets, id) {
            return format!("layer set {:?}", x.name);
        }
        if let Some(x) = self.get(|x| &x.camera_bookmarks, id) {
            return format!("camera bookmark {:?}", x.name);
        }
        if self.get(|x| &x.openings, id).is_some() {
            return self.opening(id, depth);
        }
        if self.get(|x| &x.nodes, id).is_some() {
            return self.node(id);
        }
        if let Some(c) = self.get(|x| &x.constraints, id) {
            return self.constraint(&c.kind, d);
        }
        if let Some(x) = self.get(|x| &x.slabs, id) {
            let count =
                |doc: &Document| doc.slabs.values().filter(|s| s.storey == x.storey).count();
            return self.surface("slab", x.storey, &x.boundary, count, d);
        }
        if let Some(x) = self.get(|x| &x.ceilings, id) {
            let count = |doc: &Document| {
                doc.ceilings
                    .values()
                    .filter(|s| s.storey == x.storey)
                    .count()
            };
            return self.surface("ceiling", x.storey, &x.boundary, count, d);
        }
        if let Some(x) = self.get(|x| &x.roofs, id) {
            let count =
                |doc: &Document| doc.roofs.values().filter(|s| s.storey == x.storey).count();
            return self.surface("roof", x.storey, &x.footprint, count, d);
        }
        if let Some(x) = self.get(|x| &x.variant_slots, id) {
            return format!(
                "the {} slot of {}",
                variant_kind(x.kind),
                self.entity(x.owner, d)
            );
        }
        if let Some(x) = self.get(|x| &x.features, id) {
            return format!(
                "the {} on {}",
                operator_words(&x.operator),
                self.targets(&x.targets, d)
            );
        }
        if let Some(x) = self.get(|x| &x.coverings, id) {
            let kind = match x.kind {
                CoveringKind::Baseboard => "baseboard",
                CoveringKind::WallFinish => "wall finish",
                CoveringKind::FloorFinish => "floor finish",
            };
            return match x.host {
                CoveringHost::Wall { wall, side: s, .. } => {
                    format!("the {kind} on {} {} face", self.entity(wall, d), side(s))
                }
                CoveringHost::Slab { slab } => format!("the {kind} on {}", self.entity(slab, d)),
            };
        }
        if self.get(|x| &x.assets, id).is_some() {
            return "an asset".into();
        }
        if let Some(x) = self.get(|x| &x.underlays, id) {
            return format!("underlay {:?}", x.name);
        }
        if id == self.before.project.id {
            return format!("project {:?}", self.before.project.name);
        }
        if id == self.before.building.id {
            return format!("building {:?}", self.before.building.name);
        }
        "an unknown entity".into()
    }

    /// `the slab on storey "Ground"`, with where it lies when the storey has more than one.
    fn surface(
        &self,
        kind: &str,
        storey: Uuid,
        boundary: &Boundary,
        count: impl Fn(&Document) -> usize,
        depth: u8,
    ) -> String {
        let base = format!("the {kind} on {}", self.entity(storey, depth));
        if count(self.before).max(count(self.after)) <= 1 {
            return base;
        }
        match boundary {
            Boundary::Explicit { points } => match points.first() {
                Some(p) => format!("{base} from {}", point(p)),
                None => base,
            },
            _ => format!("{base} over {}", self.boundary(boundary, depth)),
        }
    }

    fn node(&self, id: Uuid) -> String {
        match self.get(|x| &x.nodes, id) {
            Some(n) => format!("node at ({}, {})", len(n.x), len(n.y)),
            None => "an unknown node".into(),
        }
    }

    /// `the door in W-002 at 3'-6" from W-001 left face`; deeper, `the door in W-002`.
    fn opening(&self, id: Uuid, depth: u8) -> String {
        let Some(o) = self.get(|x| &x.openings, id) else {
            return "an unknown opening".into();
        };
        let d = depth.saturating_add(1);
        let base = format!("the {} in {}", opening_kind(o.kind), self.entity(o.host, d));
        if depth > 0 {
            return base;
        }
        let at = match o.anchor {
            OpeningEdge::Start => " at".to_string(),
            edge => format!(", {} at", anchor(edge)),
        };
        format!(
            "{base}{at} {} from {}",
            len(o.offset.value),
            self.reference(&o.reference, d)
        )
    }

    fn reference(&self, r: &Reference, depth: u8) -> String {
        let d = depth.saturating_add(1);
        match *r {
            Reference::Node { node } => self.node(node),
            Reference::WallFace {
                wall,
                side: s,
                boundary,
            } => {
                if boundary == 0 {
                    format!("{} {} face", self.entity(wall, d), side(s))
                } else {
                    format!(
                        "{} layer boundary {boundary} from the {} face",
                        self.entity(wall, d),
                        side(s)
                    )
                }
            }
            Reference::WallCenter { wall } => format!("{} center", self.entity(wall, d)),
            Reference::OpeningEdge { opening, edge } => {
                format!("the {} of {}", anchor(edge), self.opening(opening, d))
            }
            Reference::ItemEdge { item, side: s } => {
                let s = match s {
                    ItemSide::Front => "front",
                    ItemSide::Back => "back",
                    ItemSide::Left => "left side",
                    ItemSide::Right => "right side",
                };
                format!("the {s} of {}", self.entity(item, d))
            }
            Reference::ItemCenter { item } => format!("{} center", self.entity(item, d)),
            Reference::Datum { datum } => self.entity(datum, d),
        }
    }

    fn constraint(&self, kind: &ConstraintKind, depth: u8) -> String {
        let d = depth.saturating_add(1);
        match kind {
            ConstraintKind::Distance { a, b, axis: x, .. } => format!(
                "the distance from {} to {} along {}",
                self.reference(a, d),
                self.reference(b, d),
                axis(*x)
            ),
            ConstraintKind::Align { a, b, axis: x } => format!(
                "the alignment of {} and {} on {}",
                self.reference(a, d),
                self.reference(b, d),
                axis(*x)
            ),
            ConstraintKind::Equal { first, second } => format!(
                "the equality of {} and {}",
                self.entity(*first, d),
                self.entity(*second, d)
            ),
            ConstraintKind::Fixed {
                reference, axis: x, ..
            } => format!(
                "the position of {} on {}",
                self.reference(reference, d),
                axis(*x)
            ),
            ConstraintKind::MinClearance { object, other, .. } => format!(
                "the minimum clearance between {} and {}",
                self.entity(*object, d),
                self.entity(*other, d)
            ),
            ConstraintKind::Diagonal { a, b, .. } => format!(
                "the diagonal from {} to {}",
                self.point_ref(a, d),
                self.point_ref(b, d)
            ),
        }
    }

    /// A diagonal's end: the two references that meet there.
    fn point_ref(&self, p: &crate::document::PointRef, depth: u8) -> String {
        format!(
            "the corner of {} and {}",
            self.reference(&p.x, depth),
            self.reference(&p.y, depth)
        )
    }

    fn boundary(&self, b: &Boundary, depth: u8) -> String {
        match b {
            Boundary::Explicit { points } => {
                format!("the outline {}", join(points.iter().map(point)))
            }
            Boundary::FromSpace { space } => self.entity(*space, depth),
            Boundary::FromSpaces { spaces } => join(spaces.iter().map(|s| self.entity(*s, depth))),
        }
    }

    fn layers(&self, layers: &[Layer]) -> String {
        join(layers.iter().map(|l| {
            let core = if l.core { " (core)" } else { "" };
            format!(
                "{} {}{core}",
                sourced(&l.thickness),
                self.entity(l.material, 1)
            )
        }))
    }

    /// `the distance from ... from 10'-0" to 11'-0"`: one dimension and its new value.
    fn dimension_change(&self, e: &SetConstraintValue) -> String {
        let mark = e.source.map_or("", proposed);
        match self.dimension(e) {
            (what, Some(old)) => format!("{what} from {} to {}{mark}", len(old), len(e.value)),
            (what, None) => format!("{what} to {}{mark}", len(e.value)),
        }
    }

    /// The dimension `e` sets, in words, and its value before.
    fn dimension(&self, e: &SetConstraintValue) -> (String, Option<Length>) {
        match e.target {
            DimensionTarget::Constraint { constraint } => {
                match self.get(|x| &x.constraints, constraint) {
                    Some(c) => {
                        let old = match c.kind {
                            ConstraintKind::Distance { value, .. }
                            | ConstraintKind::Fixed { value, .. }
                            | ConstraintKind::MinClearance { value, .. }
                            | ConstraintKind::Diagonal { value, .. } => Some(value),
                            _ => None,
                        };
                        (self.constraint(&c.kind, 0), old)
                    }
                    None => ("an unknown dimension".to_string(), None),
                }
            }
            DimensionTarget::OpeningOffset { opening } => {
                match self.get(|x| &x.openings, opening) {
                    Some(o) => (
                        format!(
                            "the offset of {} from {}",
                            self.opening(opening, 1),
                            self.reference(&o.reference, 1)
                        ),
                        Some(o.offset.value),
                    ),
                    None => ("the offset of an unknown opening".to_string(), None),
                }
            }
            DimensionTarget::OccurrenceOffset { occurrence } => {
                let name = self.entity(occurrence, 0);
                match self
                    .get(|x| &x.occurrences, occurrence)
                    .map(|o| &o.placement)
                {
                    Some(Placement::WallMounted {
                        reference, offset, ..
                    }) => (
                        format!("the offset of {name} from {}", self.reference(reference, 1)),
                        Some(offset.value),
                    ),
                    _ => (format!("the offset of {name}"), None),
                }
            }
            DimensionTarget::NodeCoordinate { node, axis: a } => {
                let old = self.get(|x| &x.nodes, node).map(|n| match a {
                    Axis::X => n.x,
                    Axis::Y => n.y,
                });
                (
                    format!("the {} coordinate of {}", axis(a), self.node(node)),
                    old,
                )
            }
            DimensionTarget::OccurrenceCoordinate {
                occurrence,
                axis: a,
            } => {
                let old = match self
                    .get(|x| &x.occurrences, occurrence)
                    .map(|o| &o.placement)
                {
                    Some(Placement::Floor { x, y, .. } | Placement::CeilingMounted { x, y }) => {
                        Some(match a {
                            Axis::X => x.value,
                            Axis::Y => y.value,
                        })
                    }
                    _ => None,
                };
                (
                    format!(
                        "the {} coordinate of {} center",
                        axis(a),
                        self.entity(occurrence, 0)
                    ),
                    old,
                )
            }
        }
    }

    /// `Move W-002 center 1'-0" toward +X`, with a target, its edit pick and absorbers.
    fn movement(
        &self,
        action: &Action,
        subject: Moved<'_>,
        motion: Motion,
        edit: Option<Uuid>,
        absorb: &[Uuid],
    ) -> String {
        let Moved {
            name: subject,
            axis: fallback_axis,
            target_of,
        } = subject;
        let measured = request_for(self.before, action)
            .and_then(Result::ok)
            .and_then(|req| displacement(self.before, &req).ok().map(|d| (req.axis, d)));
        let ax = measured.map(|(a, _)| a).or(fallback_axis);
        let mut text = format!("Move {subject}");
        match (motion, measured) {
            (Motion::Delta { delta, .. }, _) => match ax {
                Some(a) => text.push_str(&format!(" {}", toward(a, delta))),
                None => text.push_str(&format!(" by {}", len(delta))),
            },
            (Motion::Target { target, .. }, Some((a, d))) => text.push_str(&format!(
                " {}, {target_of}to {} = {}",
                toward(a, d),
                axis(a),
                len(target)
            )),
            (Motion::Target { target, .. }, None) => match ax {
                Some(a) => text.push_str(&format!(" {target_of}to {} = {}", axis(a), len(target))),
                None => text.push_str(&format!(" {target_of}to {}", len(target))),
            },
        }
        text.push_str(motion.source().map_or("", proposed));
        if let Some(e) = edit {
            text.push_str(&format!(", changing {}", self.entity(e, 0)));
        }
        if !absorb.is_empty() {
            text.push_str(&format!(
                ", absorbed by {}",
                join(absorb.iter().map(|a| self.entity(*a, 0)))
            ));
        }
        text
    }

    fn placement(&self, p: &Placement) -> String {
        match p {
            Placement::Floor {
                x,
                y,
                rotation,
                elevation,
            } => {
                let r = if rotation.turns() == 0 {
                    String::new()
                } else {
                    format!(", {}", turns(rotation.turns()))
                };
                format!(
                    "on the floor at ({}, {}){r}, elevation {}",
                    sourced(x),
                    sourced(y),
                    sourced(elevation)
                )
            }
            Placement::WallMounted {
                wall,
                side: s,
                reference,
                offset,
                elevation,
            } => format!(
                "on the {} side of {}, {} from {}, elevation {}",
                side(*s),
                self.entity(*wall, 1),
                sourced(offset),
                self.reference(reference, 1),
                sourced(elevation)
            ),
            Placement::CeilingMounted { x, y } => {
                format!("on the ceiling at ({}, {})", sourced(x), sourced(y))
            }
        }
    }

    fn command(&self, command: &Command) -> String {
        match &command.action {
            Action::CreateNode(a) => format!("Create a node at ({}, {})", len(a.x), len(a.y)),
            Action::CreateWall(a) => self.create_wall(a),
            Action::SplitWall(a) => self.split(a),
            Action::MergeWalls(a) => self.merge(a),
            Action::SetWallLayers(a) => format!(
                "Set the layers of {} to {}; left extent {}",
                self.entity(a.wall, 0),
                self.layers(&a.layers),
                sourced(&a.left_extent)
            ),
            Action::MoveWall(m) => self.movement(
                &command.action,
                Moved {
                    name: self.reference(&m.reference, 0),
                    axis: self.get(|x| &x.walls, m.wall).map(|w| match w.direction {
                        Direction::PosX | Direction::NegX => Axis::Y,
                        Direction::PosY | Direction::NegY => Axis::X,
                    }),
                    target_of: "",
                },
                m.motion,
                m.edit,
                &m.absorb,
            ),
            Action::CreateOpening(a) => {
                let centered = a.centered
                    || matches!(a.reference, Reference::WallCenter { wall } if wall == a.host);
                let mut text = if centered {
                    format!(
                        "Create a {} in {}, centered on {}",
                        opening_kind(a.kind),
                        self.entity(a.host, 0),
                        self.entity(a.host, 0)
                    )
                } else {
                    format!(
                        "Create a {} in {}, {} {} from {}",
                        opening_kind(a.kind),
                        self.entity(a.host, 0),
                        anchor(a.anchor),
                        sourced(&a.offset),
                        self.reference(&a.reference, 0)
                    )
                };
                if let Some(w) = &a.width {
                    text.push_str(&format!(", width {}", sourced(w)));
                }
                if let Some(h) = &a.height {
                    text.push_str(&format!(", height {}", sourced(h)));
                }
                if let Some(s) = &a.sill {
                    text.push_str(&format!(", sill {}", sourced(s)));
                }
                text
            }
            Action::MoveOpening(m) => self.movement(
                &command.action,
                Moved {
                    name: self.opening(m.opening, 0),
                    axis: None,
                    target_of: "start edge ",
                },
                m.motion,
                m.edit,
                &m.absorb,
            ),
            Action::PlaceOccurrence(a) => self.place_occurrence(a),
            Action::MoveOccurrence(m) => self.movement(
                &command.action,
                Moved {
                    name: format!("{} center", self.entity(m.occurrence, 0)),
                    axis: Some(m.axis),
                    target_of: "",
                },
                m.motion,
                m.edit,
                &m.absorb,
            ),
            Action::RotateOccurrence(a) => self.rotate(a),
            Action::DeleteEntity(a) => self.delete(a),
            Action::AddConstraint(a) => self.add_constraint(a),
            Action::RemoveConstraint(r) => self.remove_constraint(r.constraint),
            Action::SetConstraintValue(e) => {
                let status = match e.status {
                    Some(ConstraintStatus::Driving) => ", as driving",
                    Some(ConstraintStatus::Reference) => ", as reference",
                    None => "",
                };
                format!("Set {}{status}", self.dimension_change(e))
            }
            Action::AcknowledgeViolations(a) => self.acknowledge(a),
            Action::SetOpeningSize(a) => self.opening_size(a),
            Action::SetSpace(a) => self.set_space(a),
            Action::SetSlab(a) => {
                self.set_surface(a.slab, a.thickness, a.elevation, a.spaces.as_deref())
            }
            Action::SetCeiling(a) => self.set_surface(a.ceiling, a.thickness, a.elevation, None),
            Action::SetRoof(a) => self.set_roof(a),
            Action::SetVariantSlot(a) => self.set_variant_slot(a),
            Action::SetWallTop(a) => {
                let was = self
                    .before
                    .walls
                    .get(&a.wall)
                    .map(|w| format!(" (was {})", self.top_text(&w.top)))
                    .unwrap_or_default();
                format!(
                    "Set the top of {} to {}{was}",
                    self.entity(a.wall, 0),
                    self.top_text(&a.top)
                )
            }
            Action::SetStorey(a) => {
                let values = format!(
                    "elevation {}, floor to floor {}, ceiling height {}",
                    sourced(&a.elevation),
                    sourced(&a.floor_to_floor),
                    sourced(&a.default_ceiling_height)
                );
                match a.storey.and_then(|id| self.before.storeys.get(&id)) {
                    None => format!("Create storey {:?}: {values}", a.name),
                    Some(old) if old.name == a.name => {
                        format!("Set storey {:?}: {values}", a.name)
                    }
                    Some(old) => format!("Set storey {:?}: name {:?}, {values}", old.name, a.name),
                }
            }
            Action::ApplyOperator(a) => self.apply_operator(a),
            Action::RemoveOperator(a) => self.remove_operator(a),
            Action::SetVariantSelection(a) => format!(
                "Select {} for {}",
                self.entity(a.selected, 0),
                self.entity(a.slot, 0)
            ),
            Action::SetProjectUnits(a) => format!(
                "Set the unit of bare numbers to {}",
                match a.default_unit {
                    ProjectUnit::Inches => "inches",
                    ProjectUnit::Feet => "feet",
                }
            ),
            Action::CreateDatum(a) => match a.geometry {
                DatumGeometry::Point { x, y } => {
                    format!("Create datum {:?} at ({}, {})", a.name, len(x), len(y))
                }
                DatumGeometry::XLine { x } => {
                    format!("Create datum {:?} on the line X = {}", a.name, len(x))
                }
                DatumGeometry::YLine { y } => {
                    format!("Create datum {:?} on the line Y = {}", a.name, len(y))
                }
            },
            Action::ImportMaterial(a) => {
                let carried = a.asset.may_package == Some(true)
                    && package_form(Some(&a.asset)) == PackageForm::Model;
                format!(
                    "Import material {:?} with its textures, tile size {}, license {:?}; {}",
                    a.name,
                    tile(&a.tile_size),
                    a.asset.license,
                    if carried {
                        "its texture files go into exports"
                    } else {
                        "its texture files stay out of exports (Proxy)"
                    }
                )
            }
            Action::CreateMaterial(a) => match &a.tile_size {
                Some(t) => format!("Create material {:?}, tile size {}", a.name, tile(t)),
                None => format!("Create material {:?}", a.name),
            },
            Action::CreateSpace(a) => {
                let mut text = format!(
                    "Create space {:?} on {} around {}",
                    a.name,
                    self.entity(a.storey, 0),
                    point(&a.seed)
                );
                if let Some(f) = &a.finishes {
                    for (what, m) in [
                        ("floor", f.floor),
                        ("wall", f.walls),
                        ("ceiling", f.ceiling),
                    ] {
                        if let Some(m) = m {
                            text.push_str(&format!(", {what} finish {}", self.entity(m, 0)));
                        }
                    }
                }
                text
            }
            Action::CreateSlab(a) => {
                self.create_surface("slab", a.storey, &a.boundary, &a.thickness, &a.elevation)
            }
            Action::CreateCeiling(a) => {
                self.create_surface("ceiling", a.storey, &a.boundary, &a.thickness, &a.elevation)
            }
            Action::CreateRoof(a) => self.create_roof(a),
            Action::CreateUnderlay(a) => format!(
                "Create underlay {:?} on {}: {}",
                a.name,
                self.entity(a.storey, 0),
                calibration(&a.calibration, &a.origin, a.heading, &a.check)
            ),
            Action::SetUnderlayCalibration(a) => format!(
                "Calibrate {}: {}",
                self.entity(a.underlay, 0),
                calibration(&a.calibration, &a.origin, a.heading, &a.check)
            ),
            Action::SetWallFunction(a) => {
                let was = self
                    .before
                    .walls
                    .get(&a.wall)
                    .map(|w| format!(" (was {})", function(w.function)))
                    .unwrap_or_default();
                format!(
                    "Mark {} {}{was}",
                    self.entity(a.wall, 0),
                    function(a.function)
                )
            }
            Action::CreateElementType(a) => format!(
                "Create type {:?}, {} wide, {} deep, {} high",
                a.name,
                len(a.declared_dimensions.width),
                len(a.declared_dimensions.depth),
                len(a.declared_dimensions.height)
            ),
        }
    }

    /// `the storey height`, `a height of 9'-0"` or `the underside of R-001`.
    fn top_text(&self, top: &WallTop) -> String {
        match top {
            WallTop::Storey => "the storey height".to_string(),
            WallTop::Height { height } => format!("a height of {}", sourced(height)),
            WallTop::Roof { roof } => format!("the underside of {}", self.entity(*roof, 0)),
        }
    }

    fn create_wall(&self, a: &CreateWall) -> String {
        let label = self
            .created(|x| &x.walls)
            .map_or_else(|| "a wall".to_string(), |w| format!("wall {}", w.label));
        let mut text = format!(
            "Create {label} on {} from {} to {}, toward {}, {}",
            self.entity(a.storey, 0),
            self.node(a.node_a),
            self.node(a.node_b),
            direction(a.direction),
            function(a.function)
        );
        match &a.layers {
            Some(l) => text.push_str(&format!("; layers {}", self.layers(l))),
            None => text.push_str("; catalog layers"),
        }
        if let Some(e) = &a.left_extent {
            text.push_str(&format!("; left extent {}", sourced(e)));
        }
        if let Some(b) = &a.base_offset {
            text.push_str(&format!("; base offset {}", sourced(b)));
        }
        match &a.top {
            None | Some(WallTop::Storey) => text.push_str("; top at the storey height"),
            Some(WallTop::Height { height }) => {
                text.push_str(&format!("; height {}", sourced(height)))
            }
            Some(WallTop::Roof { roof }) => {
                text.push_str(&format!("; top under {}", self.entity(*roof, 0)))
            }
        }
        if let Some(p) = a.join_priority.filter(|p| *p != 0) {
            text.push_str(&format!("; join priority {p}"));
        }
        text
    }

    fn place_occurrence(&self, a: &PlaceOccurrence) -> String {
        let label = self
            .created(|x| &x.occurrences)
            .map_or_else(|| "an item".to_string(), |o| o.label.to_string());
        let mut text = format!(
            "Place {label} ({}) on {}, {}",
            self.entity(a.element_type, 0),
            self.entity(a.storey, 0),
            self.placement(&a.placement)
        );
        if let Some(c) = &a.clearance {
            text.push_str(&format!(
                "; clearance front {}, back {}, left {}, right {}",
                sourced(&c.front),
                sourced(&c.back),
                sourced(&c.left),
                sourced(&c.right)
            ));
        }
        if a.fixed {
            text.push_str("; Fixed");
        }
        if a.overlap_allowed {
            text.push_str("; may overlap");
        }
        if let Some(l) = &a.light {
            let kind = match l.kind {
                LightKind::Point => "point",
                LightKind::Spot => "spot",
                LightKind::Rect => "rect",
            };
            text.push_str(&format!(
                "; {kind} light, {} lm{}, {} K{}",
                l.lumens.value,
                proposed(l.lumens.source),
                l.kelvin.value,
                proposed(l.kelvin.source)
            ));
        }
        text
    }

    /// `Remove the distance from ... along X (14'-6 1/2")`: the constraint
    /// as it was before, with its value (Q-82).
    /// `Resize the door in W-001 at 6'-0" from node at (0'-0", 0'-0"): width
    /// 3'-4" (was 3'-0"), sill 0'-2" (was 0'-0")`: only the sizes named, each
    /// with the value it replaces (Q-87).
    fn opening_size(&self, a: &SetOpeningSize) -> String {
        let old = self.before.openings.get(&a.opening);
        let part = |name: &str, new: Option<Length>, was: Option<Length>| {
            new.map(|n| match was {
                Some(w) => format!("{name} {} (was {})", len(n), len(w)),
                None => format!("{name} {}", len(n)),
            })
        };
        let parts: Vec<String> = [
            part("width", a.width, old.map(|o| o.width.value)),
            part("height", a.height, old.map(|o| o.height.value)),
            part("sill", a.sill, old.map(|o| o.sill.value)),
        ]
        .into_iter()
        .flatten()
        .collect();
        format!("Resize {}: {}", self.entity(a.opening, 0), parts.join(", "))
    }

    /// `Edit space "Shop": name "Office" (was "Shop"), seed (5'-0", 4'-0")
    /// (was (4'-0", 4'-0"))`: only the fields named (Q-89).
    /// `Edit the roof on storey "Ground" over ...: pitch 4:12 (was 3:12
    /// (Proposed)), thickness 0'-8" (was 0'-6" (Proposed))`: only the fields
    /// named (DEC-23). The overhang is one distance for every edge.
    fn set_roof(&self, a: &SetRoof) -> String {
        let old = self.before.roofs.get(&a.roof);
        let with = |name: &str, new: Length, was: Option<String>| match was {
            Some(w) => format!("{name} {} (was {w})", len(new)),
            None => format!("{name} {}", len(new)),
        };
        let mut parts = Vec::new();
        if let Some(v) = a.high_edge_height {
            parts.push(with(
                "high edge",
                v,
                old.map(|r| sourced(&r.high_edge_height)),
            ));
        }
        if let Some(v) = a.low_edge_height {
            parts.push(with(
                "low edge",
                v,
                old.map(|r| r.low_edge_height.as_ref().map_or("not set".into(), sourced)),
            ));
        }
        if let Some(p) = a.pitch {
            let was = old.map(|r| {
                r.pitch.as_ref().map_or("not set".to_string(), |w| {
                    format!("{}:{}{}", w.value.rise, w.value.run, proposed(w.source))
                })
            });
            parts.push(match was {
                Some(w) => format!("pitch {}:{} (was {w})", p.rise, p.run),
                None => format!("pitch {}:{}", p.rise, p.run),
            });
        }
        if let Some(v) = a.overhang {
            parts.push(with(
                "overhang",
                v,
                old.map(|r| {
                    let o = &r.overhang;
                    if [&o.neg_x, &o.pos_y, &o.neg_y]
                        .iter()
                        .all(|e| **e == o.pos_x)
                    {
                        sourced(&o.pos_x)
                    } else {
                        "different on each edge".to_string()
                    }
                }),
            ));
        }
        if let Some(v) = a.thickness {
            parts.push(with("thickness", v, old.map(|r| sourced(&r.thickness))));
        }
        if let Some(v) = a.fascia_depth {
            parts.push(with(
                "fascia depth",
                v,
                old.map(|r| sourced(&r.fascia_depth)),
            ));
        }
        if let Some(slots) = &a.material_slots {
            for (name, material) in slots {
                let was = old.and_then(|r| r.material_slots.get(name).copied());
                parts.push(format!(
                    "{name} {} (was {})",
                    self.entity(*material, 0),
                    self.material_or_none(was)
                ));
            }
            if slots.is_empty() {
                parts.push("no materials".to_string());
            }
        }
        format!("Edit {}: {}", self.entity(a.roof, 0), parts.join(", "))
    }

    fn material_or_none(&self, id: Option<Uuid>) -> String {
        id.map_or_else(|| "none".to_string(), |id| self.entity(id, 0))
    }

    /// `Offer material "Oak" or material "Ash" on W-001, showing material
    /// "Oak"`, or the removal of those options (DEC-50).
    fn set_variant_slot(&self, a: &SetVariantSlot) -> String {
        let owner = self.entity(a.owner, 0);
        let Some(selected) = a.selected else {
            return format!("Remove the material options of {owner}");
        };
        let options: Vec<String> = a.options.iter().map(|m| self.entity(*m, 0)).collect();
        format!(
            "Offer {} on {owner}, showing {}",
            options.join(" or "),
            self.entity(selected, 0)
        )
    }

    fn set_space(&self, a: &SetSpace) -> String {
        let old = self.before.spaces.get(&a.space);
        let mut parts = Vec::new();
        if let Some(n) = &a.name {
            parts.push(match old {
                Some(o) => format!("name {:?} (was {:?})", n.trim(), o.name),
                None => format!("name {:?}", n.trim()),
            });
        }
        if let Some(s) = &a.seed {
            parts.push(match old {
                Some(o) => format!("seed {} (was {})", point(s), point(&o.seed)),
                None => format!("seed {}", point(s)),
            });
        }
        if let Some(f) = &a.finishes {
            let was = old.map(|o| &o.finishes);
            for (name, new, was) in [
                ("floor finish", f.floor, was.and_then(|w| w.floor)),
                ("wall finish", f.walls, was.and_then(|w| w.walls)),
                ("ceiling finish", f.ceiling, was.and_then(|w| w.ceiling)),
            ] {
                if new != was {
                    parts.push(format!(
                        "{name} {} (was {})",
                        self.material_or_none(new),
                        self.material_or_none(was)
                    ));
                }
            }
        }
        format!("Edit {}: {}", self.entity(a.space, 0), parts.join(", "))
    }

    /// `Edit slab at 1 on storey "Ground" ...: thickness 6" (was 4"
    /// (Proposed))`: only the fields named, for a slab or a ceiling (Q-89).
    fn set_surface(
        &self,
        id: Uuid,
        thickness: Option<Length>,
        elevation: Option<Length>,
        spaces: Option<&[Uuid]>,
    ) -> String {
        let (was_t, was_e) = match (self.before.slabs.get(&id), self.before.ceilings.get(&id)) {
            (Some(s), _) => (Some(s.thickness.clone()), Some(s.elevation.clone())),
            (None, Some(c)) => (Some(c.thickness.clone()), self.before.ceiling_elevation(c)),
            (None, None) => (None, None),
        };
        let part = |name: &str, new: Option<Length>, was: Option<Sourced<Length>>| {
            new.map(|n| match was {
                Some(w) => format!("{name} {} (was {})", len(n), sourced(&w)),
                None => format!("{name} {}", len(n)),
            })
        };
        let parts: Vec<String> = [
            part("thickness", thickness, was_t),
            part("elevation", elevation, was_e),
        ]
        .into_iter()
        .flatten()
        .chain(spaces.map(|new| self.slab_spaces(id, new)))
        .collect();
        format!("Edit {}: {}", self.entity(id, 0), parts.join(", "))
    }

    /// `covers space "Den", space "Shop" (was space "Shop")`: a slab's spaces, as named by the
    /// command and as they were (DEC-24).
    fn slab_spaces(&self, id: Uuid, new: &[Uuid]) -> String {
        let names = |ids: &[Uuid]| {
            let mut names: Vec<String> = ids.iter().map(|s| self.entity(*s, 0)).collect();
            names.sort();
            names.dedup();
            names.join(", ")
        };
        match self.before.slabs.get(&id).map(|s| &s.boundary) {
            Some(Boundary::FromSpaces { spaces }) => {
                format!("covers {} (was {})", names(new), names(spaces))
            }
            _ => format!("covers {}", names(new)),
        }
    }

    /// `Accept overlap of EQ-004 and W-002` (Q-86 (1)(a)); a withdrawal
    /// reads `Withdraw acceptance of ...`. Several keys are joined by `; `.
    fn acknowledge(&self, a: &AcknowledgeViolations) -> String {
        let keys: Vec<String> = a.keys.iter().map(|k| self.violation(k)).collect();
        let verb = if a.acknowledged {
            "Accept"
        } else {
            "Withdraw acceptance of"
        };
        format!("{verb} {}", keys.join("; "))
    }

    /// A violation in words: its kind and the entities it names, sorted by name.
    fn violation(&self, key: &ViolationKey) -> String {
        let mut names: Vec<String> = key.entities.iter().map(|id| self.entity(*id, 0)).collect();
        names.sort();
        let names = match names.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
            None => "nothing".into(),
        };
        match key.kind {
            ViolationKind::WallLength => format!("the non-positive length of {names}"),
            ViolationKind::WallOverlap | ViolationKind::OccurrenceOverlap => {
                format!("overlap of {names}")
            }
            ViolationKind::OpeningOutsideHost => format!("{names} not fully inside its host"),
            ViolationKind::SpaceOutline | ViolationKind::SlabOutline => {
                format!("the outline of {names}")
            }
            ViolationKind::RoofDefinition => format!("the definition of {names}"),
            ViolationKind::ClearanceZone => format!("blocked clearance of {names}"),
            ViolationKind::MinClearance => format!("unmet {names}"),
            ViolationKind::WallTop => format!("the top of {names}"),
        }
    }

    fn remove_constraint(&self, id: Uuid) -> String {
        match self.get(|x| &x.constraints, id) {
            Some(_) => format!("Remove {}", self.removed(id)),
            None => "Remove an unknown constraint".into(),
        }
    }

    /// An entity as a removal names it: a constraint with its value.
    fn removed(&self, id: Uuid) -> String {
        match self.get(|x| &x.constraints, id) {
            Some(c) => {
                let value = match c.kind {
                    ConstraintKind::Distance { value, .. }
                    | ConstraintKind::Fixed { value, .. }
                    | ConstraintKind::MinClearance { value, .. }
                    | ConstraintKind::Diagonal { value, .. } => format!(" ({})", len(value)),
                    _ => String::new(),
                };
                format!("{}{value}", self.constraint(&c.kind, 0))
            }
            None => self.entity(id, 0),
        }
    }

    /// Openings and wall-mounted occurrences whose wall changed, by name.
    fn rehosted(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for (id, o) in &self.before.openings {
            if self
                .after
                .openings
                .get(id)
                .is_some_and(|x| x.host != o.host)
            {
                names.push(self.entity(*id, 0));
            }
        }
        let wall = |p: &Placement| match p {
            Placement::WallMounted { wall, .. } => Some(*wall),
            _ => None,
        };
        for (id, o) in &self.before.occurrences {
            let moved = self
                .after
                .occurrences
                .get(id)
                .is_some_and(|x| wall(&x.placement) != wall(&o.placement));
            if moved {
                names.push(self.entity(*id, 0));
            }
        }
        names.sort();
        names
    }

    /// The targets of a feature, by name, in id order.
    fn targets(&self, targets: &[Uuid], depth: u8) -> String {
        let mut ids = targets.to_vec();
        ids.sort();
        ids.dedup();
        join(ids.into_iter().map(|t| self.entity(t, depth)))
    }

    /// One parameter value: a length in feet-inches, an entity by name, or
    /// the plain value.
    fn parameter(&self, value: &PropertyValue) -> String {
        match value {
            PropertyValue::Length(l) => len(*l),
            PropertyValue::Integer(i) => i.to_string(),
            PropertyValue::Boolean(b) => b.to_string(),
            PropertyValue::String(s) => {
                let id = serde_json::from_value::<Uuid>(serde_json::Value::String(s.clone())).ok();
                let name = id.and_then(|id| {
                    self.get(|x| &x.materials, id)
                        .map(|m| &m.name)
                        .or_else(|| self.get(|x| &x.element_types, id).map(|t| &t.name))
                });
                match name {
                    Some(name) => format!("{name:?}"),
                    None => s.clone(),
                }
            }
        }
    }

    /// `Apply baseboard to W-001, W-002: height 0'-4" (Proposed), side both
    /// (Proposed)`: the parameters as the feature stores them (Q-85 (7)).
    fn apply_operator(&self, a: &ApplyOperator) -> String {
        let feature = self.created(|x| &x.features);
        let (parameters, proposed) = match feature {
            Some(f) => (&f.parameters, f.proposed.as_slice()),
            None => (&a.parameters, &[][..]),
        };
        let list = join(parameters.iter().map(|(name, value)| {
            let mark = if proposed.contains(name) {
                " (Proposed)"
            } else {
                ""
            };
            format!("{} {}{mark}", name.replace('_', " "), self.parameter(value))
        }));
        let head = format!(
            "Apply {} to {}",
            operator_words(&a.operator),
            self.targets(&a.targets, 0)
        );
        if list.is_empty() {
            head
        } else {
            format!("{head}: {list}")
        }
    }

    /// `Remove the baseboard on W-001 and its 2 derived items`.
    fn remove_operator(&self, a: &RemoveOperator) -> String {
        let Some(f) = self.before.features.get(&a.feature) else {
            return "Remove an operator".into();
        };
        let n = f.children.len();
        let items = if n == 1 { "item" } else { "items" };
        format!(
            "Remove the {} on {} and its {n} derived {items}",
            operator_words(&f.operator),
            self.targets(&f.targets, 0)
        )
    }

    /// `Rotate EQ-001 180° about its center at (8'-0", 4'-0"); set the
    /// distance ... from 2'-0" to 4'-0"`, or `...: blocked by Fixed EQ-001`
    /// (Q-85 (6)(a)).
    fn rotate(&self, a: &RotateOccurrence) -> String {
        let name = self.entity(a.occurrence, 0);
        let how = match a.turns.turns() {
            1 => "90° counterclockwise",
            2 => "180°",
            _ => "90° clockwise",
        };
        let mut text = format!("Rotate {name} {how}");
        let Some(o) = self.get(|x| &x.occurrences, a.occurrence) else {
            return text;
        };
        text.push_str(&format!(
            " about its center at ({}, {})",
            len(o.center.x),
            len(o.center.y)
        ));
        if o.fixed {
            text.push_str(&format!(": blocked by Fixed {name}"));
            return text;
        }
        let value = |k: &ConstraintKind| match k {
            ConstraintKind::Distance { value, .. } | ConstraintKind::Fixed { value, .. } => {
                Some(*value)
            }
            _ => None,
        };
        let mut sets: Vec<String> = self
            .before
            .constraints
            .iter()
            .filter_map(|(id, c)| {
                let old = value(&c.kind)?;
                let next = self.after.constraints.get(id)?;
                let new = value(&next.kind)?;
                (new != old).then(|| {
                    let derived = if next.source == Source::Derived && c.source != Source::Derived {
                        " (now Derived: off the 1/16 in grid)"
                    } else {
                        ""
                    };
                    format!(
                        "set {} from {} to {}{derived}",
                        self.constraint(&c.kind, 0),
                        len(old),
                        len(new)
                    )
                })
            })
            .collect();
        sets.sort();
        for set in sets {
            text.push_str(&format!("; {set}"));
        }
        text
    }

    /// `Split W-003 at 6'-0" from node at (...); new wall W-004 from node
    /// at (...) to node at (...); moves EQ-001 to W-004` (Q-85 (4)(a)).
    fn split(&self, a: &SplitWall) -> String {
        let Some(w) = self.get(|x| &x.walls, a.wall) else {
            return "Split an unknown wall".into();
        };
        let end = match a.from {
            WallEnd::NodeA => w.node_a,
            WallEnd::NodeB => w.node_b,
        };
        let mut text = format!(
            "Split {} at {} from {}",
            w.label,
            len(a.offset),
            self.node(end)
        );
        let Some(new) = self.created(|x| &x.walls) else {
            return text;
        };
        text.push_str(&format!(
            "; new wall {} from {} to {}",
            new.label,
            self.node(new.node_a),
            self.node(new.node_b)
        ));
        let moved = self.rehosted();
        if !moved.is_empty() {
            text.push_str(&format!("; moves {} to {}", join(moved), new.label));
        }
        text.push_str(&self.derived_offsets());
        // A drawn split keeps a dimension only to hold these (T-253).
        let held = self.measured_from_new_node();
        if !a.keep_length && !held.is_empty() {
            text.push_str(&format!(
                "; keeps the {} dimension to the new node so that {}, now measured from it, cannot move",
                len(a.offset),
                join(held)
            ));
        }
        text
    }

    /// Openings and wall-mounted occurrences measured from a node this
    /// command made, by name.
    fn measured_from_new_node(&self) -> Vec<String> {
        let new = |r: &Reference| matches!(r, Reference::Node { node } if !self.before.nodes.contains_key(node));
        let openings = self.before.openings.keys().filter(|id| {
            self.after
                .openings
                .get(id)
                .is_some_and(|o| new(&o.reference))
        });
        let occurrences = self.before.occurrences.keys().filter(|id| {
            self.after.occurrences.get(id).is_some_and(|o| {
                matches!(&o.placement, Placement::WallMounted { reference, .. } if new(reference))
            })
        });
        let mut names: Vec<String> = openings
            .chain(occurrences)
            .map(|id| self.entity(*id, 0))
            .collect();
        names.sort();
        names
    }

    /// `Merge W-003 and W-004 into W-003: also removes node at (...), the
    /// distance ... (6'-0"); moves ... to W-003` (Q-85 (5)(a)).
    fn merge(&self, a: &MergeWalls) -> String {
        let mut walls: Vec<_> = a
            .walls
            .iter()
            .filter_map(|id| self.get(|x| &x.walls, *id).map(|w| (w.label.clone(), *id)))
            .collect();
        walls.sort();
        let [(first, _), (second, gone)] = &walls[..] else {
            return "Merge walls".into();
        };
        let mut text = format!("Merge {first} and {second}");
        if self.after.walls.contains_key(gone) {
            return text;
        }
        text.push_str(&format!(" into {first}"));
        let mut removed: Vec<String> = self
            .before
            .nodes
            .keys()
            .filter(|id| !self.after.nodes.contains_key(*id))
            .chain(
                self.before
                    .constraints
                    .keys()
                    .filter(|id| !self.after.constraints.contains_key(*id)),
            )
            .map(|id| self.removed(*id))
            .collect();
        removed.sort();
        let mut parts = Vec::new();
        if !removed.is_empty() {
            parts.push(format!("also removes {}", join(removed)));
        }
        let moved = self.rehosted();
        if !moved.is_empty() {
            parts.push(format!("moves {} to {first}", join(moved)));
        }
        if !parts.is_empty() {
            text.push_str(&format!(": {}", parts.join("; ")));
        }
        text.push_str(&self.derived_offsets());
        text
    }

    /// `; EQ-001's offset is now Derived at ~...` for each offset a split or
    /// merge rewrote off the 1/16 in grid (T-285), or an empty string.
    fn derived_offsets(&self) -> String {
        let offset = |d: &Document, id: &Uuid| -> Option<Sourced<Length>> {
            if let Some(o) = d.openings.get(id) {
                return Some(o.offset.clone());
            }
            match &d.occurrences.get(id)?.placement {
                Placement::WallMounted { offset, .. } => Some(offset.clone()),
                _ => None,
            }
        };
        let mut names: Vec<String> = self
            .before
            .openings
            .keys()
            .chain(self.before.occurrences.keys())
            .filter_map(|id| {
                let old = offset(self.before, id)?;
                let new = offset(self.after, id)?;
                (old.source != Source::Derived && new.source == Source::Derived).then(|| {
                    format!(
                        "{}'s offset is now Derived at {}",
                        self.entity(*id, 0),
                        len(new.value)
                    )
                })
            })
            .collect();
        names.sort();
        names.iter().map(|n| format!("; {n}")).collect()
    }

    /// `Delete W-003: also removes ...`: the requested entities, an existing
    /// wall with the Demolish hint, then every cascaded entity (Q-85 (2)(a),
    /// (3)(a)). Each list is sorted by its text.
    fn delete(&self, a: &DeleteEntity) -> String {
        let mut names: Vec<String> = a
            .entities
            .ids()
            .iter()
            .map(|id| {
                let name = self.removed(*id);
                let existing = self
                    .get(|x| &x.walls, *id)
                    .is_some_and(|w| w.function == Function::Existing);
                if existing {
                    format!("{name} (existing; Demolish keeps it on the plan as removed work)")
                } else {
                    name
                }
            })
            .collect();
        names.sort();
        let head = format!("Delete {}", names.join(", "));
        let Ok(d) = crate::delete::delete(self.before, a) else {
            return head;
        };
        let mut also: Vec<String> = d
            .removed
            .difference(a.entities.ids())
            .map(|id| self.removed(*id))
            .collect();
        also.sort();
        let mut parts = Vec::new();
        if !also.is_empty() {
            parts.push(format!("also removes {}", also.join(", ")));
        }
        let mut changed: Vec<String> = d.retargeted.iter().map(|id| self.entity(*id, 0)).collect();
        changed.sort();
        if !changed.is_empty() {
            parts.push(format!("{} loses targets", changed.join(", ")));
        }
        // A slab over several rooms keeps the rest of them (DEC-24).
        let mut shrunk: Vec<String> = d
            .shrunk
            .iter()
            .map(|(slab, spaces)| {
                let mut lost: Vec<String> = spaces.iter().map(|s| self.entity(*s, 0)).collect();
                lost.sort();
                format!("{} loses {}", self.entity(*slab, 0), lost.join(", "))
            })
            .collect();
        shrunk.sort();
        parts.extend(shrunk);
        if parts.is_empty() {
            head
        } else {
            format!("{head}: {}", parts.join("; "))
        }
    }

    fn add_constraint(&self, a: &AddConstraint) -> String {
        let mut text = match &a.kind {
            ConstraintKind::Distance {
                a: from,
                b: to,
                axis: x,
                value,
                tolerance,
            } => {
                let mut t = format!(
                    "Add the distance from {} to {} along {}: {}",
                    self.reference(from, 0),
                    self.reference(to, 0),
                    axis(*x),
                    len(*value)
                );
                if let Some(tol) = tolerance {
                    t.push_str(&format!(", tolerance {}", len(*tol)));
                }
                t
            }
            ConstraintKind::Align {
                a: p,
                b: q,
                axis: x,
            } => format!(
                "Align {} and {} on {}",
                self.reference(p, 0),
                self.reference(q, 0),
                axis(*x)
            ),
            ConstraintKind::Equal { first, second } => format!(
                "Make {} equal to {}",
                self.entity(*first, 0),
                self.entity(*second, 0)
            ),
            ConstraintKind::Fixed {
                reference,
                axis: x,
                value,
            } => format!(
                "Fix {} on {} at {}",
                self.reference(reference, 0),
                axis(*x),
                len(*value)
            ),
            ConstraintKind::MinClearance {
                object,
                other,
                value,
            } => format!(
                "Keep at least {} between {} and {}",
                len(*value),
                self.entity(*object, 0),
                self.entity(*other, 0)
            ),
            ConstraintKind::Diagonal {
                a: pa,
                b: pb,
                value,
                ..
            } => format!(
                "Check the diagonal from {} to {}: {}",
                self.point_ref(pa, 0),
                self.point_ref(pb, 0),
                len(*value)
            ),
        };
        text.push_str(proposed(a.source));
        if a.status == Some(ConstraintStatus::Reference) {
            text.push_str(", as a reference dimension");
        }
        if a.provenance == Some(Provenance::Transcribed) {
            text.push_str(", transcribed from the underlay");
        }
        text
    }

    fn create_surface(
        &self,
        kind: &str,
        storey: Uuid,
        boundary: &Boundary,
        thickness: &Option<Sourced<Length>>,
        elevation: &Option<Sourced<Length>>,
    ) -> String {
        let mut text = format!(
            "Create a {kind} on {} over {}",
            self.entity(storey, 0),
            self.boundary(boundary, 0)
        );
        if let Some(t) = thickness {
            text.push_str(&format!(", thickness {}", sourced(t)));
        }
        if let Some(e) = elevation {
            text.push_str(&format!(", elevation {}", sourced(e)));
        }
        text
    }

    fn create_roof(&self, a: &CreateRoof) -> String {
        let mut text = format!(
            "Create a shed roof on {} over {}",
            self.entity(a.storey, 0),
            self.boundary(&a.footprint, 0)
        );
        if let Some(d) = a.slope_direction {
            text.push_str(&format!(", sloping down toward {}", direction(d)));
        }
        if let Some(h) = &a.high_edge_height {
            text.push_str(&format!(", high edge {}", sourced(h)));
        }
        if let Some(h) = &a.low_edge_height {
            text.push_str(&format!(", low edge {}", sourced(h)));
        }
        if let Some(p) = &a.pitch {
            text.push_str(&format!(
                ", pitch {}:{}{}",
                p.value.rise,
                p.value.run,
                proposed(p.source)
            ));
        }
        if let Some(r) = &a.ledger {
            text.push_str(&format!(", ledger {}", self.reference(r, 0)));
        }
        if let Some(o) = &a.overhang {
            text.push_str(&format!(
                ", overhang +X {}, -X {}, +Y {}, -Y {}",
                sourced(&o.pos_x),
                sourced(&o.neg_x),
                sourced(&o.pos_y),
                sourced(&o.neg_y)
            ));
        }
        if let Some(t) = &a.thickness {
            text.push_str(&format!(", thickness {}", sourced(t)));
        }
        if let Some(f) = &a.fascia_depth {
            text.push_str(&format!(", fascia depth {}", sourced(f)));
        }
        for (slot, m) in &a.material_slots {
            text.push_str(&format!(", {slot} {}", self.entity(*m, 0)));
        }
        text
    }
}

/// What a move moves: its name, its axis if known without solving, and
/// what a target coordinate names when that is not the subject itself.
struct Moved<'s> {
    name: String,
    axis: Option<Axis>,
    target_of: &'s str,
}

fn variant_kind(k: VariantKind) -> &'static str {
    match k {
        VariantKind::Material => "material",
        VariantKind::Model => "model",
        VariantKind::Lighting => "lighting",
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::canonical::to_canonical_json;
    use crate::command::tests::cmd;
    use crate::command::{
        CreateNode, CreateOpening, MoveOccurrence, MoveOpening, MoveWall, RemoveConstraint,
        SetProjectUnits, SetStorey, SetVariantSelection, SetWallFunction, SetWallLayers, apply,
    };
    use crate::create::{
        CreateCeiling, CreateDatum, CreateElementType, CreateMaterial, CreateSlab, CreateSpace,
    };
    use crate::document::*;
    use crate::edit::tests::{EAST, IN, STOREY, center, chain, datum, uid};
    use crate::import_material::ImportMaterial;
    use crate::room_edit::{SetCeiling, SetSlab};
    use crate::underlay::{CreateUnderlay, SetUnderlayCalibration};
    use crate::variant_slot::SetVariantSlot;

    fn texture_set() -> Asset {
        let maps = BTreeMap::from([(
            MapKind::BaseColor,
            TextureMap {
                content_hash: ContentHash::from_digest([7; 32]),
                width_px: 4,
                height_px: 4,
                color_space: ColorSpace::Srgb,
            },
        )]);
        Asset {
            content_hash: crate::asset::texture_set_hash(&maps),
            source_url: None,
            license: "CC0 1.0".into(),
            fidelity: Fidelity::Library,
            converter_log: Vec::new(),
            license_class: LicenseClass::PublicDomainCc0,
            license_override_note: None,
            may_package: Some(true),
            provenance: Default::default(),
            kind: AssetKind::TextureSet,
            maps,
        }
    }

    fn l(nm: i64) -> Length {
        Length::from_nanometers(nm)
    }

    fn user(nm: i64) -> Sourced<Length> {
        Sourced {
            value: l(nm),
            source: Source::UserStated,
        }
    }

    fn prop(nm: i64) -> Sourced<Length> {
        Sourced {
            value: l(nm),
            source: Source::Proposed,
        }
    }

    fn turns(n: u8) -> QuarterTurns {
        QuarterTurns::new(n).unwrap_or_else(|| unreachable!())
    }

    const STUD: Uuid = Uuid::from_bytes([6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    const OAK: Uuid = Uuid::from_bytes([6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    const SAW: Uuid = Uuid::from_bytes([11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    const SLOT: Uuid = Uuid::from_bytes([12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    const SHOP: Uuid = Uuid::from_bytes([13, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    const SCAN: Uuid = Uuid::from_bytes([14, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    const FLOOR: Uuid = Uuid::from_bytes([15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    const ROOF: Uuid = Uuid::from_bytes([17, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    const LID: Uuid = Uuid::from_bytes([16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    const SCAN_IMAGE: Uuid = Uuid::from_bytes([15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);

    fn scan_hash() -> ContentHash {
        ContentHash::parse(&format!("sha256:{}", "c".repeat(64))).unwrap_or_else(|| unreachable!())
    }

    fn pixels(a: (i64, i64), b: (i64, i64), nm: i64) -> KnownDistance {
        KnownDistance {
            pixel_a: PixelPoint { x: a.0, y: a.1 },
            pixel_b: PixelPoint { x: b.0, y: b.1 },
            distance: Sourced {
                value: l(nm),
                source: Source::Measured,
            },
        }
    }
    const SAW_TYPE: Uuid = Uuid::from_bytes([7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);

    /// The 8.7 chain (west datum -120- W-001 -96- W-002 -72- W-003, a window
    /// on W-003) with distinct wall labels, the layer materials, a band saw
    /// EQ-001 with a material slot, and a space "Shop".
    pub(crate) fn labeled_chain() -> (Document, [Uuid; 3], [Uuid; 3], Uuid) {
        let (mut doc, walls, constraints, window) = chain();
        for w in walls {
            let label = doc.labels.allocate("W");
            if let (Some(wall), Ok(label)) = (doc.walls.get_mut(&w), label) {
                wall.label = label;
            }
        }
        for (id, name) in [(STUD, "Stud"), (OAK, "Oak")] {
            doc.materials.insert(
                id,
                Material {
                    name: name.into(),
                    asset: None,
                    tile_size: None,
                    fidelity: Fidelity::Proxy,
                    proxy: Default::default(),
                    properties: Properties::new(),
                },
            );
        }
        doc.element_types.insert(
            SAW_TYPE,
            ElementType {
                name: "Band saw".into(),
                declared_dimensions: DeclaredDimensions {
                    width: l(30 * IN),
                    depth: l(26 * IN),
                    height: l(68 * IN),
                    authority: Authority::ProposedDefault,
                },
                fidelity: Fidelity::Proxy,
                model: None,
                properties: Properties::new(),
                source: String::new(),
                license: String::new(),
            },
        );
        let label = doc.labels.allocate("EQ").unwrap_or_else(|_| unreachable!());
        doc.occurrences.insert(
            SAW,
            Occurrence {
                label,
                storey: STOREY,
                element_type: SAW_TYPE,
                placement: Placement::Floor {
                    x: user(60 * IN),
                    y: user(36 * IN),
                    rotation: turns(0),
                    elevation: user(0),
                },
                clearance: Clearance {
                    front: user(0),
                    back: user(0),
                    left: user(0),
                    right: user(0),
                },
                fixed: false,
                overlap_allowed: false,
                light: None,
                center: Point {
                    x: l(60 * IN),
                    y: l(36 * IN),
                },
            },
        );
        doc.variant_slots.insert(
            SLOT,
            VariantSlot {
                owner: SAW,
                kind: VariantKind::Material,
                options: vec![STUD, OAK],
                selected: STUD,
            },
        );
        doc.assets.insert(
            SCAN_IMAGE,
            Asset {
                content_hash: scan_hash(),
                source_url: None,
                license: "client-provided".into(),
                fidelity: Fidelity::Proxy,
                converter_log: Vec::new(),
                license_class: LicenseClass::Unknown,
                license_override_note: None,
                may_package: None,
                provenance: AssetProvenance::default(),
                kind: Default::default(),
                maps: Default::default(),
            },
        );
        doc.underlays.insert(
            SCAN,
            Underlay {
                name: "Paper plan".into(),
                storey: STOREY,
                image: SCAN_IMAGE,
                calibration: pixels((0, 0), (100, 0), 120 * IN),
                origin: Point { x: l(0), y: l(0) },
                heading: Millidegrees::of_direction(Direction::PosX),
                check: None,
            },
        );
        doc.spaces.insert(
            SHOP,
            Space {
                storey: STOREY,
                name: "Shop".into(),
                seed: Point {
                    x: l(60 * IN),
                    y: l(36 * IN),
                },
                boundary: Vec::new(),
                finishes: Finishes {
                    floor: None,
                    walls: None,
                    ceiling: None,
                },
            },
        );
        doc.slabs.insert(
            FLOOR,
            crate::document::Slab {
                storey: STOREY,
                boundary: ceiling_outline(),
                thickness: prop(4 * IN),
                elevation: user(0),
            },
        );
        doc.ceilings.insert(
            LID,
            crate::document::Ceiling {
                storey: STOREY,
                boundary: ceiling_outline(),
                thickness: prop(IN / 2),
                elevation: Some(prop(96 * IN)),
            },
        );
        doc.roofs.insert(
            ROOF,
            crate::document::Roof {
                storey: STOREY,
                footprint: ceiling_outline(),
                slope_direction: Sourced {
                    value: Direction::PosY,
                    source: Source::UserStated,
                },
                high_edge_height: prop(108 * IN),
                // Already derived (3:12 over an 8 ft run is 2 ft), so that
                // committing derives nothing.
                low_edge_height: Some(Sourced {
                    value: l(84 * IN),
                    source: Source::Derived,
                }),
                pitch: Some(Sourced {
                    value: Pitch { rise: 3, run: 12 },
                    source: Source::Proposed,
                }),
                ledger: None,
                overhang: crate::document::Overhang {
                    pos_x: prop(12 * IN),
                    neg_x: prop(12 * IN),
                    pos_y: prop(12 * IN),
                    neg_y: prop(12 * IN),
                },
                thickness: prop(6 * IN),
                fascia_depth: prop(6 * IN),
                material_slots: BTreeMap::new(),
            },
        );
        (doc, walls, constraints, window)
    }

    /// Renders `action` against `doc` and the document it gives (or `doc`
    /// itself for a command that cannot apply yet).
    fn echo(doc: &Document, action: Action) -> (String, Command, Document) {
        let c = cmd(1, action);
        let after = apply(doc, &c).unwrap_or_else(|_| doc.clone());
        (render(doc, &after, &c), c, after)
    }

    /// Every `kind` the command schema lists.
    fn all_kinds() -> BTreeSet<String> {
        let schema = serde_json::to_value(schemars::schema_for!(Action)).unwrap_or_default();
        let mut kinds = BTreeSet::new();
        for branch in schema["oneOf"].as_array().into_iter().flatten() {
            let kind = &branch["properties"]["kind"];
            for k in kind["enum"]
                .as_array()
                .into_iter()
                .flatten()
                .chain([&kind["const"]])
            {
                if let Some(k) = k.as_str() {
                    kinds.insert(k.to_string());
                }
            }
        }
        kinds
    }

    /// Every substring of `json` shaped like a UUID (8-4-4-4-12 hex digits).
    fn uuids(json: &str) -> BTreeSet<String> {
        let b = json.as_bytes();
        let mut out = BTreeSet::new();
        for s in b.windows(36) {
            let shaped = s.iter().enumerate().all(|(i, c)| match i {
                8 | 13 | 18 | 23 => *c == b'-',
                _ => c.is_ascii_hexdigit(),
            });
            if shaped {
                out.insert(String::from_utf8_lossy(s).into_owned());
            }
        }
        out
    }

    fn ceiling_outline() -> Boundary {
        Boundary::Explicit {
            points: [(0, 0), (120, 0), (120, 96), (0, 96)]
                .iter()
                .map(|(x, y)| Point {
                    x: l(x * IN),
                    y: l(y * IN),
                })
                .collect(),
        }
    }

    /// One row per command kind, plus a target move with an absorber.
    fn table(
        walls: [Uuid; 3],
        constraints: [Uuid; 3],
        window: Uuid,
    ) -> Vec<(Action, &'static str)> {
        let [a, b, c] = walls;
        let [_, c2, c3] = constraints;
        vec![
            (
                Action::CreateNode(CreateNode {
                    x: l(144 * IN),
                    y: l(0),
                }),
                r#"Create a node at (12'-0", 0'-0")"#,
            ),
            (
                Action::CreateWall(CreateWall {
                    storey: STOREY,
                    node_a: uid(1, 2),
                    node_b: uid(1, 4),
                    direction: Direction::PosX,
                    function: Function::New,
                    layers: Some(vec![Layer {
                        material: STUD,
                        thickness: user(4 * IN),
                        core: true,
                    }]),
                    left_extent: Some(user(2 * IN)),
                    base_offset: None,
                    top: None,
                    join_priority: None,
                }),
                r#"Create wall W-004 on storey "Ground" from node at (10'-0", 0'-0") to node at (18'-0", 0'-0"), toward +X, new; layers 0'-4" material "Stud" (core); left extent 0'-2"; top at the storey height"#,
            ),
            (
                Action::SplitWall(SplitWall {
                    wall: c,
                    from: WallEnd::NodeA,
                    offset: l(12 * IN),
                    keep_length: true,
                }),
                r#"Split W-003 at 1'-0" from node at (24'-0", 0'-0"); new wall W-004 from node at (24'-0", 1'-0") to node at (24'-0", 8'-0"); moves the window in W-003 at 2'-0" from node at (24'-0", 0'-0") to W-004"#,
            ),
            // Parallel walls: refused, so only the request is named.
            (
                Action::MergeWalls(MergeWalls { walls: [b, a] }),
                "Merge W-001 and W-002",
            ),
            (
                Action::SetWallLayers(SetWallLayers {
                    wall: b,
                    layers: vec![
                        Layer {
                            material: STUD,
                            thickness: user(4 * IN),
                            core: true,
                        },
                        Layer {
                            material: OAK,
                            thickness: prop(IN / 2),
                            core: false,
                        },
                    ],
                    left_extent: user(9 * IN / 4),
                }),
                r#"Set the layers of W-002 to 0'-4" material "Stud" (core), 0'-0 1/2" (Proposed) material "Oak"; left extent 0'-2 1/4""#,
            ),
            (
                Action::MoveWall(MoveWall {
                    wall: b,
                    reference: center(b),
                    motion: Motion::Delta {
                        delta: l(12 * IN),
                        source: None,
                    },
                    edit: None,
                    absorb: vec![],
                }),
                r#"Move W-002 center 1'-0" toward +X"#,
            ),
            (
                Action::MoveWall(MoveWall {
                    wall: b,
                    reference: center(b),
                    motion: Motion::Target {
                        target: l(228 * IN),
                        source: None,
                    },
                    edit: None,
                    absorb: vec![c3],
                }),
                r#"Move W-002 center 1'-0" toward +X, to X = 19'-0", absorbed by the distance from W-002 center to W-003 center along X"#,
            ),
            (
                Action::CreateOpening(CreateOpening {
                    kind: OpeningKind::Door,
                    host: a,
                    reference: Reference::Node { node: uid(1, 2) },
                    anchor: OpeningEdge::Start,
                    offset: user(36 * IN),
                    width: None,
                    height: Some(prop(80 * IN)),
                    sill: None,
                    centered: false,
                }),
                r#"Create a door in W-001, start edge 3'-0" from node at (10'-0", 0'-0"), height 6'-8" (Proposed)"#,
            ),
            (
                Action::CreateOpening(CreateOpening {
                    kind: OpeningKind::Window,
                    host: a,
                    reference: Reference::Node { node: uid(1, 2) },
                    anchor: OpeningEdge::Center,
                    offset: user(0),
                    width: None,
                    height: None,
                    sill: None,
                    centered: true,
                }),
                "Create a window in W-001, centered on W-001",
            ),
            (
                Action::CreateOpening(CreateOpening {
                    kind: OpeningKind::Door,
                    host: a,
                    reference: Reference::WallCenter { wall: a },
                    anchor: OpeningEdge::Start,
                    offset: user(0),
                    width: Some(user(36 * IN)),
                    height: None,
                    sill: None,
                    centered: false,
                }),
                r#"Create a door in W-001, centered on W-001, width 3'-0""#,
            ),
            (
                Action::MoveOpening(MoveOpening {
                    opening: window,
                    motion: Motion::Delta {
                        delta: l(-6 * IN),
                        source: None,
                    },
                    edit: None,
                    absorb: vec![],
                }),
                r#"Move the window in W-003 at 2'-0" from node at (24'-0", 0'-0") 0'-6" toward -Y"#,
            ),
            (
                Action::PlaceOccurrence(PlaceOccurrence {
                    storey: STOREY,
                    element_type: SAW_TYPE,
                    placement: Placement::Floor {
                        x: user(96 * IN),
                        y: prop(48 * IN),
                        rotation: turns(1),
                        elevation: user(0),
                    },
                    clearance: None,
                    fixed: true,
                    overlap_allowed: false,
                    light: None,
                }),
                r#"Place EQ-002 (type "Band saw") on storey "Ground", on the floor at (8'-0", 4'-0" (Proposed)), rotated 1 quarter turn, elevation 0'-0"; Fixed"#,
            ),
            (
                Action::MoveOccurrence(MoveOccurrence {
                    occurrence: SAW,
                    axis: Axis::Y,
                    motion: Motion::Delta {
                        delta: l(6 * IN),
                        source: None,
                    },
                    edit: None,
                    absorb: vec![],
                }),
                r#"Move EQ-001 center 0'-6" toward +Y"#,
            ),
            (
                Action::RotateOccurrence(RotateOccurrence {
                    occurrence: SAW,
                    turns: crate::rotate::Turns::new(2).unwrap_or_else(|| unreachable!()),
                }),
                r#"Rotate EQ-001 180° about its center at (5'-0", 3'-0")"#,
            ),
            (
                Action::DeleteEntity(DeleteEntity {
                    entities: crate::delete::EntitySet::new([window])
                        .unwrap_or_else(|| unreachable!()),
                }),
                r#"Delete the window in W-003 at 2'-0" from node at (24'-0", 0'-0")"#,
            ),
            (
                Action::AddConstraint(AddConstraint {
                    kind: ConstraintKind::Distance {
                        a: datum(EAST),
                        b: center(c),
                        axis: Axis::X,
                        value: l(48 * IN),
                        tolerance: None,
                    },
                    status: None,
                    source: Source::UserStated,
                    provenance: None,
                }),
                r#"Add the distance from datum "East" to W-003 center along X: 4'-0""#,
            ),
            (
                Action::RemoveConstraint(RemoveConstraint { constraint: c2 }),
                r#"Remove the distance from W-001 center to W-002 center along X (8'-0")"#,
            ),
            (
                Action::SetConstraintValue(SetConstraintValue {
                    target: DimensionTarget::Constraint { constraint: c2 },
                    value: l(108 * IN),
                    status: None,
                    source: None,
                }),
                r#"Set the distance from W-001 center to W-002 center along X from 8'-0" to 9'-0""#,
            ),
            (
                Action::SetConstraintValue(SetConstraintValue {
                    target: DimensionTarget::Constraint { constraint: c2 },
                    value: l(96 * IN),
                    status: Some(ConstraintStatus::Reference),
                    source: None,
                }),
                r#"Set the distance from W-001 center to W-002 center along X from 8'-0" to 8'-0", as reference"#,
            ),
            (
                Action::SetStorey(SetStorey {
                    storey: Some(STOREY),
                    name: "Level 1".into(),
                    elevation: user(0),
                    floor_to_floor: user(120 * IN),
                    default_ceiling_height: user(108 * IN),
                }),
                r#"Set storey "Ground": name "Level 1", elevation 0'-0", floor to floor 10'-0", ceiling height 9'-0""#,
            ),
            (
                Action::ApplyOperator(ApplyOperator {
                    operator: "baseboard".into(),
                    version: 1,
                    parameters: BTreeMap::from([(
                        "height".to_string(),
                        PropertyValue::Length(l(6 * IN)),
                    )]),
                    targets: vec![b, a],
                }),
                r#"Apply baseboard to W-001, W-002: height 0'-6", side both (Proposed), thickness 0'-0 3/4" (Proposed)"#,
            ),
            (
                Action::ApplyOperator(ApplyOperator {
                    operator: "wall_finish".into(),
                    version: 1,
                    parameters: BTreeMap::from([
                        (
                            "material".to_string(),
                            PropertyValue::String(OAK.to_string()),
                        ),
                        ("side".to_string(), PropertyValue::String("left".into())),
                    ]),
                    targets: vec![c],
                }),
                r#"Apply wall finish to W-003: material "Oak", side left, thickness 0'-0 1/2" (Proposed)"#,
            ),
            (
                Action::ApplyOperator(ApplyOperator {
                    operator: "floor_finish".into(),
                    version: 1,
                    parameters: BTreeMap::new(),
                    targets: vec![FLOOR],
                }),
                r#"Apply floor finish to the slab on storey "Ground": thickness 0'-0 1/2" (Proposed)"#,
            ),
            (
                Action::ApplyOperator(ApplyOperator {
                    operator: "ceiling_light_grid".into(),
                    version: 1,
                    parameters: BTreeMap::from([
                        (
                            "fixture".to_string(),
                            PropertyValue::String(SAW_TYPE.to_string()),
                        ),
                        ("spacing_x".to_string(), PropertyValue::Length(l(60 * IN))),
                    ]),
                    targets: vec![SHOP],
                }),
                r#"Apply ceiling light grid to space "Shop": fixture "Band saw", kelvin 3500 (Proposed), lumens 3000 (Proposed), spacing x 5'-0", spacing y 4'-0" (Proposed)"#,
            ),
            // Nothing to remove yet, so only the request is named; the
            // removal itself is in `removing_an_operator_is_echoed`.
            (
                Action::RemoveOperator(RemoveOperator { feature: SLOT }),
                "Remove an operator",
            ),
            (
                Action::SetVariantSelection(SetVariantSelection {
                    slot: SLOT,
                    selected: OAK,
                }),
                r#"Select material "Oak" for the material slot of EQ-001"#,
            ),
            (
                Action::SetProjectUnits(SetProjectUnits {
                    default_unit: ProjectUnit::Feet,
                }),
                "Set the unit of bare numbers to feet",
            ),
            (
                Action::CreateDatum(CreateDatum {
                    name: "North".into(),
                    geometry: DatumGeometry::YLine { y: l(360 * IN) },
                }),
                r#"Create datum "North" on the line Y = 30'-0""#,
            ),
            (
                Action::CreateMaterial(CreateMaterial {
                    name: "Tile".into(),
                    tile_size: Some(TileSize::square(l(12 * IN), Authority::UserStatedExact)),
                    proxy: None,
                    properties: Properties::new(),
                }),
                r#"Create material "Tile", tile size 1'-0""#,
            ),
            (
                Action::CreateMaterial(CreateMaterial {
                    name: "Plank".into(),
                    tile_size: Some(TileSize {
                        width: l(48 * IN),
                        height: l(8 * IN),
                        authority: Authority::ManufacturerSpec,
                    }),
                    proxy: None,
                    properties: Properties::new(),
                }),
                r#"Create material "Plank", tile size 4'-0" by 0'-8""#,
            ),
            (
                Action::CreateMaterial(CreateMaterial {
                    name: "Slate".into(),
                    tile_size: Some(TileSize::square(l(24 * IN), Authority::ProposedDefault)),
                    proxy: None,
                    properties: Properties::new(),
                }),
                r#"Create material "Slate", tile size 2'-0" (Proposed)"#,
            ),
            (
                Action::CreateSpace(CreateSpace {
                    storey: STOREY,
                    name: "Office".into(),
                    seed: Point {
                        x: l(168 * IN),
                        y: l(48 * IN),
                    },
                    finishes: None,
                }),
                r#"Create space "Office" on storey "Ground" around (14'-0", 4'-0")"#,
            ),
            (
                Action::CreateSlab(CreateSlab {
                    storey: STOREY,
                    boundary: Boundary::FromSpace { space: SHOP },
                    thickness: Some(prop(4 * IN)),
                    elevation: None,
                }),
                r#"Create a slab on storey "Ground" over space "Shop", thickness 0'-4" (Proposed)"#,
            ),
            (
                Action::CreateCeiling(CreateCeiling {
                    storey: STOREY,
                    boundary: ceiling_outline(),
                    thickness: None,
                    elevation: Some(user(108 * IN)),
                }),
                r#"Create a ceiling on storey "Ground" over the outline (0'-0", 0'-0"), (10'-0", 0'-0"), (10'-0", 8'-0"), (0'-0", 8'-0"), elevation 9'-0""#,
            ),
            (
                Action::CreateRoof(CreateRoof {
                    storey: STOREY,
                    footprint: Boundary::FromSpace { space: SHOP },
                    slope_direction: None,
                    high_edge_height: Some(user(108 * IN)),
                    low_edge_height: None,
                    pitch: Some(Sourced {
                        value: Pitch { rise: 3, run: 12 },
                        source: Source::UserStated,
                    }),
                    ledger: Some(Reference::WallFace {
                        wall: a,
                        side: WallSide::Right,
                        boundary: 0,
                    }),
                    overhang: None,
                    thickness: None,
                    fascia_depth: None,
                    material_slots: BTreeMap::new(),
                }),
                r#"Create a shed roof on storey "Ground" over space "Shop", high edge 9'-0", pitch 3:12, ledger W-001 right face"#,
            ),
            (
                Action::CreateElementType(CreateElementType {
                    name: "Drill press".into(),
                    declared_dimensions: DeclaredDimensions {
                        width: l(24 * IN),
                        depth: l(16 * IN),
                        height: l(66 * IN),
                        authority: Authority::ProposedDefault,
                    },
                    fidelity: None,
                    properties: Properties::new(),
                    source: String::new(),
                    license: String::new(),
                }),
                r#"Create type "Drill press", 2'-0" wide, 1'-4" deep, 5'-6" high"#,
            ),
            (
                Action::CreateUnderlay(CreateUnderlay {
                    name: "Scan 2".into(),
                    storey: STOREY,
                    image: scan_hash(),
                    calibration: pixels((120, 88), (2520, 88), 240 * IN),
                    origin: Point {
                        x: l(-24 * IN),
                        y: l(0),
                    },
                    heading: Direction::PosX,
                    check: Some(pixels((120, 88), (120, 1528), 144 * IN + IN / 4)),
                }),
                r#"Create underlay "Scan 2" on storey "Ground": 20'-0" between pixels (120, 88) and (2520, 88), toward +X from (-2'-0", 0'-0"); check 12'-0 1/4" between pixels (120, 88) and (120, 1528), residual 0'-0 1/4""#,
            ),
            (
                Action::SetUnderlayCalibration(SetUnderlayCalibration {
                    underlay: SCAN,
                    calibration: pixels((0, 0), (0, 300), 120 * IN),
                    origin: Point { x: l(0), y: l(0) },
                    heading: Direction::NegY,
                    check: Some(pixels((0, 0), (7, 0), 3 * IN)),
                }),
                r#"Calibrate underlay "Paper plan": 10'-0" between pixels (0, 0) and (0, 300), toward -Y from (0'-0", 0'-0"); check 0'-3" between pixels (0, 0) and (7, 0), residual ~0'-0 3/16""#,
            ),
            (
                Action::SetWallFunction(SetWallFunction {
                    wall: walls[2],
                    function: Function::Demolished,
                }),
                "Mark W-003 demolished (was new)",
            ),
            (
                Action::AcknowledgeViolations(AcknowledgeViolations {
                    keys: vec![
                        ViolationKey {
                            kind: ViolationKind::WallOverlap,
                            entities: vec![walls[1], walls[0]],
                        },
                        ViolationKey {
                            kind: ViolationKind::WallTop,
                            entities: vec![walls[2]],
                        },
                    ],
                    acknowledged: true,
                }),
                "Accept overlap of W-001 and W-002; the top of W-003",
            ),
            (
                Action::AcknowledgeViolations(AcknowledgeViolations {
                    keys: vec![ViolationKey {
                        kind: ViolationKind::WallLength,
                        entities: vec![walls[0]],
                    }],
                    acknowledged: false,
                }),
                "Withdraw acceptance of the non-positive length of W-001",
            ),
            (
                Action::SetOpeningSize(SetOpeningSize {
                    opening: window,
                    width: Some(Length::from_nanometers(40 * IN)),
                    height: None,
                    sill: Some(Length::from_nanometers(30 * IN)),
                }),
                r#"Resize the window in W-003 at 2'-0" from node at (24'-0", 0'-0"): width 3'-4" (was 3'-0"), sill 2'-6" (was 3'-0")"#,
            ),
            (
                Action::SetSpace(SetSpace {
                    space: SHOP,
                    name: Some(" Office ".into()),
                    seed: Some(Point {
                        x: l(72 * IN),
                        y: l(36 * IN),
                    }),
                    finishes: None,
                }),
                r#"Edit space "Shop": name "Office" (was "Shop"), seed (6'-0", 3'-0") (was (5'-0", 3'-0"))"#,
            ),
            (
                Action::SetSlab(SetSlab {
                    spaces: None,
                    slab: FLOOR,
                    thickness: Some(l(6 * IN)),
                    elevation: None,
                }),
                r#"Edit the slab on storey "Ground": thickness 0'-6" (was 0'-4" (Proposed))"#,
            ),
            (
                Action::SetSlab(SetSlab {
                    spaces: Some(vec![SHOP]),
                    slab: FLOOR,
                    thickness: None,
                    elevation: None,
                }),
                r#"Edit the slab on storey "Ground": covers space "Shop""#,
            ),
            (
                Action::SetCeiling(SetCeiling {
                    ceiling: LID,
                    thickness: None,
                    elevation: Some(l(100 * IN)),
                }),
                r#"Edit the ceiling on storey "Ground": elevation 8'-4" (was 8'-0" (Proposed))"#,
            ),
            (
                Action::SetRoof(SetRoof {
                    roof: ROOF,
                    high_edge_height: None,
                    low_edge_height: None,
                    pitch: Some(Pitch { rise: 4, run: 12 }),
                    overhang: Some(l(IN)),
                    thickness: Some(l(8 * IN)),
                    fascia_depth: None,
                    material_slots: None,
                }),
                r#"Edit the roof on storey "Ground": pitch 4:12 (was 3:12 (Proposed)), overhang 0'-1" (was 1'-0" (Proposed)), thickness 0'-8" (was 0'-6" (Proposed))"#,
            ),
            (
                Action::SetWallTop(crate::wall_top::SetWallTop {
                    wall: walls[0],
                    top: WallTop::Height {
                        height: Sourced {
                            value: l(96 * IN),
                            source: Source::UserStated,
                        },
                    },
                }),
                r#"Set the top of W-001 to a height of 8'-0" (was the storey height)"#,
            ),
            (
                Action::SetVariantSlot(SetVariantSlot {
                    slot: None,
                    owner: walls[0],
                    options: vec![OAK, STUD],
                    selected: Some(OAK),
                }),
                r#"Offer material "Oak" or material "Stud" on W-001, showing material "Oak""#,
            ),
            (
                Action::SetVariantSlot(SetVariantSlot {
                    slot: Some(SLOT),
                    owner: walls[0],
                    options: Vec::new(),
                    selected: None,
                }),
                "Remove the material options of W-001",
            ),
            (
                Action::SetSpace(SetSpace {
                    space: SHOP,
                    name: None,
                    seed: None,
                    finishes: Some(Finishes {
                        floor: Some(OAK),
                        walls: None,
                        ceiling: None,
                    }),
                }),
                r#"Edit space "Shop": floor finish material "Oak" (was none)"#,
            ),
            (
                Action::SetRoof(SetRoof {
                    roof: ROOF,
                    high_edge_height: None,
                    low_edge_height: None,
                    pitch: None,
                    overhang: None,
                    thickness: None,
                    fascia_depth: None,
                    material_slots: Some(BTreeMap::from([("roof".to_string(), OAK)])),
                }),
                r#"Edit the roof on storey "Ground": roof material "Oak" (was none)"#,
            ),
            (
                Action::ImportMaterial(Box::new(ImportMaterial {
                    name: "Ash".into(),
                    tile_size: TileSize::square(l(24 * IN), Authority::ManufacturerSpec),
                    asset: texture_set(),
                    base_color: [200, 180, 150],
                })),
                r#"Import material "Ash" with its textures, tile size 2'-0", license "CC0 1.0"; its texture files go into exports"#,
            ),
        ]
    }

    /// Done when: a table test covers one rendering per command kind, and
    /// the text uses labels, never ids, where a label exists.
    #[test]
    fn one_rendering_per_command_kind() {
        let (doc, walls, constraints, window) = labeled_chain();
        let rows = table(walls, constraints, window);
        let covered: BTreeSet<String> = rows.iter().map(|(a, _)| a.kind().to_string()).collect();
        assert_eq!(covered, all_kinds());
        assert_eq!(covered.len(), 39);
        for (action, expected) in rows {
            let (text, c, after) = echo(&doc, action);
            assert_eq!(text, expected, "{}", c.action.kind());
            // No id of either document or of the command appears in the text.
            let mut ids = uuids(&to_canonical_json(&doc).unwrap_or_default());
            ids.extend(uuids(&to_canonical_json(&after).unwrap_or_default()));
            ids.extend(uuids(&to_canonical_json(&c).unwrap_or_default()));
            assert!(ids.len() > 20, "{}", ids.len());
            for id in ids {
                assert!(!text.contains(&id), "{text} contains {id}");
            }
        }
    }

    /// Unlabeled things are described; a reference cycle cannot recurse forever.
    #[test]
    fn unlabeled_entities_are_described() {
        let (mut doc, _, [c1, _, _], window) = labeled_chain();
        let n = Names {
            before: &doc,
            after: &doc,
        };
        assert_eq!(
            n.entity(c1, 0),
            r#"the distance from datum "West" to W-001 center along X"#
        );
        assert_eq!(
            n.entity(window, 0),
            r#"the window in W-003 at 2'-0" from node at (24'-0", 0'-0")"#
        );
        assert_eq!(n.entity(SLOT, 0), "the material slot of EQ-001");
        assert_eq!(n.entity(uid(99, 99), 0), "an unknown entity");
        let looped = uid(3, 50);
        doc.constraints.insert(
            looped,
            Constraint {
                kind: ConstraintKind::Equal {
                    first: looped,
                    second: c1,
                },
                status: ConstraintStatus::Driving,
                source: Source::UserStated,
                provenance: None,
            },
        );
        let n = Names {
            before: &doc,
            after: &doc,
        };
        assert!(n.entity(looped, 0).contains("another entity"));
    }

    /// The app names a constraint, committed or only proposed, in the echo's
    /// words (T-203).
    #[test]
    fn a_constraint_is_described_as_the_echo_names_it() {
        let (doc, _, [c1, _, _], _) = labeled_chain();
        let kind = doc
            .constraints
            .get(&c1)
            .map(|c| c.kind.clone())
            .unwrap_or_else(|| unreachable!());
        assert_eq!(
            describe_constraint(&doc, &kind),
            r#"the distance from datum "West" to W-001 center along X"#
        );
    }

    /// One reference of a constraint is named alone, as inside the
    /// constraint's own sentence (T-226).
    #[test]
    fn a_reference_is_described_alone_as_the_echo_names_it() {
        let (doc, _, [c1, _, _], _) = labeled_chain();
        let ConstraintKind::Distance { a, b, .. } = doc
            .constraints
            .get(&c1)
            .map(|c| c.kind.clone())
            .unwrap_or_else(|| unreachable!())
        else {
            unreachable!()
        };
        assert_eq!(describe_reference(&doc, &a), r#"datum "West""#);
        assert_eq!(describe_reference(&doc, &b), "W-001 center");
    }

    /// Off-grid lengths keep their leading ~ (CLAUDE.md).
    #[test]
    fn off_grid_values_show_the_tilde() {
        let (doc, _, [_, c2, _], _) = labeled_chain();
        let (text, _, _) = echo(
            &doc,
            Action::SetConstraintValue(SetConstraintValue {
                target: DimensionTarget::Constraint { constraint: c2 },
                value: l(108 * IN + 1),
                status: None,
                source: None,
            }),
        );
        assert_eq!(
            text,
            r#"Set the distance from W-001 center to W-002 center along X from 8'-0" to ~9'-0""#
        );
    }
}
