//! The center of a floor item from its semantic arguments.

use super::*;

/// Replaces the semantic arguments of a floor `placement` with the item's
/// center, `x` and `y`.
pub(in crate::agent_args) fn floor(
    doc: &Document,
    pending: &Pending,
    item: &Item,
    placement: &mut Map<String, Value>,
    args_path: &str,
    notes: &mut Vec<String>,
) -> Result<()> {
    let pp = format!("{args_path}.placement");
    let dims = item.element_type.and_then(|id| {
        pending.types.get(&id).cloned().or_else(|| {
            doc.element_types
                .get(&id)
                .map(|t| t.declared_dimensions.clone())
        })
    });
    let Some(dims) = dims else {
        return refuse(
            &format!("{args_path}.element_type"),
            "name an element type of the project or one created earlier in this proposal: its size places the item",
        );
    };
    let Some(turns) = placement.get("rotation").and_then(Value::as_u64) else {
        return refuse(&format!("{pp}.rotation"), "is required");
    };
    let (w, d) = (n(dims.width), n(dims.depth));
    let size = if turns % 2 == 0 { [w, d] } else { [d, w] };
    let size_on = |axis: usize| size.get(axis).copied().unwrap_or(0);

    let anchor_path = format!("{pp}.anchor");
    let anchor = match placement.remove("anchor") {
        None => None,
        Some(v) => match v.as_str().and_then(anchor_of) {
            Some(found) => Some(found),
            None => {
                return refuse(
                    &anchor_path,
                    "one of center, north_edge, south_edge, east_edge, west_edge or a north/south _east/west_corner",
                );
            }
        },
    };

    let mut centers = Centers([None, None], [false, false]);
    if placement.contains_key("position") {
        let p = take(doc, placement, "position", &pp)?;
        let (towards, words) = anchor.unwrap_or(([0, 0], "center"));
        let at = format!("{pp}.position");
        for (axis, value) in [p.x, p.y].into_iter().enumerate() {
            let Some(v) = value.map(i128::from) else {
                continue;
            };
            let s = size_on(axis);
            let center = match towards.get(axis) {
                Some(-1) => v + half(s),
                Some(1) => v - s + half(s),
                _ => v,
            };
            centers.put(axis, center, &at)?;
        }
        notes.push(if anchor.is_some() && words != "center" {
            format!("{words}: {}", p.note)
        } else {
            p.note
        });
    } else if anchor.is_some() {
        return refuse(
            &anchor_path,
            "an anchor says which part of the item a position names: give `position`",
        );
    }

    if let Some(v) = placement.remove("against") {
        let at = format!("{pp}.against");
        for (i, a) in list::<Against>(v, &at)?.into_iter().enumerate() {
            let path = format!("{at}[{i}]");
            let side = Side::parse(&a.side, &format!("{path}.side"))?;
            let (face, what) = face(doc, pending, a.target, side, &path)?;
            let center = beside(face, 0, side, size_on(side.axis()));
            centers.put_relative(side.axis(), center, &path)?;
            notes.push(format!("against {what}"));
        }
    }
    if let Some(v) = placement.remove("gap_from") {
        let at = format!("{pp}.gap_from");
        for (i, g) in list::<Gap>(v, &at)?.into_iter().enumerate() {
            let path = format!("{at}[{i}]");
            let side = Side::parse(&g.side, &format!("{path}.side"))?;
            if g.distance < 0 {
                return refuse(
                    &format!("{path}.distance"),
                    "a gap is zero or more; to touch, use `against`",
                );
            }
            let (face, what) = face(doc, pending, g.target, side, &path)?;
            let center = beside(face, i128::from(g.distance), side, size_on(side.axis()));
            centers.put_relative(side.axis(), center, &path)?;
            let gap = format_length(Length::from_nanometers(g.distance));
            notes.push(format!("{gap} from {what}"));
        }
    }
    if let Some(v) = placement.remove("centered_on") {
        let at = format!("{pp}.centered_on");
        let c = Centered::deserialize(v).or_else(|e| refuse(&at, e.to_string()))?;
        let axis = match c.axis.as_str() {
            "x" => 0,
            "y" => 1,
            _ => return refuse(&format!("{at}.axis"), "say x or y"),
        };
        let (center, name) = middle(doc, pending, c.target, axis, &at)?;
        centers.put_relative(axis, center, &at)?;
        notes.push(format!(
            "centered on {name} along {}",
            AXES.get(axis).unwrap_or(&"x")
        ));
    }

    let [Some(cx), Some(cy)] = centers.0 else {
        let missing = if centers.0.first().is_some_and(Option::is_none) {
            "x"
        } else {
            "y"
        };
        return refuse(
            &pp,
            format!(
                "the {missing} position is not given: say it with `position`, `against`, `gap_from` or `centered_on`"
            ),
        );
    };
    let to_nm = |v: i128| i64::try_from(v).map_or_else(|_| refuse(&pp, "length out of range"), Ok);
    let (x, y) = (to_nm(cx)?, to_nm(cy)?);

    if !item.overlap_allowed {
        let bottom = placement
            .get("elevation")
            .and_then(|e| e.get("value"))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let min = footprint_at((cx, cy), (size_on(0), size_on(1))).0;
        let found = Footprint {
            min,
            max: (min.0 + size_on(0), min.1 + size_on(1)),
            bottom: i128::from(bottom),
            height: n(dims.height),
        };
        refuse_overlaps(doc, pending, item, &found, &pp)?;
    }

    let source = placement
        .remove("source")
        .and_then(|v| Source::deserialize(&v).ok())
        .unwrap_or(Source::UserStated);
    for (axis, (name, v)) in [("x", x), ("y", y)].into_iter().enumerate() {
        // A center worked out from a wall or item was not stated by anyone,
        // and neither was one off the grid (5.3).
        let relative = centers.1.get(axis).copied().unwrap_or(false);
        let source = if relative && source == Source::UserStated {
            Source::Derived
        } else {
            source
        };
        let source = crate::grid::source_after_rewrite(source, Length::from_nanometers(v));
        placement.insert(name.into(), json!({"value": v, "source": source}));
    }
    Ok(())
}

