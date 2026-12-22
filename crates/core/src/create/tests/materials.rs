use super::*;

#[test]
fn resolved_commands_carry_every_default() -> Result<(), String> {
    let p = propose(
        &History::new(genesis()),
        &ProposedAction::Commands {
            commands: room_commands(),
        },
    )
    .map_err(|e| e.to_string())?;
    let ProposedAction::Commands { commands } = &p.resolved else {
        return Err("not commands".into());
    };
    for c in commands {
        let explicit = match &c.action {
            Action::CreateWall(w) => {
                w.layers.is_some()
                    && w.left_extent.is_some()
                    && w.base_offset.is_some()
                    && w.top.is_some()
                    && w.join_priority.is_some()
            }
            Action::AddConstraint(a) => {
                a.status.is_some()
                    && match (&a.kind, a.source) {
                        (ConstraintKind::Distance { tolerance, .. }, Source::Measured) => {
                            *tolerance == Some(MEASURED_TOLERANCE)
                        }
                        _ => true,
                    }
            }
            Action::PlaceOccurrence(o) => o.clearance.is_some(),
            Action::CreateSlab(s) => s.thickness.is_some() && s.elevation.is_some(),
            Action::CreateRoof(r) => {
                r.overhang.is_some() && r.thickness.is_some() && r.fascia_depth.is_some()
            }
            Action::CreateElementType(t) => t.fidelity.is_some(),
            _ => true,
        };
        assert!(explicit, "{c:?}");
    }
    // The resolved commands build the same document as the originals.
    let mut resolved = genesis();
    for c in commands {
        resolved = apply(&resolved, c).map_err(|e| e.to_string())?;
    }
    assert_eq!(resolved, build(room())?);
    Ok(())
}

fn proxy_of(doc: &Document, id: Uuid) -> Result<crate::proxy::ProxyValues, String> {
    doc.materials
        .get(&id)
        .map(|m| m.proxy)
        .ok_or_else(|| format!("no material {id}"))
}

#[test]
fn catalog_walls_create_their_materials_with_the_catalog_proxy_values() -> Result<(), String> {
    let doc = build(room())?;
    let [(gypsum, name_g), (stud, name_s)] = catalog_materials(doc.project.id);
    assert_eq!(proxy_of(&doc, gypsum)?, crate::proxy::GYPSUM_BOARD);
    assert_eq!(proxy_of(&doc, stud)?, crate::proxy::WOOD_STUD);
    assert_eq!(
        doc.materials.get(&gypsum).map(|m| m.name.as_str()),
        Some(name_g)
    );
    assert_eq!(
        doc.materials.get(&stud).map(|m| m.name.as_str()),
        Some(name_s)
    );
    Ok(())
}

