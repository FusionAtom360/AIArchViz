use super::*;
use crate::document::{DaylightSaving, Microdegrees, UtcOffset};
use crate::site::SetSite;

fn stated_site<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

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
            Action::SetSite(SetSite {
                latitude: stated_site(Microdegrees(-33_870_000)),
                longitude: stated_site(Microdegrees(151_210_000)),
                utc_offset: stated_site(UtcOffset(600)),
                daylight_saving: stated_site(DaylightSaving::None),
                north_bearing: stated_site(Microdegrees(0)),
                default_date: None,
            }),
            "Add site: latitude -33.87, longitude 151.21, UTC +10:00, no daylight saving, \
             north 0\u{b0}, June 21 (Proposed)",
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
