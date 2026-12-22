//! Planning the children each operator wants.

use super::regen::{Child, Geometry, LightSpec};
use super::*;

fn sides(props: &Properties) -> Vec<(WallSide, &'static str)> {
    let left = (WallSide::Left, "left");
    let right = (WallSide::Right, "right");
    match text_of(props, "side") {
        Some("left") => vec![left],
        Some("right") => vec![right],
        _ => vec![left, right],
    }
}

fn material_of(doc: &Document, props: &Properties) -> Option<Uuid> {
    text_of(props, "material")
        .and_then(uuid_of)
        .filter(|m| doc.materials.contains_key(m))
}

/// One finished face of a wall, as plan and elevation numbers.
struct Face {
    /// The face's coordinate across the wall's axis.
    across: i128,
    /// The face's extent along the axis.
    lo: i128,
    hi: i128,
    /// Absolute elevation of the wall's base and of the lowest point of its top.
    base: i128,
    top_min: i128,
    /// Each void: its extent along the axis (low, high) and its absolute sill.
    voids: Vec<(i128, i128, i128)>,
}

fn wall_face(doc: &Document, geometry: &Geometry, wall: Uuid, side: WallSide) -> Option<Face> {
    let w = doc.walls.get(&wall)?;
    let footprint = &geometry.footprints.as_ref()?.get(&wall)?.footprint;
    let profile = geometry.profiles.as_ref()?.get(&wall)?;
    let along_x = matches!(w.direction, Direction::PosX | Direction::NegX);
    let across_of = |p: &Point| if along_x { nm(p.y) } else { nm(p.x) };
    let along_of = |p: &Point| if along_x { nm(p.x) } else { nm(p.y) };
    // Left is a quarter turn counterclockwise from the direction.
    let left_is_high = matches!(w.direction, Direction::PosX | Direction::NegY);
    let want_high = left_is_high == (side == WallSide::Left);
    let crosses = footprint.iter().map(across_of);
    let across = if want_high {
        crosses.max()?
    } else {
        crosses.min()?
    };
    let on_face: Vec<i128> = footprint
        .iter()
        .filter(|p| across_of(p) == across)
        .map(along_of)
        .collect();
    let (lo, hi) = (*on_face.iter().min()?, *on_face.iter().max()?);
    let top_min = profile.top_edge.iter().map(|(_, h)| nm(*h)).min()?;
    let voids = profile
        .voids
        .iter()
        .map(|v| {
            let (a, b) = (nm(v.start), nm(v.end));
            (a.min(b), a.max(b), nm(v.sill))
        })
        .collect();
    Some(Face {
        across,
        lo,
        hi,
        base: nm(profile.base),
        top_min,
        voids,
    })
}

/// What a wall covering has besides its place and size.
struct Made {
    feature: Uuid,
    kind: CoveringKind,
    storey: Uuid,
    material: Option<Uuid>,
}

fn wall_covering(
    made: &Made,
    wall: (Uuid, WallSide),
    face: &Face,
    run: (i128, i128),
    size: (i128, i128),
) -> Option<Covering> {
    Some(Covering {
        feature: made.feature,
        kind: made.kind,
        storey: made.storey,
        host: CoveringHost::Wall {
            wall: wall.0,
            side: wall.1,
            face: to_len(face.across)?,
            start: to_len(run.0)?,
            end: to_len(run.1)?,
        },
        bottom: to_len(face.base)?,
        height: to_len(size.0)?,
        thickness: to_len(size.1)?,
        material: made.material,
    })
}