#[test]
fn set_wall_layers_creates_a_missing_catalog_material_in_the_same_command() -> Result<(), String> {
    let mut doc = build(vec![
        set_storey(None, "Ground"),
        node(0, 0),
        node(100, 0),
        wall(1, 2, Direction::PosX),
    ])?;
    let [(gypsum, _), (stud, _)] = catalog_materials(doc.project.id);
    doc.materials.clear();
    let wall_id = id(3);
    let (layers, left) = crate::defaults::interior_wall(gypsum, stud);
    let after = apply(
        &doc,
        &command(
            9,
            Action::SetWallLayers(crate::command::SetWallLayers {
                wall: wall_id,
                layers,
                left_extent: left,
            }),
        ),
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(proxy_of(&after, gypsum)?, crate::proxy::GYPSUM_BOARD);
    assert_eq!(proxy_of(&after, stud)?, crate::proxy::WOOD_STUD);
    Ok(())
}

#[test]
fn a_finish_naming_a_catalog_material_with_no_row_creates_it() -> Result<(), String> {
    let mut doc = build(vec![set_storey(None, "Ground")])?;
    let [(gypsum, _), _] = catalog_materials(doc.project.id);
    doc.materials.clear();
    let after = apply(
        &doc,
        &command(
            9,
            Action::CreateSpace(CreateSpace {
                storey: id(0),
                name: "Room".into(),
                seed: Point {
                    x: len(1),
                    y: len(1),
                },
                finishes: Some(Finishes {
                    floor: Some(gypsum),
                    walls: None,
                    ceiling: None,
                }),
            }),
        ),
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(proxy_of(&after, gypsum)?, crate::proxy::GYPSUM_BOARD);
    Ok(())
}

#[test]
fn a_finish_naming_an_unknown_material_is_still_refused() -> Result<(), String> {
    let doc = build(vec![set_storey(None, "Ground")])?;
    let result = apply(
        &doc,
        &command(
            9,
            Action::CreateSpace(CreateSpace {
                storey: id(0),
                name: "Room".into(),
                seed: Point {
                    x: len(1),
                    y: len(1),
                },
                finishes: Some(Finishes {
                    floor: Some(id(7)),
                    walls: None,
                    ceiling: None,
                }),
            }),
        ),
    );
    assert!(matches!(result, Err(CommandError::UnknownEntity(_))));
    Ok(())
}

#[test]
fn create_material_takes_the_given_proxy_values_or_the_default() -> Result<(), String> {
    let given = crate::proxy::ProxyValues::new([10, 20, 30], 250, 1000).ok_or("range")?;
    let doc = build(vec![
        Action::CreateMaterial(CreateMaterial {
            name: "Steel".into(),
            tile_size: None,
            proxy: Some(given),
            properties: Properties::new(),
        }),
        Action::CreateMaterial(CreateMaterial {
            name: "Plain".into(),
            tile_size: None,
            proxy: None,
            properties: Properties::new(),
        }),
    ])?;
    assert_eq!(proxy_of(&doc, id(0))?, given);
    assert_eq!(proxy_of(&doc, id(1))?, crate::proxy::ProxyValues::default());
    Ok(())
}

#[test]
fn create_material_reads_without_a_proxy_argument() -> Result<(), serde_json::Error> {
    let args: CreateMaterial = serde_json::from_str(r#"{"name":"Plain"}"#)?;
    assert_eq!(args.proxy, None);
    Ok(())
}

#[test]
fn a_downgrade_to_proxy_keeps_the_asset_and_takes_the_mean_color() -> Result<(), String> {
    let mut doc = build(vec![Action::CreateMaterial(CreateMaterial {
        name: "Oak".into(),
        tile_size: None,
        proxy: None,
        properties: Properties::new(),
    })])?;
    let m = doc.materials.get_mut(&id(0)).ok_or("no material")?;
    m.asset = Some(id(5));
    m.fidelity = Fidelity::Library;
    m.downgrade_to_proxy([120, 80, 40]);
    assert_eq!(m.fidelity, Fidelity::Proxy);
    assert_eq!(m.asset, Some(id(5)));
    assert_eq!(m.proxy.base_color, [120, 80, 40]);
    assert_eq!(
        m.proxy.roughness,
        crate::proxy::ProxyValues::default().roughness
    );
    Ok(())
}

#[test]
fn catalog_defaults_are_proposed_and_shared() -> Result<(), String> {
    let doc = build(room())?;
    assert_eq!(
        doc.materials.len(),
        2,
        "four catalog walls share two materials"
    );
    let w = doc.walls.get(&id(SOUTH)).ok_or("no wall")?;
    assert_eq!(w.label.to_string(), "W-001");
    assert_eq!(w.left_extent, proposed(Length::from_nanometers(9 * IN / 4)));
    assert_eq!(w.base_offset, proposed(WALL_BASE_OFFSET));
    assert_eq!((w.top.clone(), w.join_priority), (WallTop::Storey, 0));
    let set = doc.layer_sets.get(&w.layer_set).ok_or("no layer set")?;
    assert_eq!(set.layers.len(), 3);
    assert!(
        set.layers
            .iter()
            .all(|l| doc.materials.contains_key(&l.material))
    );
    let o = doc.occurrences.get(&id(ITEM)).ok_or("no item")?;
    assert_eq!(o.label.to_string(), "EQ-001");
    assert_eq!(o.clearance.front, proposed(CLEARANCE));
    let s = doc.slabs.values().next().ok_or("no slab")?;
    assert_eq!(
        (s.thickness.clone(), s.elevation.clone()),
        (proposed(SLAB_THICKNESS), proposed(len(0)))
    );
    let r = doc.roofs.values().next().ok_or("no roof")?;
    assert_eq!(
        (
            r.thickness.clone(),
            r.fascia_depth.clone(),
            r.overhang.pos_x.clone()
        ),
        (
            proposed(ROOF_THICKNESS),
            proposed(FASCIA_DEPTH),
            proposed(EAVE_OVERHANG)
        )
    );
    let t = doc.element_types.get(&id(TYPE)).ok_or("no type")?;
    assert_eq!((t.fidelity, t.model), (Fidelity::Proxy, None));
    let m = doc.constraints.get(&id(MEASURED)).ok_or("no constraint")?;
    assert!(matches!(
        m.kind,
        ConstraintKind::Distance {
            tolerance: Some(MEASURED_TOLERANCE),
            ..
        }
    ));
    assert_eq!(MEASURED_TOLERANCE, Length::from_nanometers(IN / 4));
    Ok(())
}

#[test]
fn ceiling_elevation_defaults_to_the_storey_ceiling() -> Result<(), String> {
    let doc = build(vec![set_storey(None, "Ground")])?;
    let storey_height = doc
        .storeys
        .get(&id(STOREY))
        .map(|s| s.default_ceiling_height.value);
    let c = command(
        1,
        Action::CreateCeiling(CreateCeiling {
            storey: id(STOREY),
            boundary: Boundary::Explicit { points: vec![] },
            thickness: None,
            elevation: None,
        }),
    );
    let after = apply(&doc, &c).map_err(|e| e.to_string())?;
    let ceiling = after.ceilings.get(&id(1)).ok_or("no ceiling")?;
    assert_eq!(ceiling.elevation, None);
    let resolved = after.ceiling_elevation(ceiling).ok_or("no storey")?;
    assert_eq!(Some(resolved.value), storey_height);
    assert_eq!(resolved.source, Source::Proposed);
    assert_eq!(ceiling.thickness, proposed(CEILING_THICKNESS));
    let ghost = Uuid::from_bytes([0xEE; 16]);
    let unknown = command(
        2,
        Action::CreateCeiling(CreateCeiling {
            storey: ghost,
            boundary: Boundary::Explicit { points: vec![] },
            thickness: None,
            elevation: None,
        }),
    );
    assert_eq!(
        apply(&doc, &unknown),
        Err(CommandError::UnknownEntity(ghost))
    );
    Ok(())
}

/// T-572: the catalog's rows are what a command that names one inserts.
#[test]
fn the_catalog_rows_are_the_rows_a_command_would_insert() {
    let project = genesis().project.id;
    let rows = catalog_material_rows(project);
    assert_eq!(rows.clone().map(|(id, m)| (id, m.name)), {
        let named = catalog_materials(project);
        named.map(|(id, name)| (id, name.to_string()))
    });
    for (id, row) in rows {
        let mut doc = genesis();
        assert!(ensure_material(&mut doc, id).is_ok());
        assert_eq!(doc.materials.get(&id), Some(&row));
    }
}
