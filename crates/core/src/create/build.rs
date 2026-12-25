//! Applying the creation commands.

use super::*;

fn need<T>(map: &BTreeMap<Uuid, T>, id: Uuid) -> Result<(), CommandError> {
    if map.contains_key(&id) {
        Ok(())
    } else {
        Err(CommandError::UnknownEntity(id))
    }
}

pub(crate) fn fresh<T>(map: &BTreeMap<Uuid, T>, id: Uuid) -> Result<Uuid, CommandError> {
    if map.contains_key(&id) {
        Err(CommandError::IdCollision(id))
    } else {
        Ok(id)
    }
}

fn reference_exists(doc: &Document, r: &Reference) -> Result<(), CommandError> {
    match *r {
        Reference::Node { node } => need(&doc.nodes, node),
        Reference::WallFace { wall, .. } | Reference::WallCenter { wall } => need(&doc.walls, wall),
        Reference::OpeningEdge { opening, .. } => need(&doc.openings, opening),
        Reference::ItemEdge { item, .. } | Reference::ItemCenter { item } => {
            need(&doc.occurrences, item)
        }
        Reference::Datum { datum } => need(&doc.datums, datum),
    }
}

fn boundary_exists(doc: &Document, b: &Boundary) -> Result<(), CommandError> {
    match b {
        Boundary::Explicit { .. } => Ok(()),
        Boundary::FromSpace { space } => need(&doc.spaces, *space),
        Boundary::FromSpaces { spaces } => {
            if spaces.is_empty() {
                return Err(invalid("a boundary from spaces needs at least one space"));
            }
            spaces.iter().try_for_each(|s| need(&doc.spaces, *s))
        }
    }
}

fn label(doc: &mut Document, prefix: &str) -> Result<crate::identity::Label, CommandError> {
    doc.labels
        .allocate(prefix)
        .map_err(|e| CommandError::InvalidArguments(e.to_string()))
}

/// Applies a filled CreateWall: ordinal 0 the wall, 1 its layer set.
pub fn create_wall(
    doc: &mut Document,
    args: &CreateWall,
    new_id: impl Fn(u32) -> Uuid,
) -> Result<(), CommandError> {
    let mut a = args.clone();
    fill_wall(doc, &mut a)?;
    need(&doc.storeys, a.storey)?;
    need(&doc.nodes, a.node_a)?;
    need(&doc.nodes, a.node_b)?;
    if a.node_a == a.node_b {
        return Err(invalid("node_a and node_b must differ"));
    }
    let (Some(layers), Some(left_extent), Some(base_offset), Some(top), Some(join_priority)) = (
        a.layers,
        a.left_extent,
        a.base_offset,
        a.top,
        a.join_priority,
    ) else {
        return Err(invalid("wall defaults were not filled"));
    };
    if layers.is_empty() {
        return Err(invalid("a wall needs at least one layer"));
    }
    if let WallTop::Roof { roof } = &top {
        need(&doc.roofs, *roof)?;
    }
    for layer in &layers {
        ensure_material(doc, layer.material)?;
    }
    let id = fresh(&doc.walls, new_id(0))?;
    let set = fresh(&doc.layer_sets, new_id(1))?;
    let label = label(doc, "W")?;
    doc.layer_sets.insert(
        set,
        LayerSet {
            name: format!("{label} layers"),
            layers,
        },
    );
    doc.walls.insert(
        id,
        Wall {
            label,
            storey: a.storey,
            node_a: a.node_a,
            node_b: a.node_b,
            direction: a.direction,
            layer_set: set,
            left_extent,
            base_offset,
            top,
            join_priority,
            function: a.function,
        },
    );
    Ok(())
}