pub(super) fn plan_baseboard(
    doc: &Document,
    geometry: &Geometry,
    feature: Uuid,
    f: &Feature,
    props: &Properties,
) -> Option<Vec<(Uuid, Child)>> {
    let height = nm(length_of(props, "height")?);
    let thickness = nm(length_of(props, "thickness")?);
    let material = material_of(doc, props);
    // Only when the walls can be built; otherwise keep what is there.
    geometry.footprints.as_ref()?;
    let mut out = Vec::new();
    for target in &f.targets {
        let Some(wall) = doc.walls.get(target) else {
            continue;
        };
        for (side, name) in sides(props) {
            let Some(face) = wall_face(doc, geometry, *target, side) else {
                continue;
            };
            // Openings whose sill is below the strip's top interrupt it.
            let mut blocked: Vec<(i128, i128)> = face
                .voids
                .iter()
                .filter(|(_, _, sill)| sill - face.base < height)
                .map(|(a, b, _)| (*a, *b))
                .collect();
            blocked.sort();
            let mut runs = Vec::new();
            let mut at = face.lo;
            for (a, b) in blocked {
                if a > at {
                    runs.push((at, a.min(face.hi)));
                }
                at = at.max(b);
            }
            if at < face.hi {
                runs.push((at, face.hi));
            }
            let runs = runs.into_iter().filter(|(a, b)| a < b);
            for (n, run) in runs.enumerate() {
                let made = Made {
                    feature,
                    kind: CoveringKind::Baseboard,
                    storey: wall.storey,
                    material,
                };
                let covering =
                    wall_covering(&made, (*target, side), &face, run, (height, thickness));
                if let Some(c) = covering {
                    out.push((
                        Uuid::derive(*target, "baseboard", &format!("{name}:{n}")),
                        Child::Covering(c),
                    ));
                }
            }
        }
    }
    Some(out)
}

pub(super) fn plan_wall_finish(
    doc: &Document,
    geometry: &Geometry,
    feature: Uuid,
    f: &Feature,
    props: &Properties,
) -> Option<Vec<(Uuid, Child)>> {
    let thickness = nm(length_of(props, "thickness")?);
    let stated = length_of(props, "height").map(nm);
    let material = material_of(doc, props);
    geometry.footprints.as_ref()?;
    let mut out = Vec::new();
    for target in &f.targets {
        let Some(wall) = doc.walls.get(target) else {
            continue;
        };
        for (side, name) in sides(props) {
            let Some(face) = wall_face(doc, geometry, *target, side) else {
                continue;
            };
            let height = stated.unwrap_or(face.top_min - face.base);
            if height <= 0 || face.lo >= face.hi {
                continue;
            }
            let made = Made {
                feature,
                kind: CoveringKind::WallFinish,
                storey: wall.storey,
                material,
            };
            let covering = wall_covering(
                &made,
                (*target, side),
                &face,
                (face.lo, face.hi),
                (height, thickness),
            );
            if let Some(c) = covering {
                out.push((
                    Uuid::derive(*target, "wall_finish", &format!("{name}:0")),
                    Child::Covering(c),
                ));
            }
        }
    }
    Some(out)
}

pub(super) fn plan_floor_finish(
    doc: &Document,
    feature: Uuid,
    f: &Feature,
    props: &Properties,
) -> Vec<(Uuid, Child)> {
    let Some(thickness) = length_of(props, "thickness") else {
        return Vec::new();
    };
    let material = material_of(doc, props);
    let mut out = Vec::new();
    for target in &f.targets {
        let Some(slab) = doc.slabs.get(target) else {
            continue;
        };
        let Some(storey) = doc.storeys.get(&slab.storey) else {
            continue;
        };
        // The finish lies on the slab's top.
        let Some(top) = to_len(nm(storey.elevation.value) + nm(slab.elevation.value)) else {
            continue;
        };
        out.push((
            Uuid::derive(*target, "floor_finish", "floor:0"),
            Child::Covering(Covering {
                feature,
                kind: CoveringKind::FloorFinish,
                storey: slab.storey,
                host: CoveringHost::Slab { slab: *target },
                bottom: top,
                height: thickness,
                thickness,
                material,
            }),
        ));
    }
    out
}

