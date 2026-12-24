//! Fiducials, walls and their openings.

use super::*;

pub(super) fn storey_elevation(doc: &Document, id: Uuid) -> Result<i128, GltfError> {
    doc.storeys
        .get(&id)
        .map(|s| i128::from(s.elevation.value.nanometers()))
        .ok_or(GltfError::UnknownStorey(id))
}

/// The face of a wall running `direction` that the planar outline `points`
/// (wound counterclockwise seen from outside) is on: the side it looks
/// straight out of. None for the top, the bottom, the ends and the reveals
/// of openings (T-584).
pub fn wall_face(direction: Direction, points: &[[i128; 3]]) -> Option<WallSide> {
    let [x, y, z] = newell(points);
    // The left normal of the direction.
    let (lx, ly) = match direction {
        Direction::PosX => (0, 1),
        Direction::NegX => (0, -1),
        Direction::PosY => (-1, 0),
        Direction::NegY => (1, 0),
    };
    if z != 0 || x * ly - y * lx != 0 {
        return None;
    }
    match (x * lx + y * ly).signum() {
        1 => Some(WallSide::Left),
        -1 => Some(WallSide::Right),
        _ => None,
    }
}

pub(super) fn fiducials(doc: &Document) -> Vec<Element> {
    let z = doc
        .storeys
        .values()
        .map(|s| i128::from(s.elevation.value.nanometers()))
        .min()
        .unwrap_or(0);
    doc.datums
        .iter()
        .filter_map(|(id, d)| match d.geometry {
            DatumGeometry::Point { x, y } => {
                let mut e = Element::new(*id, "datum", d.name.clone());
                e.at = [i128::from(x.nanometers()), i128::from(y.nanometers()), z];
                Some(e)
            }
            _ => None,
        })
        .collect()
}