/// Applies a filled AddConstraint.
pub fn add_constraint(
    doc: &mut Document,
    args: &AddConstraint,
    id: Uuid,
) -> Result<(), CommandError> {
    let mut a = args.clone();
    fill_constraint(&mut a)?;
    match &a.kind {
        ConstraintKind::Distance { a: ra, b: rb, .. }
        | ConstraintKind::Align { a: ra, b: rb, .. } => {
            reference_exists(doc, ra)?;
            reference_exists(doc, rb)?;
        }
        ConstraintKind::Fixed { reference, .. } => reference_exists(doc, reference)?,
        ConstraintKind::Diagonal {
            a: pa,
            b: pb,
            true_faces,
            ..
        } => {
            for r in [&pa.x, &pa.y, &pb.x, &pb.y].into_iter().chain(true_faces) {
                reference_exists(doc, r)?;
            }
        }
        ConstraintKind::Equal { first, second } => {
            for c in [first, second] {
                match doc.constraints.get(c).map(|c| &c.kind) {
                    Some(ConstraintKind::Distance { .. }) => {}
                    Some(_) => return Err(invalid("Equal must name two Distance constraints")),
                    None => return Err(CommandError::UnknownEntity(*c)),
                }
            }
        }
        ConstraintKind::MinClearance { object, other, .. } => {
            need(&doc.occurrences, *object)?;
            if !doc.occurrences.contains_key(other) && !doc.walls.contains_key(other) {
                return Err(CommandError::UnknownEntity(*other));
            }
        }
    }
    let id = fresh(&doc.constraints, id)?;
    doc.constraints.insert(
        id,
        Constraint {
            kind: a.kind,
            status: a.status.unwrap_or(ConstraintStatus::Driving),
            source: a.source,
            provenance: a.provenance,
        },
    );
    Ok(())
}

/// Applies a filled PlaceOccurrence and stores its solved center (Q-31).
pub fn place_occurrence(
    doc: &mut Document,
    args: &PlaceOccurrence,
    id: Uuid,
) -> Result<(), CommandError> {
    let mut a = args.clone();
    fill_occurrence(&mut a);
    need(&doc.storeys, a.storey)?;
    need(&doc.element_types, a.element_type)?;
    if let Some(Light {
        kind,
        cone: Some(cone),
        ..
    }) = &a.light
    {
        if *kind != LightKind::Spot {
            return Err(invalid("only a spot light has a cone angle"));
        }
        if !(1..=180).contains(&cone.value) {
            return Err(invalid("a cone angle is 1 to 180 degrees"));
        }
    }
    let initial = match &a.placement {
        Placement::Floor { x, y, .. } | Placement::CeilingMounted { x, y, .. } => Point {
            x: x.value,
            y: y.value,
        },
        Placement::WallMounted {
            wall, reference, ..
        } => {
            need(&doc.walls, *wall)?;
            reference_exists(doc, reference)?;
            Point {
                x: Length::from_nanometers(0),
                y: Length::from_nanometers(0),
            }
        }
    };
    let id = fresh(&doc.occurrences, id)?;
    let label = label(doc, "EQ")?;
    let Some(clearance) = a.clearance else {
        return Err(invalid("clearance default was not filled"));
    };
    doc.occurrences.insert(
        id,
        Occurrence {
            label,
            name: None,
            storey: a.storey,
            element_type: a.element_type,
            placement: a.placement,
            clearance,
            fixed: a.fixed,
            overlap_allowed: a.overlap_allowed,
            light: a.light,
            center: initial,
        },
    );
    let solution = LayerA::default().solve(doc).map_err(CommandError::Solve)?;
    if let (Some(center), Some(o)) = (solution.occurrences.get(&id), doc.occurrences.get_mut(&id)) {
        o.center = *center;
    }
    Ok(())
}

pub fn create_datum(doc: &mut Document, args: &CreateDatum, id: Uuid) -> Result<(), CommandError> {
    let id = fresh(&doc.datums, id)?;
    doc.datums.insert(
        id,
        Datum {
            name: args.name.clone(),
            geometry: args.geometry,
        },
    );
    Ok(())
}

pub fn create_material(
    doc: &mut Document,
    args: &CreateMaterial,
    id: Uuid,
) -> Result<(), CommandError> {
    let id = fresh(&doc.materials, id)?;
    doc.materials.insert(
        id,
        Material {
            name: args.name.clone(),
            asset: None,
            tile_size: args.tile_size,
            fidelity: Fidelity::Proxy,
            proxy: args.proxy.unwrap_or_default(),
            transparency: None,
            properties: args.properties.clone(),
        },
    );
    Ok(())
}

pub fn create_space(doc: &mut Document, args: &CreateSpace, id: Uuid) -> Result<(), CommandError> {
    need(&doc.storeys, args.storey)?;
    let finishes = args.finishes.clone().unwrap_or(Finishes {
        floor: None,
        walls: None,
        ceiling: None,
    });
    for m in [finishes.floor, finishes.walls, finishes.ceiling]
        .into_iter()
        .flatten()
    {
        ensure_material(doc, m)?;
    }
    let id = fresh(&doc.spaces, id)?;
    doc.spaces.insert(
        id,
        Space {
            storey: args.storey,
            name: args.name.clone(),
            seed: args.seed,
            boundary: Vec::new(),
            finishes,
        },
    );
    Ok(())
}

