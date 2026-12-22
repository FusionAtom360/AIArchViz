//! Filling the defaults a creation command leaves out.

use super::*;

pub(super) fn invalid(text: &str) -> CommandError {
    CommandError::InvalidArguments(text.to_string())
}

fn fill<T: Clone>(slot: &mut Option<T>, value: T) {
    if slot.is_none() {
        *slot = Some(value);
    }
}

/// Writes every catalog default into `wall` (Q-66).
pub fn fill_wall(doc: &Document, wall: &mut CreateWall) -> Result<(), CommandError> {
    match (&wall.layers, &wall.left_extent) {
        (None, _) => {
            let [(gypsum, _), (stud, _)] = catalog_materials(doc.project.id);
            let (layers, left) = interior_wall(gypsum, stud);
            wall.layers = Some(layers);
            fill(&mut wall.left_extent, left);
        }
        (Some(_), None) => return Err(invalid("left_extent is required with layers")),
        (Some(_), Some(_)) => {}
    }
    fill(&mut wall.base_offset, proposed(WALL_BASE_OFFSET));
    fill(&mut wall.top, WallTop::Storey);
    fill(&mut wall.join_priority, 0);
    Ok(())
}

/// Writes the default status and, for a Measured Distance, the 7.5 tolerance.
pub fn fill_constraint(c: &mut AddConstraint) -> Result<(), CommandError> {
    if let ConstraintKind::Diagonal {
        value, tolerance, ..
    } = &c.kind
    {
        // A diagonal is always Reference (7.8).
        if c.status == Some(ConstraintStatus::Driving) {
            return Err(invalid("a diagonal is always a reference"));
        }
        if tolerance.is_some_and(|t| t.nanometers() < 0) {
            return Err(invalid("tolerance must not be negative"));
        }
        if value.nanometers() <= 0 {
            return Err(invalid("a diagonal must be longer than zero"));
        }
        c.status = Some(ConstraintStatus::Reference);
        return Ok(());
    }
    fill(&mut c.status, ConstraintStatus::Driving);
    if let ConstraintKind::Distance { tolerance, .. } = &mut c.kind {
        if tolerance.is_some_and(|t| t.nanometers() < 0) {
            return Err(invalid("tolerance must not be negative"));
        }
        match (c.source, tolerance.is_some()) {
            (Source::Measured, _) => fill(tolerance, MEASURED_TOLERANCE),
            (_, true) => return Err(invalid("a tolerance needs source measured")),
            (_, false) => {}
        }
    }
    Ok(())
}

pub fn fill_occurrence(o: &mut PlaceOccurrence) {
    fill(
        &mut o.clearance,
        Clearance {
            front: proposed(CLEARANCE),
            back: proposed(CLEARANCE),
            left: proposed(CLEARANCE),
            right: proposed(CLEARANCE),
        },
    );
    if let Some(light) = &mut o.light
        && light.kind == LightKind::Spot
    {
        fill(
            &mut light.cone,
            Sourced {
                value: crate::defaults::fixtures::CAN_CONE,
                source: Source::Proposed,
            },
        );
    }
}

pub fn fill_slab(s: &mut CreateSlab) {
    fill(&mut s.thickness, proposed(SLAB_THICKNESS));
    fill(&mut s.elevation, proposed(Length::from_nanometers(0)));
}

pub fn fill_ceiling(doc: &Document, c: &mut CreateCeiling) -> Result<(), CommandError> {
    fill(&mut c.thickness, proposed(CEILING_THICKNESS));
    // A blank elevation stays None: it follows the storey (DEC-21).
    if !doc.storeys.contains_key(&c.storey) {
        return Err(CommandError::UnknownEntity(c.storey));
    }
    Ok(())
}

pub fn fill_roof(r: &mut CreateRoof) -> Result<(), CommandError> {
    match (&r.slope_direction, &r.ledger) {
        (None, None) => return Err(invalid("a roof needs a slope direction or a ledger")),
        (Some(_), Some(_)) => {
            return Err(invalid(
                "a ledger derives the slope direction; give one, not both",
            ));
        }
        _ => {}
    }
    fill(
        &mut r.overhang,
        Overhang {
            pos_x: proposed(EAVE_OVERHANG),
            neg_x: proposed(EAVE_OVERHANG),
            pos_y: proposed(EAVE_OVERHANG),
            neg_y: proposed(EAVE_OVERHANG),
        },
    );
    fill(&mut r.thickness, proposed(ROOF_THICKNESS));
    fill(&mut r.fascia_depth, proposed(FASCIA_DEPTH));
    // Q-91 (b): neither a pitch nor a low edge takes the catalog pitch.
    if r.pitch.is_none() && r.low_edge_height.is_none() {
        r.pitch = Some(Sourced {
            value: ROOF_PITCH,
            source: Source::Proposed,
        });
    }
    Ok(())
}

pub fn fill_element_type(t: &mut CreateElementType) {
    fill(&mut t.fidelity, Fidelity::Proxy);
}
