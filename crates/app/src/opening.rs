//! The Opening tool (T-215, spec 6, 6.2, 6.4, 7.7; Q-86 (5)(a)).
//!
//! The user clicks on a wall. The snapped point is where the opening's
//! anchor edge lies along the host. A second click on the same wall sets
//! the other side (T-252): the distance between them fills the width, and
//! the offset follows from the two sides in either order. The reference defaults to the face of
//! the nearest wall meeting the host's nearer end (the node itself if no
//! wall meets it) and can be re-picked; the anchor defaults to the opening's
//! edge nearer that reference; the offset is the signed distance from the
//! reference to the anchor edge, positive toward the host's node_b (Q-20),
//! and can be retyped. Width, height and sill are blank for the catalog
//! defaults with source Proposed (6.4), or typed; a door has no sill box
//! (T-248). Everything here is integer arithmetic on nanometers; core solves
//! the position.

use archviz_core::{
    Action, Axis, CreateOpening, Direction, Document, Length, Motion, MoveOpening, OpeningEdge,
    OpeningKind, ProjectUnit, Reference, SetOpeningSize, Source, Sourced, Uuid, WallSide,
    format_length, opening_size, reference_coordinate,
};

use crate::dimension::{Picked, parse_signed, parse_value};
use crate::scene::{Scene, WallShape, along};
use crate::snap::snap;
use crate::viewport::World;

/// The kinds the selector offers, in order.
pub const KINDS: [OpeningKind; 3] = [OpeningKind::Door, OpeningKind::Window, OpeningKind::Opening];

pub fn kind_name(kind: OpeningKind) -> &'static str {
    match kind {
        OpeningKind::Door => "Door",
        OpeningKind::Window => "Window",
        OpeningKind::Opening => "Opening",
    }
}

/// Whether the app shows and sends a sill for `kind` (T-248, Q-101 (1)).
pub fn has_sill(kind: OpeningKind) -> bool {
    kind != OpeningKind::Door
}

pub fn edge_name(edge: OpeningEdge) -> &'static str {
    match edge {
        OpeningEdge::Start => "start edge",
        OpeningEdge::Center => "center",
        OpeningEdge::End => "end edge",
    }
}

/// The sign of increasing `along` coordinates toward the host's node_b.
pub fn sign(direction: Direction) -> i64 {
    match direction {
        Direction::PosX | Direction::PosY => 1,
        Direction::NegX | Direction::NegY => -1,
    }
}

/// A click on a wall: where along the host the opening's anchor edge lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Site {
    pub host: Uuid,
    /// The host's along axis.
    pub along: Axis,
    /// +1 if coordinates on `along` grow toward the host's node_b.
    pub dir: i64,
    /// The snapped coordinate on `along`.
    pub at: i64,
    /// The line across the host at `at`, for drawing.
    pub across: (World, World),
}

fn on(axis: Axis, p: World) -> i64 {
    match axis {
        Axis::X => p.0,
        Axis::Y => p.1,
    }
}

fn point(axis: Axis, along_value: i64, other: i64) -> World {
    match axis {
        Axis::X => (along_value, other),
        Axis::Y => (other, along_value),
    }
}

/// The site a click at `pointer` would make: the wall under it, and the
/// pointer's coordinate along that wall snapped to a reference on the grid
/// or to the grid step, kept inside the wall's footprint.
pub fn site(scene: &Scene, pointer: World, tolerance: i64, step: i64) -> Option<Site> {
    site_of(
        scene,
        scene.wall_at(pointer, tolerance)?,
        pointer,
        tolerance,
        step,
    )
}

/// The site a click at `pointer` would make on `host`, if it lies on that
/// wall: the second side of an opening (T-252).
pub fn site_on(
    scene: &Scene,
    host: Uuid,
    pointer: World,
    tolerance: i64,
    step: i64,
) -> Option<Site> {
    let wall = scene.walls.iter().find(|w| w.id == host)?;
    let near = |axis: Axis| {
        let all = wall.footprint.iter().map(|p| on(axis, *p));
        let v = on(axis, pointer);
        all.clone()
            .min()
            .is_some_and(|lo| v >= lo.saturating_sub(tolerance))
            && all
                .max()
                .is_some_and(|hi| v <= hi.saturating_add(tolerance))
    };
    (near(Axis::X) && near(Axis::Y))
        .then(|| site_of(scene, wall, pointer, tolerance, step))
        .flatten()
}

