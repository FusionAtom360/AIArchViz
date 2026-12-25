//! Applying a command to a document.

use super::*;

/// Removes `id`, unless an Equal names it (Q-82 (a)).
fn remove_constraint(doc: &mut Document, id: Uuid) -> Result<(), CommandError> {
    if !doc.constraints.contains_key(&id) {
        return Err(CommandError::UnknownEntity(id));
    }
    let by = doc.constraints.iter().find_map(|(other, c)| match c.kind {
        ConstraintKind::Equal { first, second } if first == id || second == id => Some(*other),
        _ => None,
    });
    if let Some(by) = by {
        return Err(CommandError::ConstraintInUse { constraint: id, by });
    }
    doc.constraints.remove(&id);
    Ok(())
}

fn set_dimension(doc: &mut Document, args: &SetConstraintValue) -> Result<(), CommandError> {
    let value = args.value;
    let stated = |s: &mut Sourced<Length>| {
        *s = Sourced {
            value,
            source: args.source.unwrap_or(Source::UserStated),
        };
    };
    match args.target {
        DimensionTarget::Constraint { constraint } => {
            let c = doc
                .constraints
                .get_mut(&constraint)
                .ok_or(CommandError::UnknownEntity(constraint))?;
            match &mut c.kind {
                ConstraintKind::Distance { value: v, .. }
                | ConstraintKind::Fixed { value: v, .. } => *v = value,
                _ => return Err(CommandError::NotADimension(constraint)),
            }
            if let Some(status) = args.status {
                c.status = status;
            }
            if let Some(source) = args.source {
                c.source = source;
            }
            return Ok(());
        }
        _ if args.status.is_some() => {
            return Err(CommandError::InvalidArguments(
                "status applies only to a constraint".into(),
            ));
        }
        DimensionTarget::OpeningOffset { opening } => {
            let o = doc
                .openings
                .get_mut(&opening)
                .ok_or(CommandError::UnknownEntity(opening))?;
            stated(&mut o.offset);
            // An explicit offset is the user's: no longer centered (Q-126).
            o.centered = false;
        }
        DimensionTarget::OccurrenceOffset { occurrence } => {
            let o = doc
                .occurrences
                .get_mut(&occurrence)
                .ok_or(CommandError::UnknownEntity(occurrence))?;
            match &mut o.placement {
                Placement::WallMounted { offset, .. } => stated(offset),
                _ => return Err(CommandError::NotADimension(occurrence)),
            }
        }
        DimensionTarget::NodeCoordinate { node, axis } => {
            let n = doc
                .nodes
                .get_mut(&node)
                .ok_or(CommandError::UnknownEntity(node))?;
            let (coordinate, source) = match axis {
                Axis::X => (&mut n.x, &mut n.x_source),
                Axis::Y => (&mut n.y, &mut n.y_source),
            };
            *coordinate = value;
            // A node holds a source only while it is Proposed (DEC-34 (1)).
            if let Some(s) = args.source {
                *source = (s == Source::Proposed).then_some(s);
            }
        }
        DimensionTarget::OccurrenceCoordinate { occurrence, axis } => {
            let o = doc
                .occurrences
                .get_mut(&occurrence)
                .ok_or(CommandError::UnknownEntity(occurrence))?;
            match axis {
                Axis::X => o.center.x = value,
                Axis::Y => o.center.y = value,
            }
            match &mut o.placement {
                Placement::Floor { x, y, .. } | Placement::CeilingMounted { x, y, .. } => {
                    let coordinate = match axis {
                        Axis::X => x,
                        Axis::Y => y,
                    };
                    coordinate.value = value;
                    coordinate.source = args.source.unwrap_or(coordinate.source);
                }
                Placement::WallMounted { .. } => {
                    return Err(CommandError::NotADimension(occurrence));
                }
            }
        }
    }
    Ok(())
}