/// A wall's surface as one closed solid (Q-70): the footprint, cut at
/// every along coordinate where its outline turns or a void starts or ends
/// into columns, and each column into cells at the wall's base, every void's
/// sill and head below the lowest top, and the top edge (`top`, sorted by
/// along coordinate). A cell is empty when a void covers it. Faces are the
/// cell sides between solid and empty or outside, so faces meet only along
/// whole edges and the welded mesh is watertight. Heights in the top cell
/// follow the top edge, which is linear across each column.
pub(super) fn wall_faces(
    plan: &[P2],
    along_x: bool,
    base: i128,
    top: &[(i128, i128)],
    voids: &[(i128, i128, i128, i128)],
) -> Vec<Vec<P3>> {
    let get = |p: P2| if along_x { p.0 } else { p.1 };
    let other = |p: P2| if along_x { p.1 } else { p.0 };
    let at = |u: i128, v: i128, z: i128| if along_x { [u, v, z] } else { [v, u, z] };
    let top_at = |u: i128| {
        if let Some(e) = top.iter().find(|e| e.0 == u) {
            return e.1;
        }
        let after = top.iter().position(|e| e.0 > u);
        match after {
            Some(0) | None => top
                .iter()
                .min_by_key(|e| (e.0 - u).abs())
                .map_or(base, |e| e.1),
            Some(i) => {
                let (a, b) = (top[i - 1], top[i]);
                a.1 + div_round((b.1 - a.1) * (u - a.0), b.0 - a.0)
            }
        }
    };
    let mut cuts: Vec<i128> = plan.iter().map(|&p| get(p)).collect();
    let (Some(&lo), Some(&hi)) = (cuts.iter().min(), cuts.iter().max()) else {
        return Vec::new();
    };
    for v in voids {
        cuts.extend([v.0, v.1].into_iter().filter(|u| (lo..=hi).contains(u)));
    }
    cuts.sort_unstable();
    cuts.dedup();
    let lowest_top = cuts.iter().map(|&u| top_at(u)).min().unwrap_or(base);
    if lowest_top <= base {
        return Vec::new();
    }
    let mut levels = vec![base];
    for v in voids {
        levels.extend(
            [v.2, v.3]
                .into_iter()
                .filter(|z| *z > base && *z < lowest_top),
        );
    }
    levels.sort_unstable();
    levels.dedup();
    let last = levels.len() - 1;
    let columns: Vec<Option<Vec<P2>>> = cuts
        .windows(2)
        .map(|w| clean(&clip(plan, along_x, Some(w[0]), Some(w[1]))))
        .collect();
    // Cell k of column c spans levels[k] up to levels[k + 1], or to the top.
    let z_hi = |k: usize, u: i128| if k == last { top_at(u) } else { levels[k + 1] };
    let solid = |c: usize, k: usize| {
        if columns.get(c).is_none_or(Option::is_none) {
            return false;
        }
        let (u0, u1) = (cuts[c], cuts[c + 1]);
        let ceiling = z_hi(k, u0).max(z_hi(k, u1));
        !voids
            .iter()
            .any(|v| v.0 <= u0 && u1 <= v.1 && v.2 <= levels[k] && ceiling <= v.3)
    };
    let mut faces = Vec::new();
    for (c, poly) in columns.iter().enumerate() {
        let Some(poly) = poly else {
            continue;
        };
        let (u0, u1) = (cuts[c], cuts[c + 1]);
        let flat = |z: i128, up: bool| -> Vec<P3> {
            let mut f: Vec<P3> = poly.iter().map(|&p| at(get(p), other(p), z)).collect();
            if !up {
                f.reverse();
            }
            f
        };
        if solid(c, 0) {
            faces.push(flat(base, false));
        }
        for k in 0..last {
            if solid(c, k) != solid(c, k + 1) {
                faces.push(flat(levels[k + 1], solid(c, k)));
            }
        }
        if solid(c, last) {
            faces.push(
                poly.iter()
                    .map(|&p| at(get(p), other(p), top_at(get(p))))
                    .collect(),
            );
        }
        let n = poly.len();
        for i in 0..n {
            let (p, q) = (poly[i], poly[(i + 1) % n]);
            let on_cut = get(p) == get(q) && (get(p) == u0 || get(p) == u1);
            if on_cut {
                continue;
            }
            for (k, &lo_z) in levels.iter().enumerate() {
                if solid(c, k) {
                    let (hp, hq) = (z_hi(k, get(p)), z_hi(k, get(q)));
                    faces.push(vec![
                        at(get(p), other(p), lo_z),
                        at(get(q), other(q), lo_z),
                        at(get(q), other(q), hq),
                        at(get(p), other(p), hp),
                    ]);
                }
            }
        }
    }
    // The faces across each cut, between a solid cell and an empty one.
    for (j, &u) in cuts.iter().enumerate() {
        let left = j.checked_sub(1);
        let right = (j + 1 < cuts.len()).then_some(j);
        let section: Vec<i128> = [left, right]
            .into_iter()
            .flatten()
            .filter_map(|c| columns[c].as_ref())
            .flatten()
            .filter(|&&p| get(p) == u)
            .map(|&p| other(p))
            .collect();
        let (Some(&va), Some(&vb)) = (section.iter().min(), section.iter().max()) else {
            continue;
        };
        if va == vb {
            continue;
        }
        for (k, &z0) in levels.iter().enumerate() {
            let sl = left.is_some_and(|c| solid(c, k));
            let sr = right.is_some_and(|c| solid(c, k));
            if sl == sr {
                continue;
            }
            let z1 = z_hi(k, u);
            let mut f = vec![at(u, va, z0), at(u, vb, z0), at(u, vb, z1), at(u, va, z1)];
            // Face +u when the solid side is the lower one.
            let n = newell(&f);
            let along = if along_x { n[0] } else { n[1] };
            if (along > 0) != sl {
                f.reverse();
            }
            faces.push(f);
        }
    }
    faces
}