fn site_of(
    scene: &Scene,
    wall: &WallShape,
    pointer: World,
    tolerance: i64,
    step: i64,
) -> Option<Site> {
    let axis = along(wall.direction);
    let (lo, hi) = (
        wall.footprint.iter().map(|p| on(axis, *p)).min()?,
        wall.footprint.iter().map(|p| on(axis, *p)).max()?,
    );
    let raw = on(axis, pointer).clamp(lo, hi);
    let at = snap(raw, &scene.references(axis, None), tolerance, step)
        .value
        .clamp(lo, hi);
    let (face_a, face_b) = (wall.left, wall.right);
    Some(Site {
        host: wall.id,
        along: axis,
        dir: sign(wall.direction),
        at,
        across: (point(axis, at, face_a), point(axis, at, face_b)),
    })
}

/// How the plan names a reference and its coordinate on `axis`.
fn coordinate(doc: &Document, reference: &Reference, axis: Axis) -> Option<i64> {
    reference_coordinate(doc, reference, axis)
        .ok()
        .map(Length::nanometers)
}

/// The reference to start from for a click at `at` on `host`: the face of
/// the wall meeting the host's nearer end that lies nearest the click, else
/// the node at that end. Ties go to the lower wall id, then the left face.
pub fn default_reference(doc: &Document, scene: &Scene, site: &Site) -> Option<Picked> {
    let host = doc.walls.get(&site.host)?;
    let (a, b) = ends(doc, site)?;
    let near = if (i128::from(site.at) - i128::from(a)).abs()
        <= (i128::from(site.at) - i128::from(b)).abs()
    {
        host.node_a
    } else {
        host.node_b
    };
    nearest_face(doc, scene, site, near)
}

/// The host's node_a and node_b coordinates on its along axis.
fn ends(doc: &Document, site: &Site) -> Option<(i64, i64)> {
    let host = doc.walls.get(&site.host)?;
    let node_coordinate = |id: &Uuid| {
        let n = doc.nodes.get(id)?;
        Some(match site.along {
            Axis::X => n.x.nanometers(),
            Axis::Y => n.y.nanometers(),
        })
    };
    Some((
        node_coordinate(&host.node_a)?,
        node_coordinate(&host.node_b)?,
    ))
}

/// The face nearest the site of a wall across the host at the node `near`,
/// else that node.
fn nearest_face(doc: &Document, scene: &Scene, site: &Site, near: Uuid) -> Option<Picked> {
    let mut best: Option<(i128, Reference, String)> = None;
    for (id, w) in &doc.walls {
        if *id == site.host || (w.node_a != near && w.node_b != near) {
            continue;
        }
        // Only a wall across the host has faces on the host's axis.
        let Some(shape) = scene.walls.iter().find(|s| s.id == *id) else {
            continue;
        };
        if shape.across != site.along {
            continue;
        }
        for (side, c, what) in [
            (WallSide::Left, shape.left, "left"),
            (WallSide::Right, shape.right, "right"),
        ] {
            let d = (i128::from(c) - i128::from(site.at)).abs();
            if best.as_ref().is_none_or(|(bd, _, _)| d < *bd) {
                best = Some((
                    d,
                    Reference::WallFace {
                        wall: *id,
                        side,
                        boundary: 0,
                    },
                    format!("{} {what} face", shape.label),
                ));
            }
        }
    }
    if let Some((_, reference, name)) = best {
        return Some(Picked {
            reference,
            axis: Some(site.along),
            name,
        });
    }
    let n = doc.nodes.get(&near)?;
    Some(Picked {
        reference: Reference::Node { node: near },
        axis: None,
        name: format!("node at ({}, {})", format_length(n.x), format_length(n.y)),
    })
}

/// The edge nearer the reference: Start when the anchor lies toward node_b
/// of it (or on it), else End.
pub fn nearer_edge(site: &Site, reference: i64) -> OpeningEdge {
    if i128::from(site.dir) * (i128::from(site.at) - i128::from(reference)) >= 0 {
        OpeningEdge::Start
    } else {
        OpeningEdge::End
    }
}

