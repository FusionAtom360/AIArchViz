use super::*;

const IN: i128 = 25_400_000;

/// Replays fixture `name` (optionally with its script rewritten) and
/// returns the committed document.
fn document(name: &str, tag: &str, edit: impl Fn(&str) -> String) -> Result<Document, String> {
    let root = crate::workspace_root();
    let project = temp(&format!("{name}-{tag}"));
    replay(&edit(&script(&root, name)?), &project)?;
    let doc = store::open(&project)
        .map_err(|e| e.message)?
        .history
        .document()
        .clone();
    let _ = std::fs::remove_dir_all(&project);
    Ok(doc)
}

fn xy(p: &Point) -> (i128, i128) {
    (i128::from(p.x.nanometers()), i128::from(p.y.nanometers()))
}

/// The bounding rectangle of a polygon.
fn bounds(points: &[Point]) -> ((i128, i128), (i128, i128)) {
    let v: Vec<_> = points.iter().map(xy).collect();
    let min = |f: fn(&(i128, i128)) -> i128| v.iter().map(f).min().unwrap_or(0);
    let max = |f: fn(&(i128, i128)) -> i128| v.iter().map(f).max().unwrap_or(0);
    ((min(|p| p.0), min(|p| p.1)), (max(|p| p.0), max(|p| p.1)))
}

/// The area a rectilinear polygon shares with an axis-aligned rectangle,
/// exact: the polygon clipped to the rectangle (Sutherland-Hodgman on
/// axis-aligned planes keeps integer vertices), then the shoelace sum.
fn shared_area(poly: &[Point], (lo, hi): ((i128, i128), (i128, i128))) -> i128 {
    let mut v: Vec<(i128, i128)> = poly.iter().map(xy).collect();
    let planes: [(bool, i128, i128); 4] = [
        (true, lo.0, 1),
        (true, hi.0, -1),
        (false, lo.1, 1),
        (false, hi.1, -1),
    ];
    for (on_x, c, sign) in planes {
        let get = |p: (i128, i128)| if on_x { p.0 } else { p.1 };
        let keep = |p: (i128, i128)| (get(p) - c) * sign >= 0;
        let input = std::mem::take(&mut v);
        for i in 0..input.len() {
            let (p, q) = (input[i], input[(i + 1) % input.len()]);
            if keep(p) {
                v.push(p);
            }
            if keep(p) != keep(q) {
                // Rectilinear edges cross an axis plane only when
                // perpendicular to it, so the crossing is exact.
                v.push(if on_x { (c, p.1) } else { (p.0, c) });
            }
        }
    }
    let n = v.len();
    ((0..n)
        .map(|i| v[i].0 * v[(i + 1) % n].1 - v[(i + 1) % n].0 * v[i].1)
        .sum::<i128>()
        / 2)
    .abs()
}

fn area(((x0, y0), (x1, y1)): ((i128, i128), (i128, i128))) -> i128 {
    (x1 - x0) * (y1 - y0)
}

/// Done when: every slab reaches the walls' exterior faces and nothing
/// is open under a door void. Every wall's footprint, and so every void
/// through it, lies on a slab; each fixture has one slab (DEC-5).
#[test]
fn slabs_reach_the_walls_exterior_faces() -> Result<(), String> {
    for name in FIXTURES {
        let doc = document(name, "slab", str::to_string)?;
        assert_eq!(doc.slabs.len(), 1, "{name}: one slab per contiguous floor");
        let slabs: Vec<Vec<Point>> = doc
            .slabs
            .values()
            .map(|s| boundary_outline(&doc, &s.boundary))
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
        for (id, g) in wall_geometry(&doc).map_err(|e| e.to_string())? {
            let rect = bounds(&g.footprint);
            let covered: i128 = slabs.iter().map(|s| shared_area(s, rect)).sum();
            assert_eq!(covered, area(rect), "{name}: wall {id} is not on the slab");
        }
        assert!(
            doc.openings
                .values()
                .any(|o| o.sill.value.nanometers() == 0)
        );
    }
    // The shop's slab: the 216 x 432 in shell and the extension to x = 280.
    let shop = document("shop", "slab-outline", str::to_string)?;
    let outline = shop
        .slabs
        .values()
        .map(|s| boundary_outline(&shop, &s.boundary))
        .next()
        .ok_or("no slab")?
        .map_err(|e| e.to_string())?;
    let inches: Vec<(i128, i128)> = outline
        .iter()
        .map(|p| (xy(p).0 / IN, xy(p).1 / IN))
        .collect();
    assert_eq!(
        inches,
        vec![
            (0, 0),
            (216, 0),
            (216, 36),
            (280, 36),
            (280, 396),
            (216, 396),
            (216, 432),
            (0, 432)
        ]
    );
    Ok(())
}

