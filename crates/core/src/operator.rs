//! Feature operators (spec 8.5; Q-85 (7); Q-137).
//!
//! `ApplyOperator {operator, version, parameters, targets}` creates a
//! Feature; `RemoveOperator {feature}` removes it. A Feature stores the
//! operator id, its version, the parameters as resolved (defaults filled in,
//! the ones that took a default listed in `proposed`) and its targets, and
//! owns derived children: [`Covering`]s for baseboard, wall_finish and
//! floor_finish, and ceiling-mounted light [`Occurrence`]s for
//! ceiling_light_grid.
//!
//! An operator is a pure function of the document (8.5). [`regenerate`] runs
//! at the end of every derivation (module `proposal`), so when a target
//! changes, each child is recomputed in place: a child keeps its id (the
//! UUIDv5 of its target, the operator and a slot such as `left:0`, Q-137 3
//! (a)) and, for a light, its label; a child that is no longer wanted is
//! removed with the constraints that name it; a new one is added. Regenerating
//! a document that is already regenerated changes nothing.
//!
//! Slots: a baseboard has one run per wall face and per stretch between the
//! openings whose sill is below the baseboard's top (`left:0`, `left:1`,
//! `right:0`, ...); wall_finish one covering per face (`left:0`); floor_finish
//! one per slab (`floor:0`); a light grid one light per grid point (`row:col`).

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::command::CommandError;
use crate::delete::named;
use crate::document::{
    Clearance, Covering, CoveringHost, CoveringKind, Direction, Document, Feature, Light,
    LightKind, Occurrence, Placement, Point, Properties, PropertyValue, Source, Sourced, WallSide,
};
use crate::fixture_model::Fixture;
use crate::geometry::{WallGeometry, WallProfile, wall_geometry, wall_profiles};
use crate::identity::Uuid;
use crate::length::Length;
use crate::units::{GRID_NM, format_length};

mod check;
mod layout;
mod limit;
mod plan;
mod regen;

use check::{exists, is_target, resolve};
use layout::GRID_VERSION;
pub use limit::{GridTooLarge, MAX_GRID_LIGHTS, light_grid_warning};
pub(crate) use limit::{check_grown, check_new_grid};
pub(crate) use regen::regenerate;
use regen::{Geometry, regenerate_one};

/// The version every operator but the light grid is at (module `layout`).
pub const VERSION: u32 = 1;

const IN: i64 = 25_400_000;

/// Creates a Feature: one operator on one or more targets (8.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplyOperator {
    /// baseboard, ceiling_light_grid, floor_finish or wall_finish.
    pub operator: String,
    /// The operator's version; only the current one is accepted.
    pub version: u32,
    /// Only the parameters the user states; the operator fills in the rest
    /// as Proposed defaults.
    #[serde(default)]
    pub parameters: Properties,
    /// Walls, slabs or spaces, as the operator declares.
    pub targets: Vec<Uuid>,
}

/// Removes a Feature, its children and the constraints that name them (8.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveOperator {
    pub feature: Uuid,
}

/// One declared parameter of an operator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ParameterSchema {
    pub name: String,
    /// `length`, `integer`, `choice` or `entity`.
    pub unit: String,
    pub required: bool,
    /// The Proposed value used when the command gives none.
    pub default: Option<PropertyValue>,
    /// For a `choice`, the allowed values.
    pub choices: Vec<String>,
    /// For an `entity`, what its id must name: `material` or `element type`.
    pub refers_to: Option<String>,
    /// For an `integer`, the inclusive range.
    pub minimum: Option<i64>,
    pub maximum: Option<i64>,
    pub description: String,
}

/// An operator's declaration: parameters with units and defaults, what it
/// targets, and what makes it regenerate (8.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct OperatorSchema {
    pub operator: String,
    pub version: u32,
    /// `walls`, `slabs` or `spaces`.
    pub targets: String,
    pub parameters: Vec<ParameterSchema>,
    pub triggers: Vec<String>,
}

fn param(name: &str, unit: &str, description: &str) -> ParameterSchema {
    ParameterSchema {
        name: name.into(),
        unit: unit.into(),
        required: false,
        default: None,
        choices: Vec::new(),
        refers_to: None,
        minimum: None,
        maximum: None,
        description: description.into(),
    }
}

fn length_param(name: &str, default: Option<i64>, description: &str) -> ParameterSchema {
    ParameterSchema {
        default: default.map(|nm| PropertyValue::Length(Length::from_nanometers(nm))),
        ..param(name, "length", description)
    }
}

