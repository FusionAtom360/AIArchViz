//! The door and window markings of the plan and the 3D view (T-552): what
//! core gives of each styled opening, whether core reports its clearance
//! violated, and the words for it on hover.

use std::collections::BTreeSet;

use super::{SlabShape, inside, xy};
use crate::inspect_rows::capitalized;
use crate::viewport::World;
use archviz_core::{
    Document, DoorZone, MIN_JAMB_DISTANCE, OpeningStyle, Rect, Uuid, ViolationKind, WallSide,
    ZoneShape, describe_opening, door_zones, hinge_words, slide_side, validate, window_panes,
};

/// The shape of one marking, in world nanometers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkShape {
    /// A hinged leaf at its swing angle and the arc its free end travels.
    Swing {
        pivot: World,
        open_end: World,
        arc: Vec<World>,
        floor: i64,
    },
    Barn {
        rail: [World; 2],
        closed: (World, World),
        slid: (World, World),
        track: (World, World),
    },
    Garage((World, World)),
    Panes([(World, World); 2]),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoorMark {
    pub opening: Uuid,
    pub shape: MarkShape,
    /// Core reports a door clearance or barn slide violation of it.
    pub conflict: bool,
    pub words: String,
}

fn corners(r: &Rect) -> (World, World) {
    (xy(&r.min), xy(&r.max))
}

/// The four sides of a rectangle.
pub(crate) fn sides((a, b): (World, World)) -> [[World; 2]; 4] {
    let c = [a, (b.0, a.1), b, (a.0, b.1)];
    [[c[0], c[1]], [c[1], c[2]], [c[2], c[3]], [c[3], c[0]]]
}

impl DoorMark {
    /// The solid lines of the marking, each with its width in pixels.
    pub(crate) fn lines(&self) -> Vec<([World; 2], f32)> {
        let thin = |s: [World; 2]| (s, 1.0);
        match &self.shape {
            MarkShape::Swing {
                pivot,
                open_end,
                arc,
                ..
            } => std::iter::once(([*pivot, *open_end], 1.5))
                .chain(arc.windows(2).map(|w| ([w[0], w[1]], 1.0)))
                .collect(),
            MarkShape::Barn { rail, closed, .. } => std::iter::once((*rail, 2.0))
                .chain(sides(*closed).map(|s| (s, 1.5)))
                .collect(),
            MarkShape::Garage(_) => Vec::new(),
            MarkShape::Panes(panes) => panes.iter().flat_map(|p| sides(*p)).map(thin).collect(),
        }
    }

    /// The rectangles drawn dashed.
    pub(crate) fn dashed(&self) -> Option<(World, World)> {
        match &self.shape {
            MarkShape::Barn { slid, .. } => Some(*slid),
            MarkShape::Garage(strip) => Some(*strip),
            _ => None,
        }
    }

    /// The rectangle the pointer is on anywhere inside: a track or a strip.
    pub(crate) fn area(&self) -> Option<(World, World)> {
        match &self.shape {
            MarkShape::Barn { track, .. } => Some(*track),
            MarkShape::Garage(strip) => Some(*strip),
            _ => None,
        }
    }
}

/// The doors core reports a door clearance or barn slide violation of
/// (DEC-62). Both kinds name other things too: a barn slide is the barn
/// door's alone, whatever opening it runs into.
fn violating(doc: &Document) -> BTreeSet<Uuid> {
    let barn = |id: &Uuid| {
        matches!(
            doc.openings.get(id).and_then(|o| o.style.as_ref()),
            Some(OpeningStyle::Barn { .. })
        )
    };
    let mut out = BTreeSet::new();
    for v in validate(doc, MIN_JAMB_DISTANCE).unwrap_or_default() {
        match v.key.kind {
            ViolationKind::DoorClearance => out.extend(v.key.entities),
            ViolationKind::BarnSlide => out.extend(v.key.entities.into_iter().filter(|e| barn(e))),
            _ => {}
        }
    }
    out
}