/// The signed offset from `reference` to the anchor edge at the site,
/// positive toward node_b; None if it does not fit.
pub fn offset(site: &Site, reference: i64) -> Option<Length> {
    let d = i128::from(site.dir) * (i128::from(site.at) - i128::from(reference));
    i64::try_from(d).ok().map(Length::from_nanometers)
}

/// An opening being placed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub kind: OpeningKind,
    pub site: Site,
    pub host_label: String,
    pub reference: Picked,
    /// The reference's coordinate on the host's axis.
    pub reference_at: i64,
    pub anchor: OpeningEdge,
    /// The anchor was chosen by the user, not the nearer edge.
    pub anchor_chosen: bool,
    pub offset: String,
    pub width: String,
    pub height: String,
    pub sill: String,
    /// The reference was picked by the user, not the default.
    reference_chosen: bool,
    /// The other side, once clicked (T-252).
    second: Option<Second>,
    /// The offset as last written from the clicks: the box still holds it
    /// unless the user retyped it.
    offset_set: String,
    /// The project's default unit, for reading the width box.
    pub unit: ProjectUnit,
}

/// The second side of an opening placed by two clicks (T-252).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Second {
    /// The snapped coordinate on the host's axis.
    at: i64,
    /// The width the click filled in.
    width: String,
}

impl Draft {
    /// A draft for a click on a wall; None if the document cannot give it a
    /// reference.
    pub fn new(kind: OpeningKind, doc: &Document, scene: &Scene, site: Site) -> Option<Draft> {
        let reference = default_reference(doc, scene, &site)?;
        let reference_at = coordinate(doc, &reference.reference, site.along)?;
        let host_label = doc.walls.get(&site.host)?.label.to_string();
        let mut draft = Draft {
            kind,
            site,
            host_label,
            reference,
            reference_at,
            anchor: nearer_edge(&site, reference_at),
            anchor_chosen: false,
            offset: String::new(),
            width: String::new(),
            height: String::new(),
            sill: String::new(),
            reference_chosen: false,
            second: None,
            offset_set: String::new(),
            unit: doc.project.default_unit,
        };
        draft.refresh();
        Some(draft)
    }

    /// Fills the offset from the sides, the reference and the anchor. With
    /// one side, the anchor edge is there; with two, the first side stays an
    /// edge of the opening and the second tells which way it runs. A width
    /// that does not parse leaves the offset as it was.
    fn refresh(&mut self) {
        let Some(second) = &self.second else {
            if !self.anchor_chosen {
                self.anchor = nearer_edge(&self.site, self.reference_at);
            }
            self.offset =
                offset(&self.site, self.reference_at).map_or_else(String::new, format_length);
            self.offset_set.clone_from(&self.offset);
            return;
        };
        let width = if self.width.trim().is_empty() {
            Some(opening_size(self.kind).width)
        } else {
            parse_value(&self.width, self.unit).ok()
        };
        let Some(width) = width.map(|w| i128::from(w.nanometers())) else {
            return;
        };
        // Offsets from the reference, positive toward node_b.
        let from =
            |at: i64| i128::from(self.site.dir) * (i128::from(at) - i128::from(self.reference_at));
        let (first, other) = (from(self.site.at), from(second.at));
        let start = if first < other { first } else { first - width };
        if !self.anchor_chosen {
            self.anchor = if start.abs() <= (start + width).abs() {
                OpeningEdge::Start
            } else {
                OpeningEdge::End
            };
        }
        let edge = start
            + match self.anchor {
                OpeningEdge::Start => 0,
                OpeningEdge::Center => width / 2,
                OpeningEdge::End => width,
            };
        self.offset = i64::try_from(edge).map_or_else(
            |_| String::new(),
            |v| format_length(Length::from_nanometers(v)),
        );
        self.offset_set.clone_from(&self.offset);
    }

    /// The second side's coordinate on the host's axis, once clicked.
    pub fn second(&self) -> Option<i64> {
        self.second.as_ref().map(|s| s.at)
    }

