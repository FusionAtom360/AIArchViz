//! `barn`: a sliding plank door on a flat rail, shown closed (T-556).
//!
//! The leaf is planks with a Z brace on their face, the two together the
//! leaf thickness the T-551 zone allows, so it reaches exactly the zone's
//! depth from the mount face. Two strap hangers carry it from wheels on the
//! rail, which spans the T-551 track between two end stops and is held off
//! the wall by standoffs. Only the straps stand proud of the zone.
//!
//! The door is built sliding toward node_b on the left face and mirrored for
//! the other sides, so the four are images of one another.

use super::garage::share;
use super::*;
use crate::defaults::doors::*;
use crate::document::{Direction, HostEnd, WallSide, leaf_thickness};
use crate::door_zone::{BarnZone, ZoneShape, door_zone};

pub(super) const GENERATOR: OpeningGenerator = OpeningGenerator {
    handles: |style| matches!(style, OpeningStyle::Barn { .. }),
    build: with_rail,
};

/// The top of the leaf, and the underside and top of the rail, above the sill
/// of an opening `height` high. The model and the T-551 zone both use these.
pub(crate) fn barn_heights(height: Length, rail_height: Length) -> [Length; 3] {
    let n = Length::from_nanometers;
    let (height, above) = (height.nanometers(), rail_height.nanometers());
    let gap = BARN_FLOOR_GAP.nanometers();
    let rail = height.saturating_add(above);
    [
        n(height.saturating_add(gap + BARN_LEAF_EXTRA_HEIGHT.nanometers())),
        n(rail),
        n(rail.saturating_add(BARN_RAIL_SECTION.nanometers())),
    ]
}

/// The barn door as it is drawn when [`opening_model`] refuses it with
/// [`OpeningModelError::NoRoomForRail`]: the leaf alone.
pub fn barn_without_rail(input: &OpeningInput) -> Result<OpeningModel, OpeningModelError> {
    let leaf_only = OpeningGenerator {
        handles: GENERATOR.handles,
        build: |input| Ok(vec![Leaf::of(input)?.slot()?]),
    };
    super::build(&leaf_only, input)
}

fn with_rail(input: &OpeningInput) -> Result<Vec<OpeningSlot>, OpeningModelError> {
    let leaf = Leaf::of(input)?;
    let (zone, track) = slide_zone(input)?;
    if zone.free < zone.needed {
        return Err(OpeningModelError::NoRoomForRail {
            free: zone.free,
            needed: zone.needed,
        });
    }
    // The rail starts at the closed leaf's far edge from the slide side.
    let rail = [leaf.x[0], leaf.x[0] + track];
    Ok(vec![leaf.slot()?, leaf.hardware(rail)?])
}

/// The T-551 zone of the door, and the length of its track along the wall.
fn slide_zone(input: &OpeningInput) -> Result<(BarnZone, i64), OpeningModelError> {
    let none = OpeningModelError::DoesNotFit("the barn door has no slide zone on its wall");
    let Ok(Some(zone)) = door_zone(input.document, input.id) else {
        return Err(none);
    };
    let ZoneShape::Barn(barn) = zone.shape else {
        return Err(none);
    };
    let direction = input
        .document
        .openings
        .get(&input.id)
        .and_then(|o| input.document.walls.get(&o.host))
        .map(|w| w.direction)
        .ok_or(none)?;
    let (min, max) = (barn.track.min, barn.track.max);
    let track = match direction {
        Direction::PosX | Direction::NegX => max.x.nanometers().checked_sub(min.x.nanometers()),
        Direction::PosY | Direction::NegY => max.y.nanometers().checked_sub(min.y.nanometers()),
    };
    Ok((barn, track.ok_or(none)?))
}

/// The leaf as built, before it is mirrored to its side.
struct Leaf {
    x: [i64; 2],
    z: [i64; 2],
    /// The wall face, the planks' two faces and the brace's outer face.
    wall: i64,
    back: i64,
    front: i64,
    outer: i64,
    /// Where the rail's underside is.
    rail_z: i64,
    /// The sum of a point and its mirror image, along x and across y, or
    /// None when that axis, or z, is not mirrored.
    mirror: [Option<i64>; 3],
}