/// Done when: no roof passes through a wall or ceiling, and the shop
/// roof starts at the east wall's exterior face. A wall whose footprint
/// shares area with a roof's plan follows that roof; a ceiling stays
/// below the underside over it.
#[test]
fn no_roof_passes_through_a_wall_or_ceiling() -> Result<(), String> {
    for name in FIXTURES {
        let doc = document(name, "roof", str::to_string)?;
        assert_eq!(doc.roofs.len(), 1);
        for (roof_id, roof) in &doc.roofs {
            let plan = roof_outline(&doc, *roof_id).map_err(|e| e.to_string())?;
            let g = roof_geometry(&doc, *roof_id).map_err(|e| e.to_string())?;
            let level = doc
                .storeys
                .get(&roof.storey)
                .map(|s| i128::from(s.elevation.value.nanometers()))
                .ok_or("no storey")?;
            for (id, wg) in wall_geometry(&doc).map_err(|e| e.to_string())? {
                let w = doc.walls.get(&id).ok_or("no wall")?;
                if shared_area(&plan, bounds(&wg.footprint)) > 0 {
                    assert_eq!(
                        w.top,
                        WallTop::Roof { roof: *roof_id },
                        "{name}: roof passes through wall {}",
                        w.label
                    );
                }
            }
            for c in doc.ceilings.values() {
                let height = doc.ceiling_elevation(c).ok_or("ceiling without a storey")?;
                let top = i128::from(height.value.nanometers())
                    + i128::from(c.thickness.value.nanometers());
                let outline = boundary_outline(&doc, &c.boundary).map_err(|e| e.to_string())?;
                // The underside is a plane, so over the ceiling it is
                // lowest at one of the ceiling's corners.
                for p in &outline {
                    let s = match g.axis() {
                        archviz_core::Axis::X => p.x,
                        archviz_core::Axis::Y => p.y,
                    };
                    let under =
                        level + i128::from(g.underside(s).map_err(|e| e.to_string())?.nanometers());
                    assert!(top <= under, "{name}: the roof passes through a ceiling");
                }
            }
        }
    }
    let shop = document("shop", "roof-start", str::to_string)?;
    let (id, _) = shop.roofs.iter().next().ok_or("no roof")?;
    let plan = roof_outline(&shop, *id).map_err(|e| e.to_string())?;
    let ((x0, y0), (x1, y1)) = bounds(&plan);
    // The east wall's exterior face is x = 216 in; 12 in overhangs elsewhere.
    assert_eq!([x0, y0, x1, y1].map(|v| v / IN), [216, 24, 292, 408]);
    assert_eq!(x0 % IN, 0);
    Ok(())
}

/// `n / d` rounded half to even (d > 0), written apart from core.
fn half_even(n: i128, d: i128) -> i128 {
    let (q, r) = (n.div_euclid(d), n.rem_euclid(d));
    match (2 * r).cmp(&d) {
        std::cmp::Ordering::Less => q,
        std::cmp::Ordering::Greater => q + 1,
        std::cmp::Ordering::Equal => q + (q & 1),
    }
}