    /// Takes the other side of the opening, at `at` along the host: the
    /// distance between the sides is the width. Unless the user picked one,
    /// the reference is the default of whichever side is nearer an end of
    /// the host, so the order of the clicks does not matter.
    pub fn set_second(&mut self, doc: &Document, scene: &Scene, at: i64) {
        if !self.reference_chosen
            && let Some((a, b)) = ends(doc, &self.site)
        {
            let key = |v: i64| {
                let v = i128::from(v);
                (
                    (v - i128::from(a)).abs().min((v - i128::from(b)).abs()),
                    i128::from(self.site.dir) * v,
                )
            };
            let side = Site {
                at: if key(at) < key(self.site.at) {
                    at
                } else {
                    self.site.at
                },
                ..self.site
            };
            if let Some(reference) = default_reference(doc, scene, &side)
                && let Some(c) = coordinate(doc, &reference.reference, self.site.along)
            {
                self.reference = reference;
                self.reference_at = c;
            }
        }
        let between = (i128::from(at) - i128::from(self.site.at)).abs();
        self.width = i64::try_from(between).map_or_else(
            |_| String::new(),
            |v| format_length(Length::from_nanometers(v)),
        );
        self.second = Some(Second {
            at,
            width: self.width.clone(),
        });
        self.refresh();
    }

    /// After the width box or the kind changed: with two sides the offset
    /// moves so the first side stays, unless the user retyped the offset.
    pub fn follow(&mut self) {
        if self.second.is_some() && self.offset == self.offset_set {
            self.refresh();
        }
    }

    /// Drops the second side, keeping the first.
    pub fn drop_second(&mut self, doc: &Document, scene: &Scene) {
        let chosen = self.reference_chosen.then(|| self.reference.clone());
        self.move_to(doc, scene, self.site);
        if let Some(reference) = chosen {
            // It was accepted for this wall before.
            let _ = self.set_reference(doc, reference);
        }
    }

    /// Starts again at a click on the same or another wall.
    pub fn move_to(&mut self, doc: &Document, scene: &Scene, site: Site) {
        if let Some(fresh) = Draft::new(self.kind, doc, scene, site) {
            // A width the second click filled goes with it.
            if self.second.as_ref().is_some_and(|s| s.width == self.width) {
                self.width.clear();
            }
            let (width, height, sill) = (
                std::mem::take(&mut self.width),
                std::mem::take(&mut self.height),
                std::mem::take(&mut self.sill),
            );
            let chosen = self.anchor_chosen.then_some(self.anchor);
            *self = Draft {
                width,
                height,
                sill,
                ..fresh
            };
            if let Some(anchor) = chosen {
                self.set_anchor(anchor);
            }
        }
    }

    /// Re-picks the reference; refused if it has no coordinate on the
    /// host's axis.
    pub fn set_reference(&mut self, doc: &Document, picked: Picked) -> Result<(), &'static str> {
        if picked.axis.is_some_and(|a| a != self.site.along) {
            return Err(
                "that reference does not lie along the wall: pick a face, edge or datum \
                        across it",
            );
        }
        let at = coordinate(doc, &picked.reference, self.site.along)
            .ok_or("that reference has no position along the wall")?;
        self.reference = picked;
        self.reference_at = at;
        self.reference_chosen = true;
        self.refresh();
        Ok(())
    }

    /// Chooses which edge of the opening the offset runs to; the opening
    /// stays where it was clicked, so the offset follows.
    pub fn set_anchor(&mut self, anchor: OpeningEdge) {
        self.anchor = anchor;
        self.anchor_chosen = true;
        self.refresh();
    }

    /// CreateOpening for the draft: the typed offset, and each typed size
    /// as user-stated (blank ones are left to the catalog defaults). A door
    /// sends no sill, whatever the draft still holds (T-248).
    pub fn action(&self, unit: ProjectUnit) -> Result<Action, String> {
        let offset = parse_signed(&self.offset, unit).map_err(|e| format!("offset: {e}"))?;
        let size = |name: &str, text: &str| -> Result<Option<Sourced<Length>>, String> {
            if text.trim().is_empty() {
                return Ok(None);
            }
            parse_value(text, unit)
                .map(|value| {
                    Some(Sourced {
                        value,
                        source: Source::UserStated,
                    })
                })
                .map_err(|e| format!("{name}: {e}"))
        };
        Ok(Action::CreateOpening(CreateOpening {
            kind: self.kind,
            host: self.site.host,
            reference: self.reference.reference,
            anchor: self.anchor,
            offset: Sourced {
                value: offset,
                source: Source::UserStated,
            },
            width: size("width", &self.width)?,
            height: size("height", &self.height)?,
            sill: if has_sill(self.kind) {
                size("sill", &self.sill)?
            } else {
                None
            },
            centered: false,
        }))
    }
}