impl Leaf {
    fn of(input: &OpeningInput) -> Result<Leaf, OpeningModelError> {
        let OpeningStyle::Barn {
            slide_toward,
            mount_face,
            overlap,
            standoff,
            rail_height,
            leaf_thickness: stored,
        } = input.style
        else {
            return Err(OpeningModelError::DoesNotFit("not a barn door"));
        };
        let thick = leaf_thickness(stored.as_ref()).value;
        if !(BARN_MIN_LEAF_THICKNESS..=COORDINATE_LIMIT).contains(&thick) {
            return Err(OpeningModelError::BadSize("leaf thickness"));
        }
        let thick = thick.nanometers();
        let brace = BARN_BRACE_THICKNESS.nanometers().min(thick / 2);
        for (what, size) in [
            ("overlap", overlap.value),
            ("standoff", standoff.value),
            ("rail height", rail_height.value),
            ("sill", input.sill),
        ] {
            if size.nanometers() < 0 || size > COORDINATE_LIMIT {
                return Err(OpeningModelError::BadSize(what));
            }
        }
        // Every size is within the coordinate limit, so no sum of a few
        // overflows.
        let width = input.width.nanometers();
        let depth = input.wall_thickness.nanometers();
        let over = overlap.value.nanometers();
        let gap = BARN_FLOOR_GAP.nanometers();
        let [top, rail_z, _] =
            barn_heights(input.height, rail_height.value).map(Length::nanometers);
        let wall = depth - depth / 2;
        let back = wall + standoff.value.nanometers();
        let leaf = Leaf {
            x: [-(width / 2) - over, width - width / 2 + over],
            z: [gap, top],
            wall,
            back,
            front: back + thick - brace,
            outer: back + thick,
            rail_z,
            mirror: [
                (slide_toward.value == HostEnd::NodeA).then_some(width % 2),
                (mount_face.value == WallSide::Right).then_some(depth % 2),
                None,
            ],
        };
        let least = 3 * BARN_BRACE_WIDTH.nanometers();
        if leaf.x[1] - leaf.x[0] < least || top - gap < least {
            return Err(OpeningModelError::DoesNotFit(
                "the opening is too small for a barn door leaf",
            ));
        }
        Ok(leaf)
    }

    /// Vertical planks with a shallow groove between two, and the Z brace.
    fn slot(&self) -> Result<OpeningSlot, OpeningModelError> {
        let [x0, x1] = self.x;
        let [z0, z1] = self.z;
        let plank = BARN_PLANK_WIDTH.nanometers();
        let groove = BARN_GROOVE_WIDTH.nanometers();
        let count = ((x1 - x0 + plank / 2) / plank).max(1);
        // A plank and its groove are two boxes of 12 triangles.
        if count > i64::try_from(TRIANGLE_BUDGET / 24).unwrap_or(i64::MAX) {
            return Err(OpeningModelError::TooManyTriangles);
        }
        let shared = x1 - x0 - (count - 1) * groove;
        let floor = self.front - BARN_GROOVE_DEPTH.nanometers();
        let mut solids = Vec::new();
        let mut end = x0;
        for i in 0..count {
            let start = x0 + share(shared, i, count) + i * groove;
            if i > 0 {
                solids.push(block([end, start], [self.back, floor], self.z));
            }
            end = x0 + share(shared, i + 1, count) + i * groove;
            solids.push(block([start, end], [self.back, self.front], self.z));
        }
        let brace = BARN_BRACE_WIDTH.nanometers();
        let y = [self.front, self.outer];
        solids.push(block(self.x, y, [z0, z0 + brace]));
        solids.push(block(self.x, y, [z1 - brace, z1]));
        // From the foot of the far side up to the head of the slide side.
        solids.push(prism(
            [
                [x0, z0 + brace],
                [x0 + brace, z0 + brace],
                [x1, z1 - brace],
                [x1 - brace, z1 - brace],
            ],
            y,
        ));
        Ok(OpeningSlot {
            name: "leaf",
            material: material([450_000, 300_000, 180_000], 0, 700_000),
            solids: self.placed(solids),
        })
    }