pub(super) fn walls_and_openings(
    doc: &Document,
    generators: &[archviz_core::OpeningGenerator],
) -> Result<(Vec<Element>, Vec<Element>), GltfError> {
    let geometry = wall_geometry(doc).map_err(GltfError::Geometry)?;
    let profiles = wall_profiles(doc).map_err(GltfError::Geometry)?;
    let (mut walls, mut openings) = (Vec::new(), Vec::new());
    for (id, g) in &geometry {
        let (Some(w), Some(p)) = (doc.walls.get(id), profiles.get(id)) else {
            continue;
        };
        // A demolished wall, and every opening in it, is left out (DEC-16).
        if w.function == Function::Demolished {
            continue;
        }
        let along_x = matches!(w.direction, Direction::PosX | Direction::NegX);
        let plan: Vec<P2> = g.footprint.iter().map(p2).collect();
        let across: Vec<i128> = plan
            .iter()
            .map(|q| if along_x { q.1 } else { q.0 })
            .collect();
        let (Some(&lo), Some(&hi)) = (across.iter().min(), across.iter().max()) else {
            continue;
        };
        let n = |l: archviz_core::Length| i128::from(l.nanometers());
        let base = n(p.base);
        let mut top: Vec<(i128, i128)> = p.top_edge.iter().map(|e| (n(e.0), n(e.1))).collect();
        top.sort_unstable();
        let mut voids: Vec<(i128, i128, i128, i128, Uuid)> = p
            .voids
            .iter()
            .map(|v| {
                let (s, e) = (n(v.start), n(v.end));
                (s.min(e), s.max(e), n(v.sill), n(v.head), v.opening)
            })
            .collect();
        voids.sort_unstable();
        let mut e = Element::new(*id, "wall", w.label.to_string());
        e.runs = Some(w.direction);
        let spans: Vec<_> = voids.iter().map(|v| (v.0, v.1, v.2, v.3)).collect();
        e.faces = wall_faces(&plan, along_x, base, &top, &spans);
        // Collision: flat-topped pieces between, below and above the voids,
        // each up to the highest point of the top edge over it.
        let highest = |a: Option<i128>, b: Option<i128>| {
            top.iter()
                .filter(|t| a.is_none_or(|a| t.0 >= a) && b.is_none_or(|b| t.0 <= b))
                .map(|t| t.1)
                .max()
                .unwrap_or(n(p.top))
        };
        let piece = |e: &mut Element, a: Option<i128>, b: Option<i128>, z0: i128, z1: i128| {
            if let (Some(outline), true) = (clean(&clip(&plan, along_x, a, b)), z1 > z0) {
                e.prisms.push(Prism { outline, z0, z1 });
            }
        };
        let mut from = None;
        for &(a, b, sill, head, opening) in &voids {
            let at_sill = sill;
            let z_top = highest(Some(a), Some(b));
            let sill = sill.max(base).min(z_top);
            let head = head.max(base).min(z_top);
            piece(&mut e, from, Some(a), base, highest(from, Some(a)));
            piece(&mut e, Some(a), Some(b), base, sill);
            piece(&mut e, Some(a), Some(b), head, z_top);
            from = Some(from.map_or(b, |f: i128| f.max(b)));
            let Some(o) = doc.openings.get(&opening) else {
                continue;
            };
            let (kind, t) = match o.kind {
                OpeningKind::Door => ("door", DOOR_THICKNESS),
                OpeningKind::Window => ("window", WINDOW_THICKNESS),
                OpeningKind::Opening => continue,
            };
            let c0 = lo + (hi - lo - i128::from(t)) / 2;
            let c1 = c0 + i128::from(t);
            let panel = if along_x {
                rect(a, c0, b, c1)
            } else {
                rect(c0, a, c1, b)
            };
            let mut d = Element::new(opening, kind, format!("{kind} {opening}"));
            d.extras.insert("host".into(), json!(id.to_string()));
            let void = openings::Void {
                direction: w.direction,
                along: (a, b),
                across: (lo, hi),
                sill: at_sill,
                footprint: &g.footprint,
            };
            (d.opening, d.note) = openings::place(doc, generators, opening, &void);
            d.faces = match &d.opening {
                Some(model) => model.faces(),
                None => extrude(&panel, sill, head),
            };
            openings.push(d);
        }
        piece(&mut e, from, None, base, highest(from, None));
        walls.push(e);
    }
    openings.sort_by_key(|o| o.id);
    Ok((walls, openings))
}