/// The document after `command`, or why it cannot be applied. Pure: the
/// result depends only on the two arguments.
pub fn apply(document: &Document, command: &Command) -> Result<Document, CommandError> {
    let mut doc = document.clone();
    let new_id =
        |ordinal: u32| Uuid::derive(command.idempotency_key, "command", &ordinal.to_string());
    match &command.action {
        Action::CreateNode(args) => {
            let id = new_id(0);
            if doc.nodes.contains_key(&id) {
                return Err(CommandError::IdCollision(id));
            }
            doc.nodes.insert(
                id,
                Node {
                    x: args.x,
                    y: args.y,
                    join: JoinType::Isolated,
                    x_source: None,
                    y_source: None,
                },
            );
        }
        Action::SetStorey(args) => {
            let id = match args.storey {
                Some(id) if doc.storeys.contains_key(&id) => id,
                Some(id) => return Err(CommandError::UnknownEntity(id)),
                None => {
                    let id = new_id(0);
                    if doc.storeys.contains_key(&id) {
                        return Err(CommandError::IdCollision(id));
                    }
                    id
                }
            };
            doc.storeys.insert(
                id,
                Storey {
                    name: args.name.clone(),
                    elevation: args.elevation.clone(),
                    floor_to_floor: args.floor_to_floor.clone(),
                    default_ceiling_height: args.default_ceiling_height.clone(),
                },
            );
        }
        Action::SetVariantSelection(args) => {
            let ids = variant_slot_targets(&doc, args.slot);
            if ids.is_empty() {
                return Err(CommandError::UnknownEntity(args.slot));
            }
            for id in ids {
                if let Some(slot) = doc.variant_slots.get_mut(&id) {
                    if !slot.options.contains(&args.selected) {
                        return Err(CommandError::InvalidOption {
                            slot: args.slot,
                            option: args.selected,
                        });
                    }
                    slot.selected = args.selected;
                }
            }
        }
        Action::SetProjectUnits(args) => doc.project.default_unit = args.default_unit,
        Action::SetSite(args) => crate::site::set_site(&mut doc, args)?,
        Action::SetConstraintValue(args) => set_dimension(&mut doc, args)?,
        Action::SetWallLayers(args) => {
            // A catalog material with no row is created on first use (Q-140).
            for layer in &args.layers {
                crate::create::insert_catalog_material(&mut doc, layer.material);
            }
            let wall = doc
                .walls
                .get(&args.wall)
                .cloned()
                .ok_or(CommandError::UnknownEntity(args.wall))?;
            let shared = doc
                .walls
                .iter()
                .any(|(id, w)| *id != args.wall && w.layer_set == wall.layer_set);
            let set = if shared {
                // Copy, so the other walls keep their layers (Q-43).
                let id = new_id(0);
                if doc.layer_sets.contains_key(&id) {
                    return Err(CommandError::IdCollision(id));
                }
                doc.layer_sets.insert(
                    id,
                    LayerSet {
                        name: format!("{} layers", wall.label),
                        layers: args.layers.clone(),
                    },
                );
                id
            } else {
                doc.layer_sets
                    .get_mut(&wall.layer_set)
                    .ok_or(CommandError::UnknownEntity(wall.layer_set))?
                    .layers = args.layers.clone();
                wall.layer_set
            };
            if let Some(w) = doc.walls.get_mut(&args.wall) {
                w.layer_set = set;
                w.left_extent = args.left_extent.clone();
            }
        }
        Action::MoveWall(_) | Action::MoveOpening(_) | Action::MoveOccurrence(_) => {
            return Err(CommandError::Unresolved(command.action.kind()));
        }
        Action::CreateOpening(args) => {
            if !doc.walls.contains_key(&args.host) {
                return Err(CommandError::UnknownEntity(args.host));
            }
            let id = new_id(0);
            if doc.openings.contains_key(&id) {
                return Err(CommandError::IdCollision(id));
            }
            let defaults = crate::defaults::opening_size(args.kind);
            let or_default = |given: &Option<Sourced<Length>>, default: Length| {
                given.clone().unwrap_or(Sourced {
                    value: default,
                    source: Source::Proposed,
                })
            };
            let centered = args.centered
                || matches!(args.reference, Reference::WallCenter { wall } if wall == args.host);
            let (reference, anchor, offset) = if centered {
                if args.offset.value.nanometers() != 0 {
                    return Err(CommandError::InvalidArguments(
                        "a centered opening takes no offset: core derives it".into(),
                    ));
                }
                crate::centered::centered_placement(&doc, args.host).ok_or_else(|| {
                    CommandError::InvalidArguments("the host's length cannot be found".into())
                })?
            } else {
                (args.reference, args.anchor, args.offset.clone())
            };
            doc.openings.insert(
                id,
                Opening {
                    kind: args.kind,
                    host: args.host,
                    reference,
                    anchor,
                    offset,
                    width: or_default(&args.width, defaults.width),
                    height: or_default(&args.height, defaults.height),
                    sill: or_default(&args.sill, defaults.sill),
                    start: Length::from_nanometers(0),
                    centered,
                    style: None,
                    material: None,
                },
            );
            // Place it: solve and store the new opening's start (Q-20).
            let solution = LayerA::default().solve(&doc).map_err(CommandError::Solve)?;
            if let (Some(start), Some(o)) = (solution.openings.get(&id), doc.openings.get_mut(&id))
            {
                o.start = *start;
            }
        }
        Action::CreateWall(args) => create::create_wall(&mut doc, args, new_id)?,
        Action::AddConstraint(args) => create::add_constraint(&mut doc, args, new_id(0))?,
        Action::RemoveConstraint(args) => remove_constraint(&mut doc, args.constraint)?,
        Action::PlaceOccurrence(args) => create::place_occurrence(&mut doc, args, new_id(0))?,
        Action::CreateDatum(args) => create::create_datum(&mut doc, args, new_id(0))?,
        Action::CreateMaterial(args) => create::create_material(&mut doc, args, new_id(0))?,
        Action::CreateSpace(args) => create::create_space(&mut doc, args, new_id(0))?,
        Action::CreateSlab(args) => create::create_slab(&mut doc, args, new_id(0))?,
        Action::CreateCeiling(args) => create::create_ceiling(&mut doc, args, new_id(0))?,
        Action::CreateRoof(args) => create::create_roof(&mut doc, args, new_id(0))?,
        Action::CreateElementType(args) => {
            create::create_element_type(&mut doc, args, new_id(0))?;
        }
        Action::CreateUnderlay(args) => {
            underlay::create_underlay(&mut doc, args, new_id(0), new_id(1))?;
        }
        Action::SetUnderlayCalibration(args) => underlay::set_underlay_calibration(&mut doc, args)?,
        Action::DeleteEntity(args) => doc = crate::delete::delete(&doc, args)?.document,
        Action::SplitWall(args) => doc = crate::split::split(&doc, args, new_id)?.document,
        Action::MergeWalls(args) => doc = crate::split::merge(&doc, args)?.document,
        Action::RotateOccurrence(args) => doc = crate::rotate::rotate(&doc, args)?,
        Action::SetWallFunction(args) => {
            doc.walls
                .get_mut(&args.wall)
                .ok_or(CommandError::UnknownEntity(args.wall))?
                .function = args.function;
        }
        Action::AcknowledgeViolations(args) => crate::acknowledge::acknowledge(&mut doc, args)?,
        Action::SetOpeningSize(args) => crate::opening_size::set_opening_size(&mut doc, args)?,
        Action::SetOpeningStyle(args) => crate::opening_style::set_opening_style(&mut doc, args)?,
        Action::SetOpeningSwing(args) => crate::opening_style::set_opening_swing(&mut doc, args)?,
        Action::SetSpace(args) => crate::room_edit::set_space(&mut doc, args)?,
        Action::SetSlab(args) => crate::room_edit::set_slab(&mut doc, args)?,
        Action::SetCeiling(args) => crate::room_edit::set_ceiling(&mut doc, args)?,
        Action::SetSurfaceMaterial(args) => crate::surface::set_surface_material(&mut doc, args)?,
        Action::SetWallTop(args) => crate::wall_top::set_wall_top(&mut doc, args)?,
        Action::SetRoof(args) => crate::roof_edit::set_roof(&mut doc, args)?,
        Action::SetVariantSlot(args) => {
            crate::variant_slot::set_variant_slot(&mut doc, args, new_id(0))?;
        }
        Action::CreateLightingPreset(args) => {
            crate::lighting_preset::create_lighting_preset(&mut doc, args, new_id(0))?;
        }
        Action::ImportMaterial(args) => {
            crate::import_material::import_material(&mut doc, args, new_id(0), new_id(1))?;
        }
        Action::ImportModel(args) => {
            crate::import_model::import_model(&mut doc, args, new_id(0), new_id(1))?;
        }
        Action::ReplaceAsset(args) => crate::replace_asset::replace_asset(&mut doc, args)?,
        Action::ImportLightProfile(args) => {
            crate::import_light_profile::import_light_profile(&mut doc, args, new_id(0))?;
        }
        Action::SetMaterial(args) => crate::set_material::set_material(&mut doc, args)?,
        Action::SetOccurrenceType(args) => {
            crate::set_type::set_occurrence_type(&mut doc, args)?;
        }
        Action::ApplyOperator(args) => crate::operator::apply_operator(&mut doc, args, new_id(0))?,
        Action::RemoveOperator(args) => doc = crate::operator::remove_operator(&doc, args)?.0,
        Action::SetCameraBookmark(args) => {
            crate::viewpoint::set_camera_bookmark(&mut doc, args, new_id(0))?;
        }
        Action::SetWalkStart(args) => crate::viewpoint::set_walk_start(&mut doc, args)?,
        Action::RenameEntity(args) => crate::rename::rename_entity(&mut doc, args)?,
    }
    crate::exportable::check_changed(document, &doc)?;
    Ok(doc)
}