fn side_param() -> ParameterSchema {
    ParameterSchema {
        default: Some(PropertyValue::String("both".into())),
        choices: ["both", "left", "right"].map(String::from).to_vec(),
        ..param("side", "choice", "Which faces of the wall.")
    }
}

fn material_param() -> ParameterSchema {
    ParameterSchema {
        refers_to: Some("material".into()),
        ..param("material", "entity", "The covering's material.")
    }
}

fn integer_param(
    name: &str,
    default: i64,
    range: (i64, i64),
    description: &str,
) -> ParameterSchema {
    ParameterSchema {
        default: Some(PropertyValue::Integer(default)),
        minimum: Some(range.0),
        maximum: Some(range.1),
        ..param(name, "integer", description)
    }
}

fn triggers(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

/// Every v1 operator's declaration, in operator order (8.5). clearance_resolve
/// is not here: it produces MoveOccurrence commands and stores no Feature.
pub fn operator_schemas() -> Vec<OperatorSchema> {
    vec![
        OperatorSchema {
            operator: "baseboard".into(),
            version: VERSION,
            targets: "walls".into(),
            parameters: vec![
                length_param("height", Some(4 * IN), "Height of the strip."),
                material_param(),
                side_param(),
                length_param("thickness", Some(3 * IN / 4), "How far it stands out."),
            ],
            triggers: triggers(&[
                "a target wall moves, changes length or changes layers",
                "an opening in a target wall changes",
                "the storey's elevation changes",
            ]),
        },
        OperatorSchema {
            operator: "ceiling_light_grid".into(),
            version: GRID_VERSION,
            targets: "spaces".into(),
            parameters: vec![
                ParameterSchema {
                    required: true,
                    refers_to: Some("element type".into()),
                    ..param("fixture", "entity", "The element type of each light.")
                },
                integer_param(
                    "kelvin",
                    3500,
                    (1000, 12000),
                    "Color temperature of each light.",
                ),
                integer_param("lumens", 3000, (1, 1_000_000), "Output of each light."),
                length_param("spacing_x", Some(48 * IN), "Center to center along X."),
                length_param("spacing_y", Some(48 * IN), "Center to center along Y."),
            ],
            triggers: triggers(&[
                "a target space's boundary changes",
                "the fixture's size changes",
            ]),
        },
        OperatorSchema {
            operator: "floor_finish".into(),
            version: VERSION,
            targets: "slabs".into(),
            parameters: vec![
                material_param(),
                length_param("thickness", Some(IN / 2), "Thickness of the layer."),
            ],
            triggers: triggers(&[
                "a target slab's boundary, elevation or thickness changes",
                "the storey's elevation changes",
            ]),
        },
        OperatorSchema {
            operator: "wall_finish".into(),
            version: VERSION,
            targets: "walls".into(),
            parameters: vec![
                length_param(
                    "height",
                    None,
                    "Height of the layer; absent means up to the wall's lowest top.",
                ),
                material_param(),
                side_param(),
                length_param("thickness", Some(IN / 2), "Thickness of the layer."),
            ],
            triggers: triggers(&[
                "a target wall moves, changes length, changes layers or changes top",
                "the storey's elevation changes",
            ]),
        },
    ]
}

/// The light of element type `id` when it is a catalog fixture (T-560).
fn catalog_light(doc: &Document, id: Uuid) -> Option<Light> {
    let t = doc.element_types.get(&id)?;
    Some(Fixture::from_element_type(t)?.default_light())
}

/// A light grid of a catalog fixture takes that fixture's lumens and Kelvin,
/// by size, where the command states none.
fn catalog_values(doc: &Document, parameters: &mut Properties, proposed: &[String]) {
    let fixture = match parameters.get("fixture") {
        Some(PropertyValue::String(s)) => uuid_of(s),
        _ => None,
    };
    let Some(light) = fixture.and_then(|id| catalog_light(doc, id)) else {
        return;
    };
    for (name, value) in [
        ("lumens", light.lumens.value),
        ("kelvin", light.kelvin.value),
    ] {
        if proposed.iter().any(|p| p == name) {
            parameters.insert(name.into(), PropertyValue::Integer(value.into()));
        }
    }
}

fn schema_of(operator: &str) -> Option<OperatorSchema> {
    operator_schemas()
        .into_iter()
        .find(|s| s.operator == operator)
}

fn invalid(text: String) -> CommandError {
    CommandError::InvalidArguments(text)
}

fn nm(l: Length) -> i128 {
    i128::from(l.nanometers())
}

fn to_len(v: i128) -> Option<Length> {
    i64::try_from(v).ok().map(Length::from_nanometers)
}

fn uuid_of(text: &str) -> Option<Uuid> {
    serde_json::from_value(Value::String(text.into())).ok()
}

fn length_of(p: &Properties, name: &str) -> Option<Length> {
    match p.get(name) {
        Some(PropertyValue::Length(l)) => Some(*l),
        _ => None,
    }
}

fn integer_of(p: &Properties, name: &str) -> Option<i64> {
    match p.get(name) {
        Some(PropertyValue::Integer(i)) => Some(*i),
        _ => None,
    }
}

fn text_of<'a>(p: &'a Properties, name: &str) -> Option<&'a str> {
    match p.get(name) {
        Some(PropertyValue::String(s)) => Some(s),
        _ => None,
    }
}

