use super::*;

/// The middle rows of the table.
pub(super) fn table_b(walls: [Uuid; 3], constraints: [Uuid; 3]) -> Vec<(Action, &'static str)> {
    let [a, b, c] = walls;
    let [_, c2, _] = constraints;
    vec![
        (
            Action::SetConstraintValue(SetConstraintValue {
                target: DimensionTarget::Constraint { constraint: c2 },
                value: l(108 * IN),
                status: None,
                source: None,
            }),
            r#"Set the distance from W-001 center to W-002 center along X from 8'-0" to 9'-0""#,
        ),
        (
            Action::SetConstraintValue(SetConstraintValue {
                target: DimensionTarget::Constraint { constraint: c2 },
                value: l(96 * IN),
                status: Some(ConstraintStatus::Reference),
                source: None,
            }),
            r#"Set the distance from W-001 center to W-002 center along X from 8'-0" to 8'-0", as reference"#,
        ),
        (
            Action::SetStorey(SetStorey {
                storey: Some(STOREY),
                name: "Level 1".into(),
                elevation: user(0),
                floor_to_floor: user(120 * IN),
                default_ceiling_height: user(108 * IN),
            }),
            r#"Set storey "Ground": name "Level 1", elevation 0'-0", floor to floor 10'-0", ceiling height 9'-0""#,
        ),
        (
            Action::ApplyOperator(ApplyOperator {
                operator: "baseboard".into(),
                version: 1,
                parameters: BTreeMap::from([(
                    "height".to_string(),
                    PropertyValue::Length(l(6 * IN)),
                )]),
                targets: vec![b, a],
            }),
            r#"Apply baseboard to W-001, W-002: height 0'-6", side both (Proposed), thickness 0'-0 3/4" (Proposed)"#,
        ),
        (
            Action::ApplyOperator(ApplyOperator {
                operator: "wall_finish".into(),
                version: 1,
                parameters: BTreeMap::from([
                    (
                        "material".to_string(),
                        PropertyValue::String(OAK.to_string()),
                    ),
                    ("side".to_string(), PropertyValue::String("left".into())),
                ]),
                targets: vec![c],
            }),
            r#"Apply wall finish to W-003: material "Oak", side left, thickness 0'-0 1/2" (Proposed)"#,
        ),
        (
            Action::ApplyOperator(ApplyOperator {
                operator: "floor_finish".into(),
                version: 1,
                parameters: BTreeMap::new(),
                targets: vec![FLOOR],
            }),
            r#"Apply floor finish to the slab on storey "Ground": thickness 0'-0 1/2" (Proposed)"#,
        ),
        (
            Action::ApplyOperator(ApplyOperator {
                operator: "ceiling_light_grid".into(),
                version: 1,
                parameters: BTreeMap::from([
                    (
                        "fixture".to_string(),
                        PropertyValue::String(SAW_TYPE.to_string()),
                    ),
                    ("spacing_x".to_string(), PropertyValue::Length(l(60 * IN))),
                ]),
                targets: vec![SHOP],
            }),
            r#"Apply ceiling light grid to space "Shop": fixture "Band saw", kelvin 3500 (Proposed), lumens 3000 (Proposed), spacing x 5'-0", spacing y 4'-0" (Proposed)"#,
        ),
        // Nothing to remove yet, so only the request is named; the
        // removal itself is in `removing_an_operator_is_echoed`.
        (
            Action::RemoveOperator(RemoveOperator { feature: SLOT }),
            "Remove an operator",
        ),
        (
            Action::SetVariantSelection(SetVariantSelection {
                slot: SLOT,
                selected: OAK,
            }),
            r#"Select material "Oak" for the material slot of EQ-001"#,
        ),
        (
            Action::SetProjectUnits(SetProjectUnits {
                default_unit: ProjectUnit::Feet,
            }),
            "Set the unit of bare numbers to feet",
        ),
        (
            Action::CreateDatum(CreateDatum {
                name: "North".into(),
                geometry: DatumGeometry::YLine { y: l(360 * IN) },
            }),
            r#"Create datum "North" on the line Y = 30'-0""#,
        ),
        (
            Action::CreateMaterial(CreateMaterial {
                name: "Tile".into(),
                tile_size: Some(TileSize::square(l(12 * IN), Authority::UserStatedExact)),
                proxy: None,
                properties: Properties::new(),
            }),
            r#"Create material "Tile", tile size 1'-0""#,
        ),
        (
            Action::CreateMaterial(CreateMaterial {
                name: "Plank".into(),
                tile_size: Some(TileSize {
                    width: l(48 * IN),
                    height: l(8 * IN),
                    authority: Authority::ManufacturerSpec,
                }),
                proxy: None,
                properties: Properties::new(),
            }),
            r#"Create material "Plank", tile size 4'-0" by 0'-8""#,
        ),
        (
            Action::CreateMaterial(CreateMaterial {
                name: "Slate".into(),
                tile_size: Some(TileSize::square(l(24 * IN), Authority::ProposedDefault)),
                proxy: None,
                properties: Properties::new(),
            }),
            r#"Create material "Slate", tile size 2'-0" (Proposed)"#,
        ),
        (
            Action::CreateSpace(CreateSpace {
                storey: STOREY,
                name: "Office".into(),
                seed: Point {
                    x: l(168 * IN),
                    y: l(48 * IN),
                },
                finishes: None,
            }),
            r#"Create space "Office" on storey "Ground" around (14'-0", 4'-0")"#,
        ),
        (
            Action::CreateSlab(CreateSlab {
                storey: STOREY,
                boundary: Boundary::FromSpace { space: SHOP },
                thickness: Some(prop(4 * IN)),
                elevation: None,
            }),
            r#"Create a slab on storey "Ground" over space "Shop", thickness 0'-4" (Proposed)"#,
        ),
        (
            Action::CreateCeiling(CreateCeiling {
                storey: STOREY,
                boundary: ceiling_outline(),
                thickness: None,
                elevation: Some(user(108 * IN)),
            }),
            r#"Create a ceiling on storey "Ground" over the outline (0'-0", 0'-0"), (10'-0", 0'-0"), (10'-0", 8'-0"), (0'-0", 8'-0"), elevation 9'-0""#,
        ),
        (
            Action::CreateRoof(CreateRoof {
                storey: STOREY,
                footprint: Boundary::FromSpace { space: SHOP },
                slope_direction: None,
                high_edge_height: Some(user(108 * IN)),
                low_edge_height: None,
                pitch: Some(Sourced {
                    value: Pitch { rise: 3, run: 12 },
                    source: Source::UserStated,
                }),
                ledger: Some(Reference::WallFace {
                    wall: a,
                    side: WallSide::Right,
                    boundary: 0,
                }),
                overhang: None,
                thickness: None,
                fascia_depth: None,
                material_slots: BTreeMap::new(),
            }),
            r#"Create a shed roof on storey "Ground" over space "Shop", high edge 9'-0", pitch 3:12, ledger W-001 right face"#,
        ),
    ]
}