fn face(side: WallSide) -> &'static str {
    match side {
        WallSide::Left => "the left face",
        WallSide::Right => "the right face",
    }
}

/// The name of the space on the side of the wall `zone` serves.
fn room<'a>(doc: &'a Document, zone: &DoorZone, spaces: &[SlabShape]) -> Option<&'a str> {
    let p = xy(&zone.probe().ok()?);
    let space = spaces.iter().find(|s| inside(&s.outline, p))?;
    doc.spaces.get(&space.id).map(|s| s.name.as_str())
}

/// The door or window in the echo's words, capitalized.
fn named(doc: &Document, id: Uuid) -> String {
    let text = describe_opening(doc, id);
    capitalized(text.strip_prefix("the ").unwrap_or(&text))
}

/// The hover words of a door: what it is, then how it moves.
fn words(doc: &Document, zone: &DoorZone, spaces: &[SlabShape]) -> String {
    let name = named(doc, zone.opening);
    let style = doc
        .openings
        .get(&zone.opening)
        .and_then(|o| o.style.as_ref());
    let room = room(doc, zone, spaces);
    match style {
        Some(OpeningStyle::Hinged {
            hinge, swing_to, ..
        }) => {
            let swings = room.map_or_else(
                || format!("swings toward {}", face(swing_to.value)),
                |r| format!("swings into {r}"),
            );
            let hinge = hinge_words(hinge.value, swing_to.value);
            format!("{name}, {hinge}, {swings}")
        }
        Some(OpeningStyle::Barn {
            slide_toward,
            mount_face,
            ..
        }) => {
            let side = slide_side(slide_toward.value, mount_face.value);
            let mounted = room.map_or_else(
                || format!("mounted on {}", face(mount_face.value)),
                |r| format!("mounted on the {r} side"),
            );
            format!("{name}, slides toward the {side} as seen from the mounted side, {mounted}")
        }
        Some(OpeningStyle::Garage { open_to, .. }) => {
            let toward = room.map_or_else(|| face(open_to.value).to_string(), str::to_string);
            format!("{name}, opens toward {toward}")
        }
        _ => name,
    }
}

fn shape(zone: &DoorZone) -> Option<MarkShape> {
    Some(match &zone.shape {
        ZoneShape::Swing(s) => MarkShape::Swing {
            pivot: xy(&s.pivot),
            open_end: xy(&s.open_end),
            arc: s.arc().ok()?.iter().map(xy).collect(),
            floor: zone.bottom.nanometers(),
        },
        ZoneShape::Barn(b) => MarkShape::Barn {
            rail: [xy(&b.rail.0), xy(&b.rail.1)],
            closed: corners(&b.closed_leaf),
            slid: corners(&b.slid_leaf),
            track: corners(&b.track),
        },
        ZoneShape::Garage(r) => MarkShape::Garage(corners(r)),
    })
}

/// Every marking of the document, doors in opening order, then windows.
/// Core derives the shapes; a document it cannot derive them of has none.
pub(crate) fn read(doc: &Document, spaces: &[SlabShape]) -> Vec<DoorMark> {
    let zones = door_zones(doc).unwrap_or_default();
    let bad = if zones.is_empty() {
        BTreeSet::new()
    } else {
        violating(doc)
    };
    let doors = zones.iter().filter_map(|zone| {
        Some(DoorMark {
            opening: zone.opening,
            shape: shape(zone)?,
            conflict: bad.contains(&zone.opening),
            words: words(doc, zone, spaces),
        })
    });
    let windows = window_panes(doc)
        .unwrap_or_default()
        .into_iter()
        .map(|w| DoorMark {
            opening: w.opening,
            shape: MarkShape::Panes(w.panes.map(|p| corners(&p))),
            conflict: false,
            words: format!("{}, two-pane slider", named(doc, w.opening)),
        });
    doors.chain(windows).collect()
}