/// How a reference is named for the user.
pub fn reference_name(doc: &Document, reference: &Reference) -> String {
    let wall = |id: &Uuid| {
        doc.walls
            .get(id)
            .map_or_else(String::new, |w| w.label.to_string())
    };
    match reference {
        Reference::WallFace { wall: w, side, .. } => format!(
            "{} {} face",
            wall(w),
            if *side == WallSide::Left {
                "left"
            } else {
                "right"
            }
        ),
        Reference::WallCenter { wall: w } => format!("{} center", wall(w)),
        Reference::Node { .. } => "a node".to_string(),
        Reference::OpeningEdge { edge, .. } => format!("an opening's {}", edge_name(*edge)),
        Reference::ItemEdge { .. } | Reference::ItemCenter { .. } => "an item".to_string(),
        Reference::Datum { datum } => doc.datums.get(datum).map_or_else(
            || "a datum".to_string(),
            |d| format!("datum \"{}\"", d.name),
        ),
    }
}

/// MoveOpening that retypes an existing opening's offset: its anchor edge
/// moves by the difference, in coordinates (8.7 turns it into an edit of the
/// driving constraint).
pub fn retype_action(doc: &Document, opening: Uuid, typed: Length) -> Result<Action, String> {
    let o = doc.openings.get(&opening).ok_or("no such opening")?;
    let host = doc.walls.get(&o.host).ok_or("no host wall")?;
    let delta = typed
        .nanometers()
        .checked_sub(o.offset.value.nanometers())
        .and_then(|d| d.checked_mul(sign(host.direction)))
        .ok_or("that offset is out of range")?;
    Ok(Action::MoveOpening(MoveOpening {
        opening,
        motion: Motion::Delta {
            delta: Length::from_nanometers(delta),
            source: None,
        },
        edit: None,
        absorb: Vec::new(),
    }))
}

/// SetOpeningSize for the sizes typed on a selected opening, in the order
/// width, height, sill. A blank box leaves that size unchanged (Q-87); None
/// when all three are blank, an error naming the box that does not parse.
pub fn resize_action(
    opening: Uuid,
    typed: &[String; 3],
    unit: ProjectUnit,
) -> Result<Option<Action>, String> {
    let mut sizes = [None; 3];
    for ((slot, text), name) in sizes.iter_mut().zip(typed).zip(SIZE_NAMES) {
        if !text.trim().is_empty() {
            *slot = Some(parse_value(text, unit).map_err(|e| format!("{name}: {e}"))?);
        }
    }
    let [width, height, sill] = sizes;
    if width.is_none() && height.is_none() && sill.is_none() {
        return Ok(None);
    }
    Ok(Some(Action::SetOpeningSize(SetOpeningSize {
        opening,
        width,
        height,
        sill,
    })))
}