/// The last rows of the table.
pub(super) fn table_c(walls: [Uuid; 3], window: Uuid) -> Vec<(Action, &'static str)> {
    vec![
        (
            Action::SetOpeningStyle(crate::opening_style::SetOpeningStyle {
                opening: window,
                style: Some(crate::opening_style::StyleRequest::Slider2),
            }),
            r#"Set the style of the window in W-003 at 2'-0" from node at (24'-0", 0'-0") to a two-pane slider with one pane fixed (was plain)"#,
        ),
        (
            Action::SetOpeningSwing(crate::opening_style::SetOpeningSwing {
                opening: DOOR,
                hinge: Some(HostEnd::NodeB),
                swing_to: None,
                swing_angle: Some(120),
            }),
            r#"Set the swing of the door in W-001 at 2'-0" from node at (24'-0", 0'-0"): hinge on the left as seen from the swing side, swings to the left face (Proposed), 120 degrees (was hinge on the right as seen from the swing side (Proposed), swings to the left face (Proposed), 90 degrees (Proposed))"#,
        ),
        (
            Action::CreateElementType(CreateElementType {
                name: "Drill press".into(),
                declared_dimensions: DeclaredDimensions {
                    width: l(24 * IN),
                    depth: l(16 * IN),
                    height: l(66 * IN),
                    authority: Authority::ProposedDefault,
                },
                fidelity: None,
                properties: Properties::new(),
                source: String::new(),
                license: String::new(),
            }),
            r#"Create type "Drill press", 2'-0" wide, 1'-4" deep, 5'-6" high"#,
        ),
        (
            Action::CreateUnderlay(CreateUnderlay {
                name: "Scan 2".into(),
                storey: STOREY,
                image: scan_hash(),
                calibration: pixels((120, 88), (2520, 88), 240 * IN),
                origin: Point {
                    x: l(-24 * IN),
                    y: l(0),
                },
                heading: Direction::PosX,
                check: Some(pixels((120, 88), (120, 1528), 144 * IN + IN / 4)),
            }),
            r#"Create underlay "Scan 2" on storey "Ground": 20'-0" between pixels (120, 88) and (2520, 88), toward +X from (-2'-0", 0'-0"); check 12'-0 1/4" between pixels (120, 88) and (120, 1528), residual 0'-0 1/4""#,
        ),
        (
            Action::SetUnderlayCalibration(SetUnderlayCalibration {
                underlay: SCAN,
                calibration: pixels((0, 0), (0, 300), 120 * IN),
                origin: Point { x: l(0), y: l(0) },
                heading: Direction::NegY,
                check: Some(pixels((0, 0), (7, 0), 3 * IN)),
            }),
            r#"Calibrate underlay "Paper plan": 10'-0" between pixels (0, 0) and (0, 300), toward -Y from (0'-0", 0'-0"); check 0'-3" between pixels (0, 0) and (7, 0), residual ~0'-0 3/16""#,
        ),
        (
            Action::SetWallFunction(SetWallFunction {
                wall: walls[2],
                function: Function::Demolished,
            }),
            "Mark W-003 demolished (was new)",
        ),
        (
            Action::AcknowledgeViolations(AcknowledgeViolations {
                keys: vec![
                    ViolationKey {
                        kind: ViolationKind::WallOverlap,
                        entities: vec![walls[1], walls[0]],
                    },
                    ViolationKey {
                        kind: ViolationKind::WallTop,
                        entities: vec![walls[2]],
                    },
                ],
                acknowledged: true,
            }),
            "Accept overlap of W-001 and W-002; the top of W-003",
        ),
        (
            Action::AcknowledgeViolations(AcknowledgeViolations {
                keys: vec![ViolationKey {
                    kind: ViolationKind::WallLength,
                    entities: vec![walls[0]],
                }],
                acknowledged: false,
            }),
            "Withdraw acceptance of the non-positive length of W-001",
        ),
        (
            Action::SetOpeningSize(SetOpeningSize {
                opening: window,
                width: Some(Length::from_nanometers(40 * IN)),
                height: None,
                sill: Some(Length::from_nanometers(30 * IN)),
            }),
            r#"Resize the window in W-003 at 2'-0" from node at (24'-0", 0'-0"): width 3'-4" (was 3'-0"), sill 2'-6" (was 3'-0")"#,
        ),
        (
            Action::SetSpace(SetSpace {
                space: SHOP,
                name: Some(" Office ".into()),
                seed: Some(Point {
                    x: l(72 * IN),
                    y: l(36 * IN),
                }),
                finishes: None,
            }),
            r#"Edit space "Shop": name "Office" (was "Shop"), seed (6'-0", 3'-0") (was (5'-0", 3'-0"))"#,
        ),
        (
            Action::SetSlab(SetSlab {
                spaces: None,
                slab: FLOOR,
                thickness: Some(l(6 * IN)),
                elevation: None,
            }),
            r#"Edit the slab on storey "Ground": thickness 0'-6" (was 0'-4" (Proposed))"#,
        ),
        (
            Action::SetSlab(SetSlab {
                spaces: Some(vec![SHOP]),
                slab: FLOOR,
                thickness: None,
                elevation: None,
            }),
            r#"Edit the slab on storey "Ground": covers space "Shop""#,
        ),
        (
            Action::SetCeiling(SetCeiling {
                ceiling: LID,
                thickness: None,
                elevation: Some(l(100 * IN)),
            }),
            r#"Edit the ceiling on storey "Ground": elevation 8'-4" (was 8'-0" (Proposed))"#,
        ),
        (
            Action::SetRoof(SetRoof {
                roof: ROOF,
                high_edge_height: None,
                low_edge_height: None,
                pitch: Some(Pitch { rise: 4, run: 12 }),
                overhang: Some(l(IN)),
                thickness: Some(l(8 * IN)),
                fascia_depth: None,
                material_slots: None,
            }),
            r#"Edit the roof on storey "Ground": pitch 4:12 (was 3:12 (Proposed)), overhang 0'-1" (was 1'-0" (Proposed)), thickness 0'-8" (was 0'-6" (Proposed))"#,
        ),
        (
            Action::SetWallTop(crate::wall_top::SetWallTop {
                wall: walls[0],
                top: WallTop::Height {
                    height: Sourced {
                        value: l(96 * IN),
                        source: Source::UserStated,
                    },
                },
            }),
            r#"Set the top of W-001 to a height of 8'-0" (was the storey height)"#,
        ),
        (
            Action::SetVariantSlot(SetVariantSlot {
                slot: None,
                kind: VariantKind::Material,
                owner: walls[0],
                face: None,
                options: vec![OAK, STUD],
                selected: Some(OAK),
            }),
            r#"Offer material "Oak" or material "Stud" on both faces of W-001, showing material "Oak""#,
        ),
        (
            Action::SetVariantSlot(SetVariantSlot {
                slot: Some(SLOT),
                kind: VariantKind::Material,
                owner: walls[0],
                face: None,
                options: Vec::new(),
                selected: None,
            }),
            "Remove the material options of W-001",
        ),
        (
            Action::SetVariantSlot(SetVariantSlot {
                slot: None,
                kind: VariantKind::Material,
                owner: walls[0],
                face: Some(WallSide::Right),
                options: vec![OAK, STUD],
                selected: Some(STUD),
            }),
            r#"Offer material "Oak" or material "Stud" on the right face of W-001, showing material "Stud""#,
        ),
        (
            Action::SetVariantSlot(SetVariantSlot {
                slot: None,
                kind: VariantKind::Lighting,
                face: None,
                owner: SHOP,
                options: vec![EVENING, DAY],
                selected: Some(EVENING),
            }),
            r#"Offer lighting preset "Evening" or lighting preset "Day" on space "Shop", showing lighting preset "Evening""#,
        ),
        (
            Action::SetVariantSlot(SetVariantSlot {
                slot: Some(SLOT),
                kind: VariantKind::Lighting,
                face: None,
                owner: SHOP,
                options: Vec::new(),
                selected: None,
            }),
            r#"Remove the lighting options of space "Shop""#,
        ),
        (
            Action::SetVariantSlot(SetVariantSlot {
                slot: None,
                kind: VariantKind::ColorTemperature,
                face: None,
                owner: SAW,
                options: vec![
                    crate::color_temperature_id(2700),
                    crate::color_temperature_id(3000),
                ],
                selected: Some(crate::color_temperature_id(3000)),
            }),
            "Offer color temperatures 2700 K, 3000 K on EQ-001, showing 3000 K",
        ),
        (
            Action::SetVariantSlot(SetVariantSlot {
                slot: Some(SLOT),
                kind: VariantKind::ColorTemperature,
                face: None,
                owner: SAW,
                options: Vec::new(),
                selected: None,
            }),
            "Remove the color temperature options of EQ-001",
        ),
        (
            Action::SetVariantSelection(SetVariantSelection {
                slot: SLOT,
                selected: crate::color_temperature_id(4000),
            }),
            "Select 4000 K for the material slot of EQ-001",
        ),
        (
            Action::CreateLightingPreset(crate::lighting_preset::CreateLightingPreset {
                name: "Dim".into(),
                entries: vec![
                    LightingEntry {
                        fixture: SAW,
                        lumens: Sourced {
                            value: 400,
                            source: Source::UserStated,
                        },
                        kelvin: Sourced {
                            value: 2700,
                            source: Source::Proposed,
                        },
                        on: true,
                    },
                    LightingEntry {
                        fixture: SAW,
                        lumens: Sourced {
                            value: 0,
                            source: Source::UserStated,
                        },
                        kelvin: Sourced {
                            value: 2700,
                            source: Source::UserStated,
                        },
                        on: false,
                    },
                ],
            }),
            r#"Create lighting preset "Dim": EQ-001 400 lm at 2700 K (Proposed), EQ-001 off"#,
        ),
        (
            Action::SetSpace(SetSpace {
                space: SHOP,
                name: None,
                seed: None,
                finishes: Some(Finishes {
                    floor: Some(OAK),
                    walls: None,
                    ceiling: None,
                }),
            }),
            r#"Edit space "Shop": floor finish material "Oak" (was none)"#,
        ),
        (
            Action::SetRoof(SetRoof {
                roof: ROOF,
                high_edge_height: None,
                low_edge_height: None,
                pitch: None,
                overhang: None,
                thickness: None,
                fascia_depth: None,
                material_slots: Some(BTreeMap::from([("roof".to_string(), OAK)])),
            }),
            r#"Edit the roof on storey "Ground": roof material "Oak" (was none)"#,
        ),
        (
            Action::ImportMaterial(Box::new(ImportMaterial {
                name: "Ash".into(),
                tile_size: TileSize::square(l(24 * IN), Authority::ManufacturerSpec),
                asset: texture_set(),
                base_color: [200, 180, 150],
                category: Some("wood".into()),
            })),
            r#"Import material "Ash" with its textures, fidelity Library, tile size 2'-0", license "CC0 1.0" (public domain or CC0), category "wood"; its texture files go into exports"#,
        ),
        (
            Action::SetMaterial(SetMaterial {
                material: OAK,
                tile_size: None,
                category: Some("wood".into()),
            }),
            r#"Set material "Oak": category "wood" (was Uncategorized)"#,
        ),
        (
            Action::ImportModel(Box::new(ImportModel {
                name: "Bench".into(),
                declared_dimensions: DeclaredDimensions {
                    width: l(48 * IN),
                    depth: l(24 * IN),
                    height: l(36 * IN),
                    authority: Authority::ManufacturerSpec,
                },
                source: "maker".into(),
                asset: model_asset(),
            })),
            r#"Import model "Bench", 4'-0" wide, 2'-0" deep, 3'-0" high, fidelity Library, license "CC0 1.0" (public domain or CC0); its file goes into exports"#,
        ),
    ]
}