    /// The rail over `rail`, its end stops and standoffs, and the hangers.
    fn hardware(&self, rail: [i64; 2]) -> Result<OpeningSlot, OpeningModelError> {
        let z0 = self.rail_z;
        let z1 = z0 + BARN_RAIL_SECTION.nanometers();
        if z0 < self.z[1] {
            return Err(OpeningModelError::DoesNotFit(
                "the barn door rail is below the top of the leaf",
            ));
        }
        let thick = BARN_RAIL_THICKNESS.nanometers();
        let y0 = self.back + (self.front - self.back - thick) / 2;
        let y = [y0, y0 + thick];
        let mut solids = vec![block(rail, y, [z0, z1])];
        let stop = BARN_STOP_SIZE.nanometers();
        for x in [[rail[0], rail[0] + stop], [rail[1] - stop, rail[1]]] {
            solids.push(block(x, y, [z1, z1 + stop]));
        }

        let half = BARN_STANDOFF_SIDE.nanometers() / 2;
        let inset = BARN_STANDOFF_INSET.nanometers();
        let span = rail[1] - rail[0] - 2 * inset;
        let spacing = BARN_STANDOFF_SPACING.nanometers();
        let spans = ((span + spacing - 1) / spacing).max(1);
        let middle = z0 + (z1 - z0) / 2;
        for i in 0..=spans {
            let at = rail[0] + inset + share(span, i, spans);
            solids.push(block(
                [at - half, at + half],
                [self.wall, y0],
                [middle - half, middle + half],
            ));
        }

        let wheel = BARN_WHEEL_SIZE.nanometers();
        let strap = BARN_STRAP_WIDTH.nanometers() / 2;
        let proud = self.outer + BARN_STRAP_THICKNESS.nanometers();
        let drop = self.z[1] - BARN_BRACE_WIDTH.nanometers();
        let hung = BARN_HANGER_INSET.nanometers();
        for at in [self.x[0] + hung, self.x[1] - hung] {
            solids.push(block(
                [at - strap, at + strap],
                [self.outer, proud],
                [drop, z1 + wheel / 2],
            ));
            solids.push(block(
                [at - wheel / 2, at + wheel / 2],
                [y0, self.outer],
                [z1, z1 + wheel],
            ));
        }
        Ok(OpeningSlot {
            name: "hardware",
            material: material([30_000; 3], 1_000_000, 500_000),
            solids: self.placed(solids),
        })
    }

    /// `solids` on the door's own side. One mirroring turns a face inside
    /// out, so its vertices are then taken backwards.
    fn placed(&self, mut solids: Vec<ModelSolid>) -> Vec<ModelSolid> {
        let flips = self.mirror.iter().flatten().count();
        for face in solids.iter_mut().flatten() {
            for point in face.iter_mut() {
                for (value, sum) in point.iter_mut().zip(self.mirror) {
                    if let Some(sum) = sum {
                        *value = Length::from_nanometers(sum.saturating_sub(value.nanometers()));
                    }
                }
            }
            if flips == 1 {
                face.reverse();
            }
        }
        solids
    }
}

/// A solid from a convex quadrilateral in x and z, counterclockwise seen
/// from -y, carried from `y[0]` to `y[1]`.
fn prism(ring: [[i64; 2]; 4], y: [i64; 2]) -> ModelSolid {
    let n = Length::from_nanometers;
    let at = |p: [i64; 2], y: i64| [n(p[0]), n(y), n(p[1])];
    let [a, b, c, d] = ring;
    let mut faces = vec![
        ring.iter().map(|p| at(*p, y[0])).collect::<ModelFace>(),
        ring.iter().rev().map(|p| at(*p, y[1])).collect(),
    ];
    for (p, q) in [(a, b), (b, c), (c, d), (d, a)] {
        faces.push(vec![at(p, y[0]), at(p, y[1]), at(q, y[1]), at(q, y[0])]);
    }
    faces
}