/// The new item's plan rectangle and its height above its storey.
struct Footprint {
    min: (i128, i128),
    max: (i128, i128),
    /// The bottom above the storey elevation, and the height.
    bottom: i128,
    height: i128,
}

/// How far two plan rectangles go into each other along their shallower
/// axis; positive when their interiors share area.
fn depth(a: (i128, i128, i128, i128), b: Rect) -> i128 {
    let along = |a0: i128, a1: i128, b0: Length, b1: Length| a1.min(n(b1)) - a0.max(n(b0));
    along(a.0, a.2, b.min.x, b.max.x).min(along(a.1, a.3, b.min.y, b.max.y))
}

fn refuse_overlaps(
    doc: &Document,
    pending: &Pending,
    item: &Item,
    found: &Footprint,
    path: &str,
) -> Result<()> {
    let Some(storey_id) = item.storey else {
        return refuse(path, "the storey is not given");
    };
    let Some(storey) = doc.storeys.get(&storey_id) else {
        return refuse(path, "no such storey");
    };
    let floor = n(storey.elevation.value) + found.bottom;
    let heights = (floor, floor + found.height);
    let stacked = |low: Length, high: Length| heights.0 < n(high) && n(low) < heights.1;
    let rect = Rect {
        min: point(found.min, path)?,
        max: point(found.max, path)?,
    };
    let own = (found.min.0, found.min.1, found.max.0, found.max.1);
    let mut hits: Vec<(String, i128)> = Vec::new();

    let geometry = wall_geometry(doc)
        .or_else(|e| refuse(path, format!("the walls' geometry cannot be built: {e:?}")))?;
    let profiles = wall_profiles(doc)
        .or_else(|e| refuse(path, format!("the walls' geometry cannot be built: {e:?}")))?;
    for (id, wall) in &doc.walls {
        if wall.storey != storey_id || wall.function == Function::Demolished {
            continue;
        }
        let (Some(g), Some(p)) = (geometry.get(id), profiles.get(id)) else {
            continue;
        };
        let polygon = &g.footprint;
        if !stacked(p.base, p.top) {
            continue;
        }
        let shared = interiors_overlap(&rect_points(&rect), polygon)
            .or_else(|e| refuse(path, format!("{e:?}")))?;
        if let (true, Some(bounds)) = (shared, bounding_rect(polygon)) {
            hits.push((crate::echo::name(doc, doc, *id), depth(own, bounds)));
        }
    }
    for (id, other) in &doc.occurrences {
        if other.storey != storey_id || other.overlap_allowed {
            continue;
        }
        let r = footprint(doc, *id).or_else(|e| refuse(path, format!("{e:?}")))?;
        let (low, high) = height_range(doc, *id).or_else(|e| refuse(path, format!("{e:?}")))?;
        let touching =
            own.0 < n(r.max.x) && n(r.min.x) < own.2 && own.1 < n(r.max.y) && n(r.min.y) < own.3;
        if touching && stacked(low, high) {
            hits.push((crate::echo::name(doc, doc, *id), depth(own, r)));
        }
    }
    // Items the same call placed before this one.
    let level = n(storey.elevation.value);
    for placed in pending.items.values() {
        if placed.storey != storey_id || placed.overlap_allowed {
            continue;
        }
        let low = level + placed.bottom;
        if !(heights.0 < low + placed.height && low < heights.1) {
            continue;
        }
        let along = |a0: i128, a1: i128, b0: i128, b1: i128| a1.min(b1) - a0.max(b0);
        let depth = along(own.0, own.2, placed.min.0, placed.max.0).min(along(
            own.1,
            own.3,
            placed.min.1,
            placed.max.1,
        ));
        if depth > 0 {
            hits.push((EARLIER_ITEM.to_string(), depth));
        }
    }
    if hits.is_empty() {
        return Ok(());
    }
    hits.sort();
    let found = hits
        .into_iter()
        .map(|(name, depth)| {
            let clearance = i64::try_from(-depth).unwrap_or(i64::MIN);
            format!(
                "{name} (clearance {})",
                format_length(Length::from_nanometers(clearance))
            )
        })
        .collect::<Vec<_>>();
    refuse(path, format!("the item would overlap {}", found.join(", ")))
}

fn point(at: (i128, i128), path: &str) -> Result<crate::document::Point> {
    let to = |v: i128| {
        i64::try_from(v)
            .map(Length::from_nanometers)
            .or_else(|_| refuse(path, "length out of range"))
    };
    Ok(crate::document::Point {
        x: to(at.0)?,
        y: to(at.1)?,
    })
}
