//! Slabs, ceilings, roofs and equipment.

use super::*;

pub(super) fn slabs_and_ceilings(doc: &Document) -> Result<Vec<Element>, GltfError> {
    let mut out = Vec::new();
    for (id, s) in &doc.slabs {
        let outline = boundary_outline(doc, &s.boundary).map_err(GltfError::Space)?;
        let plan: Vec<P2> = outline.iter().map(p2).collect();
        let top = storey_elevation(doc, s.storey)? + i128::from(s.elevation.value.nanometers());
        let mut e = Element::new(*id, "slab", format!("slab {id}"));
        e.solid(&plan, top - i128::from(s.thickness.value.nanometers()), top);
        out.push(e);
    }
    for (id, c) in &doc.ceilings {
        let outline = boundary_outline(doc, &c.boundary).map_err(GltfError::Space)?;
        let plan: Vec<P2> = outline.iter().map(p2).collect();
        let height = doc
            .ceiling_elevation(c)
            .ok_or(GltfError::UnknownStorey(c.storey))?;
        let bottom = storey_elevation(doc, c.storey)? + i128::from(height.value.nanometers());
        let mut e = Element::new(*id, "ceiling", format!("ceiling {id}"));
        e.solid(
            &plan,
            bottom,
            bottom + i128::from(c.thickness.value.nanometers()),
        );
        out.push(e);
    }
    Ok(out)
}

pub(super) fn roofs(doc: &Document) -> Result<Vec<Element>, GltfError> {
    let mut out = Vec::new();
    for (id, r) in &doc.roofs {
        let g = roof_geometry(doc, *id).map_err(|e| GltfError::Roof(*id, e))?;
        if g.low_height.is_none() {
            return Err(GltfError::RoofWithoutLowHeight(*id));
        }
        let outline = roof_outline(doc, *id).map_err(|e| GltfError::Roof(*id, e))?;
        let Some(plan) = clean(&outline.iter().map(p2).collect::<Vec<_>>()) else {
            continue;
        };
        let level = storey_elevation(doc, r.storey)?;
        // The underside at each corner of the grown outline (DEC-6).
        let mut under = std::collections::BTreeMap::new();
        for &p in &plan {
            let s = match g.axis() {
                Axis::X => p.0,
                Axis::Y => p.1,
            };
            let s = i64::try_from(s)
                .map(Length::from_nanometers)
                .map_err(|_| GltfError::Overflow)?;
            let h = g.underside(s).map_err(|e| GltfError::Roof(*id, e))?;
            under.insert(p, level + i128::from(h.nanometers()));
        }
        let bottom = |p: P2| under.get(&p).copied().unwrap_or(level);
        let t = i128::from(r.thickness.value.nanometers());
        let mut e = Element::new(*id, "roof", format!("roof {id}"));
        e.faces = prism(&plan, bottom, |p| bottom(p) + t);
        // The plane is linear, so its extremes lie at the outline's corners.
        if let (Some(lo), Some(hi)) = (under.values().min(), under.values().max()) {
            e.prisms.push(Prism {
                outline: plan.clone(),
                z0: *lo,
                z1: hi + t,
            });
        }
        out.push(e);
    }
    Ok(out)
}

pub(super) fn equipment(doc: &Document) -> Result<Vec<Element>, GltfError> {
    let mut out = Vec::new();
    for (id, o) in &doc.occurrences {
        let f = footprint(doc, *id).map_err(GltfError::Geometry)?;
        let (z0, z1) = height_range(doc, *id).map_err(GltfError::Geometry)?;
        let (a, b) = (p2(&f.min), p2(&f.max));
        // Its own name, else its label (T-618).
        let name = o.name.clone().unwrap_or_else(|| o.label.to_string());
        let mut e = Element::new(*id, "occurrence", name);
        e.extras
            .insert("element_type".into(), json!(o.element_type.to_string()));
        if let Some(model) = doc.element_types.get(&o.element_type).and_then(|t| t.model) {
            e.extras.insert("model".into(), json!(model.to_string()));
        }
        e.solid(
            &rect(a.0, a.1, b.0, b.1),
            i128::from(z0.nanometers()),
            i128::from(z1.nanometers()),
        );
        out.push(e);
    }
    Ok(out)
}