pub fn create_slab(doc: &mut Document, args: &CreateSlab, id: Uuid) -> Result<(), CommandError> {
    let mut a = args.clone();
    fill_slab(&mut a);
    need(&doc.storeys, a.storey)?;
    boundary_exists(doc, &a.boundary)?;
    let (Some(thickness), Some(elevation)) = (a.thickness, a.elevation) else {
        return Err(invalid("slab defaults were not filled"));
    };
    let id = fresh(&doc.slabs, id)?;
    doc.slabs.insert(
        id,
        Slab {
            storey: a.storey,
            boundary: a.boundary,
            thickness,
            elevation,
            material: None,
        },
    );
    Ok(())
}

pub fn create_ceiling(
    doc: &mut Document,
    args: &CreateCeiling,
    id: Uuid,
) -> Result<(), CommandError> {
    let mut a = args.clone();
    fill_ceiling(doc, &mut a)?;
    boundary_exists(doc, &a.boundary)?;
    let Some(thickness) = a.thickness else {
        return Err(invalid("ceiling defaults were not filled"));
    };
    let id = fresh(&doc.ceilings, id)?;
    doc.ceilings.insert(
        id,
        Ceiling {
            storey: a.storey,
            boundary: a.boundary,
            thickness,
            elevation: a.elevation,
            material: None,
        },
    );
    Ok(())
}

pub fn create_roof(doc: &mut Document, args: &CreateRoof, id: Uuid) -> Result<(), CommandError> {
    let mut a = args.clone();
    fill_roof(&mut a)?;
    need(&doc.storeys, a.storey)?;
    boundary_exists(doc, &a.footprint)?;
    for m in a.material_slots.values() {
        need(&doc.materials, *m)?;
    }
    let slope_direction = match (a.slope_direction, &a.ledger) {
        (Some(d), _) => Sourced {
            value: d,
            source: Source::UserStated,
        },
        (None, Some(ledger)) => {
            reference_exists(doc, ledger)?;
            // Replaced from the ledger face at commit (derive_roofs, Q-45).
            Sourced {
                value: Direction::PosX,
                source: Source::Derived,
            }
        }
        (None, None) => return Err(invalid("a roof needs a slope direction or a ledger")),
    };
    let (Some(overhang), Some(thickness), Some(fascia_depth)) =
        (a.overhang, a.thickness, a.fascia_depth)
    else {
        return Err(invalid("roof defaults were not filled"));
    };
    let high_edge_height = match (a.high_edge_height, &a.low_edge_height, &a.pitch) {
        (Some(h), _, _) => h,
        // Replaced from the low edge and the pitch at commit (derive_roofs, Q-68).
        (None, Some(low), Some(_)) => Sourced {
            value: low.value,
            source: Source::Derived,
        },
        (None, _, _) => {
            return Err(invalid(
                "a roof needs a high edge height, or a low edge height and a pitch",
            ));
        }
    };
    if high_edge_height.value.nanometers() <= 0 && high_edge_height.source != Source::Derived {
        return Err(invalid("high edge height must be more than 0"));
    }
    crate::roof_edit::low_below_high(&high_edge_height, a.low_edge_height.as_ref())?;
    let id = fresh(&doc.roofs, id)?;
    doc.roofs.insert(
        id,
        Roof {
            storey: a.storey,
            footprint: a.footprint,
            slope_direction,
            high_edge_height,
            low_edge_height: a.low_edge_height,
            pitch: a.pitch,
            ledger: a.ledger,
            overhang,
            thickness,
            fascia_depth,
            material_slots: a.material_slots,
        },
    );
    Ok(())
}

pub fn create_element_type(
    doc: &mut Document,
    args: &CreateElementType,
    id: Uuid,
) -> Result<(), CommandError> {
    let d = &args.declared_dimensions;
    if [d.width, d.depth, d.height]
        .iter()
        .any(|l| l.nanometers() <= 0)
    {
        return Err(invalid("declared dimensions must be positive"));
    }
    let id = fresh(&doc.element_types, id)?;
    doc.element_types.insert(
        id,
        ElementType {
            name: args.name.clone(),
            declared_dimensions: args.declared_dimensions.clone(),
            fidelity: args.fidelity.unwrap_or(Fidelity::Proxy),
            model: None,
            properties: args.properties.clone(),
            source: args.source.clone(),
            license: args.license.clone(),
        },
    );
    Ok(())
}