/// Whether the point is strictly inside the polygon (never on its edge).
fn strictly_inside(poly: &[Point], x: i128, y: i128) -> bool {
    let mut inside = false;
    for (i, a) in poly.iter().enumerate() {
        let b = poly.get((i + 1) % poly.len()).unwrap_or(a);
        let (ax, ay, bx, by) = (nm(a.x), nm(a.y), nm(b.x), nm(b.y));
        // On the edge.
        let cross = (bx - ax) * (y - ay) - (by - ay) * (x - ax);
        if cross == 0 && x >= ax.min(bx) && x <= ax.max(bx) && y >= ay.min(by) && y <= ay.max(by) {
            return false;
        }
        if (ay > y) != (by > y) {
            // The edge crosses the horizontal through the point; is the
            // crossing to its right?
            let to_right = if by > ay {
                (x - ax) * (by - ay) < (bx - ax) * (y - ay)
            } else {
                (x - ax) * (by - ay) > (bx - ax) * (y - ay)
            };
            if to_right {
                inside = !inside;
            }
        }
    }
    inside
}

/// `count` positions `spacing` apart, centered in `lo..hi` and rounded to
/// the 1/16 in grid: as many as fit, and at least one.
fn centered_positions(lo: i128, hi: i128, spacing: i128) -> Vec<i128> {
    let width = hi - lo;
    let count = (width / spacing).max(1);
    let first = lo + (width - (count - 1) * spacing) / 2;
    let grid = i128::from(GRID_NM);
    (0..count)
        .map(|i| (first + i * spacing + grid / 2).div_euclid(grid) * grid)
        .collect()
}

pub(super) fn plan_lights(doc: &Document, f: &Feature, props: &Properties) -> Vec<(Uuid, Child)> {
    let fixture = text_of(props, "fixture")
        .and_then(uuid_of)
        .filter(|id| doc.element_types.contains_key(id));
    let (Some(fixture), Some(sx), Some(sy), Some(lumens), Some(kelvin)) = (
        fixture,
        length_of(props, "spacing_x").map(nm),
        length_of(props, "spacing_y").map(nm),
        integer_of(props, "lumens").and_then(|v| u32::try_from(v).ok()),
        integer_of(props, "kelvin").and_then(|v| u32::try_from(v).ok()),
    ) else {
        return Vec::new();
    };
    if sx <= 0 || sy <= 0 {
        return Vec::new();
    }
    // A catalog fixture says what kind of light it is; any other type gets
    // the rect light the grid always placed.
    let emitter = catalog_light(doc, fixture);
    let source = |name: &str| {
        if f.proposed.iter().any(|p| p == name) {
            Source::Proposed
        } else {
            Source::UserStated
        }
    };
    let mut out = Vec::new();
    for target in &f.targets {
        let Some(space) = doc.spaces.get(target) else {
            continue;
        };
        let xs: Vec<i128> = space.boundary.iter().map(|p| nm(p.x)).collect();
        let ys: Vec<i128> = space.boundary.iter().map(|p| nm(p.y)).collect();
        let (Some(x0), Some(x1), Some(y0), Some(y1)) = (
            xs.iter().min(),
            xs.iter().max(),
            ys.iter().min(),
            ys.iter().max(),
        ) else {
            continue;
        };
        let cols = centered_positions(*x0, *x1, sx);
        for (row, y) in centered_positions(*y0, *y1, sy).into_iter().enumerate() {
            for (col, x) in cols.iter().enumerate() {
                if !strictly_inside(&space.boundary, *x, y) {
                    continue;
                }
                let (Some(px), Some(py)) = (to_len(*x), to_len(y)) else {
                    continue;
                };
                out.push((
                    Uuid::derive(*target, "ceiling_light_grid", &format!("{row}:{col}")),
                    Child::Light(LightSpec {
                        storey: space.storey,
                        element_type: fixture,
                        at: Point { x: px, y: py },
                        light: Light {
                            kind: emitter.as_ref().map_or(LightKind::Rect, |e| e.kind),
                            cone: emitter.as_ref().and_then(|e| e.cone.clone()),
                            lumens: Sourced {
                                value: lumens,
                                source: source("lumens"),
                            },
                            kelvin: Sourced {
                                value: kelvin,
                                source: source("kelvin"),
                            },
                            ies: None,
                        },
                    }),
                ));
            }
        }
    }
    out
}