/// ApplyOperator: checks the command, adds the Feature with the id `id`, and
/// derives its children.
pub(crate) fn apply_operator(
    doc: &mut Document,
    args: &ApplyOperator,
    id: Uuid,
) -> Result<(), CommandError> {
    let schema = schema_of(&args.operator)
        .ok_or_else(|| invalid(format!("unknown operator {:?}", args.operator)))?;
    // A light grid made at version 1 replays as it was made; `propose`
    // refuses a new one (module `limit`).
    let old_grid = schema.operator == "ceiling_light_grid" && args.version == 1;
    if args.version != schema.version && !old_grid {
        return Err(invalid(format!(
            "{} is at version {}; version {} was requested",
            schema.operator, schema.version, args.version
        )));
    }
    let (mut parameters, proposed) = resolve(doc, &schema, &args.parameters)?;
    if schema.operator == "ceiling_light_grid" {
        catalog_values(doc, &mut parameters, &proposed);
    }
    let targets: Vec<Uuid> = args
        .targets
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if targets.is_empty() {
        return Err(invalid("ApplyOperator needs at least one target".into()));
    }
    for t in &targets {
        if !is_target(doc, &schema.targets, *t) {
            return if exists(doc, *t) {
                Err(invalid(format!(
                    "{} targets {}, and {t} is not one",
                    schema.operator, schema.targets
                )))
            } else {
                Err(CommandError::UnknownEntity(*t))
            };
        }
        let taken = doc
            .features
            .values()
            .any(|f| f.operator == schema.operator && f.targets.contains(t));
        if taken {
            return Err(invalid(format!(
                "{t} already has a {} feature; remove it or edit its parameters first",
                schema.operator
            )));
        }
    }
    if doc.features.contains_key(&id) {
        return Err(CommandError::IdCollision(id));
    }
    doc.features.insert(
        id,
        Feature {
            operator: schema.operator.clone(),
            version: args.version,
            parameters,
            targets,
            children: Vec::new(),
            proposed,
        },
    );
    let geometry = Geometry::of(doc);
    regenerate_one(doc, id, &geometry);
    Ok(())
}

/// RemoveOperator: the document without the Feature, its children and the
/// constraints that name them, and the ids of everything removed beyond the
/// feature itself (a proposal's consequences).
pub(crate) fn remove_operator(
    doc: &Document,
    args: &RemoveOperator,
) -> Result<(Document, BTreeSet<Uuid>), CommandError> {
    let mut after = doc.clone();
    let feature = after
        .features
        .remove(&args.feature)
        .ok_or(CommandError::UnknownEntity(args.feature))?;
    let children: BTreeSet<Uuid> = feature.children.iter().copied().collect();
    let mut consequences = children.clone();
    consequences.extend(drop_children(&mut after, &children));
    Ok((after, consequences))
}

/// Removes derived children, and with them the constraints that name them
/// (and Equals that name those) and the variant slots they own. Returns the
/// ids of the constraints and slots removed.
fn drop_children(doc: &mut Document, ids: &BTreeSet<Uuid>) -> BTreeSet<Uuid> {
    doc.coverings.retain(|id, _| !ids.contains(id));
    doc.occurrences.retain(|id, _| !ids.contains(id));
    let mut all = ids.clone();
    let mut gone = BTreeSet::new();
    loop {
        let hit: Vec<Uuid> = doc
            .constraints
            .iter()
            .filter(|(_, c)| named(&c.kind).iter().any(|n| all.contains(n)))
            .map(|(id, _)| *id)
            .collect();
        if hit.is_empty() {
            break;
        }
        for id in hit {
            doc.constraints.remove(&id);
            all.insert(id);
            gone.insert(id);
        }
    }
    let slots: Vec<Uuid> = doc
        .variant_slots
        .iter()
        .filter(|(_, s)| ids.contains(&s.owner))
        .map(|(id, _)| *id)
        .collect();
    for id in slots {
        doc.variant_slots.remove(&id);
        gone.insert(id);
    }
    gone
}