/// Done when: no gap between wall tops and the roof underside. Every
/// vertex of every roof-following wall's top edge is checked to the
/// nanometer against the underside at the same point on both faces,
/// computed here from the stored heights: equal along the slope; across
/// it, level with the higher face, so no face is left below it.
#[test]
fn roof_following_wall_tops_meet_the_underside() -> Result<(), String> {
    let mut checked = 0;
    for name in FIXTURES {
        let doc = document(name, "tops", str::to_string)?;
        let profiles = wall_profiles(&doc).map_err(|e| e.to_string())?;
        let geometry = wall_geometry(&doc).map_err(|e| e.to_string())?;
        for (id, w) in &doc.walls {
            let WallTop::Roof { roof } = &w.top else {
                continue;
            };
            let r = doc.roofs.get(roof).ok_or("no roof")?;
            let g = roof_geometry(&doc, *roof).map_err(|e| e.to_string())?;
            let n = |l: archviz_core::Length| i128::from(l.nanometers());
            let (high, low) = (
                n(r.high_edge_height.value),
                n(r.low_edge_height.as_ref().ok_or("no low edge")?.value),
            );
            let level = doc
                .storeys
                .get(&r.storey)
                .map(|s| n(s.elevation.value))
                .ok_or("no storey")?;
            let sign = match g.slope_direction {
                archviz_core::Direction::PosX | archviz_core::Direction::PosY => 1,
                _ => -1,
            };
            let under = |s: i128| {
                level + high - half_even((s - n(g.high_edge)) * sign * (high - low), n(g.run))
            };
            let along_x = matches!(
                w.direction,
                archviz_core::Direction::PosX | archviz_core::Direction::NegX
            );
            let slope_x = g.axis() == archviz_core::Axis::X;
            let ((x0, y0), (x1, y1)) = bounds(&geometry.get(id).ok_or("no geometry")?.footprint);
            let faces = if along_x { [y0, y1] } else { [x0, x1] };
            let p = profiles.get(id).ok_or("no profile")?;
            assert!(p.top_edge.len() >= 2);
            for &(u, z) in &p.top_edge {
                let z = n(z);
                let at_faces = if along_x == slope_x {
                    [under(n(u)), under(n(u))]
                } else {
                    faces.map(under)
                };
                let highest = at_faces[0].max(at_faces[1]);
                assert_eq!(z, highest, "{name} {} at {}", w.label, n(u));
                assert!(at_faces.iter().all(|&h| z >= h), "gap above {}", w.label);
                checked += 1;
            }
        }
    }
    // Six L-room walls and three extension walls, several vertices each.
    assert!(checked >= 9 * 3, "{checked}");
    Ok(())
}

/// Reverses the order in which walls are created: the single-command
/// wall lines among their own slots, and the walls within each batch.
fn reverse_walls(text: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let single = |l: &str| {
        l.starts_with("apply ")
            && l.matches("\"idempotency_key\"").count() == 1
            && l.contains("\"kind\":\"create_wall\"")
    };
    let slots: Vec<usize> = (0..lines.len()).filter(|&i| single(&lines[i])).collect();
    let moved: Vec<String> = slots.iter().rev().map(|&i| lines[i].clone()).collect();
    for (&slot, line) in slots.iter().zip(moved) {
        lines[slot] = line;
    }
    for line in &mut lines {
        if !line.starts_with("apply ") || single(line) {
            continue;
        }
        let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&line[6..]) else {
            continue;
        };
        let Some(commands) = v["action"]["commands"].as_array_mut() else {
            continue;
        };
        let walls: Vec<usize> = (0..commands.len())
            .filter(|&i| commands[i]["kind"] == "create_wall")
            .collect();
        let reversed: Vec<serde_json::Value> =
            walls.iter().rev().map(|&i| commands[i].clone()).collect();
        for (&slot, c) in walls.iter().zip(reversed) {
            commands[slot] = c;
        }
        *line = format!("apply {v}");
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Done when: reversed wall creation order gives identical wall profiles.
#[test]
fn reversed_wall_creation_gives_identical_profiles() -> Result<(), String> {
    for name in FIXTURES {
        let root = crate::workspace_root();
        let text = script(&root, name)?;
        assert_ne!(reverse_walls(&text), text, "{name}");
        let a = document(name, "order-a", str::to_string)?;
        let b = document(name, "order-b", reverse_walls)?;
        let labels = |d: &Document| -> Vec<String> {
            d.walls.values().map(|w| w.label.to_string()).collect()
        };
        assert_ne!(labels(&a), labels(&b), "{name}: the order did change");
        let pa = wall_profiles(&a).map_err(|e| e.to_string())?;
        let pb = wall_profiles(&b).map_err(|e| e.to_string())?;
        assert_eq!(pa, pb, "{name}");
        assert!(
            pa.values()
                .any(|p| p.top_edge.windows(2).any(|e| e[0].1 != e[1].1))
        );
    }
    Ok(())
}