/// The names of the three sizes, in command order.
pub const SIZE_NAMES: [&str; 3] = ["width", "height", "sill"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_sizes_are_left_out_and_all_blank_proposes_nothing() {
        let id = Uuid::from_bytes([1; 16]);
        let t = |a: &str, b: &str, c: &str| [a.to_string(), b.to_string(), c.to_string()];
        let unit = ProjectUnit::Inches;
        assert_eq!(resize_action(id, &t("", " ", ""), unit), Ok(None));
        let Ok(Some(Action::SetOpeningSize(s))) = resize_action(id, &t("", "80", ""), unit) else {
            panic!("a size");
        };
        assert_eq!(s.width, None);
        assert_eq!(s.height, Some(Length::from_nanometers(80 * 25_400_000)));
        assert_eq!(s.sill, None);
        let e = resize_action(id, &t("", "", "x"), unit);
        assert!(e.is_err_and(|e| e.starts_with("sill: ")));
    }

    const IN: i64 = 25_400_000;
    const FT: i64 = 12 * IN;

    fn site_at(dir: i64, at: i64) -> Site {
        Site {
            host: Uuid::from_bytes([1; 16]),
            along: Axis::X,
            dir,
            at,
            across: ((at, 0), (at, 1)),
        }
    }

    #[test]
    fn the_offset_is_signed_toward_node_b() {
        let s = site_at(1, 10 * FT);
        assert_eq!(offset(&s, 4 * FT), Some(Length::from_nanometers(6 * FT)));
        assert_eq!(offset(&s, 12 * FT), Some(Length::from_nanometers(-2 * FT)));
        // A host running toward -X counts the other way.
        let s = site_at(-1, 10 * FT);
        assert_eq!(offset(&s, 4 * FT), Some(Length::from_nanometers(-6 * FT)));
        assert_eq!(offset(&s, 12 * FT), Some(Length::from_nanometers(2 * FT)));
    }

    #[test]
    fn the_anchor_is_the_edge_nearer_the_reference() {
        let s = site_at(1, 10 * FT);
        assert_eq!(nearer_edge(&s, 4 * FT), OpeningEdge::Start);
        assert_eq!(nearer_edge(&s, 12 * FT), OpeningEdge::End);
        assert_eq!(nearer_edge(&s, 10 * FT), OpeningEdge::Start);
        let s = site_at(-1, 10 * FT);
        assert_eq!(nearer_edge(&s, 4 * FT), OpeningEdge::End);
        assert_eq!(nearer_edge(&s, 12 * FT), OpeningEdge::Start);
    }

    /// With the Center anchor, a middle off the 1/16 in grid is shown with ~
    /// and refused, not rounded (T-252, Q-104, 5.3).
    #[test]
    fn a_center_off_the_grid_is_not_rounded() {
        let sixteenth = IN / 16;
        let mut draft = Draft {
            kind: OpeningKind::Door,
            site: site_at(1, 10 * FT),
            host_label: "W-001".to_string(),
            reference: Picked {
                reference: Reference::Node {
                    node: Uuid::from_bytes([2; 16]),
                },
                axis: None,
                name: String::new(),
            },
            reference_at: 0,
            anchor: OpeningEdge::Start,
            anchor_chosen: false,
            offset: String::new(),
            width: format_length(Length::from_nanometers(FT + sixteenth)),
            height: String::new(),
            sill: String::new(),
            reference_chosen: false,
            second: Some(Second {
                at: 11 * FT + sixteenth,
                width: String::new(),
            }),
            offset_set: String::new(),
            unit: ProjectUnit::Inches,
        };
        draft.set_anchor(OpeningEdge::Center);
        assert!(draft.offset.starts_with('~'), "{}", draft.offset);
        assert!(
            draft
                .action(ProjectUnit::Inches)
                .is_err_and(|e| e.starts_with("offset: "))
        );
    }

    /// T-248: text left in the sill box is neither sent nor read for a door.
    #[test]
    fn a_doors_draft_sends_no_sill() {
        let mut draft = Draft {
            kind: OpeningKind::Door,
            site: site_at(1, 10 * FT),
            host_label: "W-001".to_string(),
            reference: Picked {
                reference: Reference::Node {
                    node: Uuid::from_bytes([2; 16]),
                },
                axis: None,
                name: String::new(),
            },
            reference_at: 4 * FT,
            anchor: OpeningEdge::Start,
            anchor_chosen: false,
            offset: "6'".to_string(),
            width: String::new(),
            height: String::new(),
            sill: String::new(),
            reference_chosen: false,
            second: None,
            offset_set: String::new(),
            unit: ProjectUnit::Inches,
        };
        let sill = |d: &Draft| match d.action(ProjectUnit::Inches) {
            Ok(Action::CreateOpening(c)) => Ok(c.sill.map(|s| s.value.nanometers())),
            Ok(other) => panic!("{other:?}"),
            Err(e) => Err(e),
        };
        for typed in ["30", "x"] {
            draft.sill = typed.to_string();
            draft.kind = OpeningKind::Door;
            assert_eq!(sill(&draft), Ok(None), "{typed}");
        }
        draft.sill = "30".to_string();
        for kind in [OpeningKind::Window, OpeningKind::Opening] {
            draft.kind = kind;
            assert_eq!(sill(&draft), Ok(Some(30 * IN)), "{kind:?}");
        }
    }
}
