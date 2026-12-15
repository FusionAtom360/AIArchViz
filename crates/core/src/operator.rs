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
use crate::geometry::{WallGeometry, WallProfile, wall_geometry, wall_profiles};
use crate::identity::Uuid;
use crate::length::Length;
use crate::units::GRID_NM;

/// The version every operator is at.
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
            version: VERSION,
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
            triggers: triggers(&["a target space's boundary changes"]),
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

/// Checks one stated value against its declaration.
fn check_value(
    doc: &Document,
    schema: &ParameterSchema,
    value: &PropertyValue,
) -> Result<(), CommandError> {
    let name = &schema.name;
    match (schema.unit.as_str(), value) {
        ("length", PropertyValue::Length(l)) => {
            if l.nanometers() <= 0 {
                return Err(invalid(format!("{name} must be more than zero")));
            }
            Ok(())
        }
        ("length", _) => Err(invalid(format!("{name} must be a length"))),
        ("integer", PropertyValue::Integer(i)) => {
            let (lo, hi) = (
                schema.minimum.unwrap_or(i64::MIN),
                schema.maximum.unwrap_or(i64::MAX),
            );
            if *i < lo || *i > hi {
                return Err(invalid(format!(
                    "{name} must be a whole number from {lo} to {hi}"
                )));
            }
            Ok(())
        }
        ("integer", _) => Err(invalid(format!("{name} must be a whole number"))),
        ("choice", PropertyValue::String(s)) => {
            if schema.choices.contains(s) {
                Ok(())
            } else {
                Err(invalid(format!(
                    "{name} must be one of {}",
                    schema.choices.join(", ")
                )))
            }
        }
        ("choice", _) => Err(invalid(format!(
            "{name} must be one of {}",
            schema.choices.join(", ")
        ))),
        ("entity", PropertyValue::String(s)) => {
            let kind = schema.refers_to.as_deref().unwrap_or("entity");
            let found = uuid_of(s).is_some_and(|id| match kind {
                "material" => doc.materials.contains_key(&id),
                _ => doc.element_types.contains_key(&id),
            });
            if found {
                Ok(())
            } else {
                Err(invalid(format!("{name} must be the id of a {kind}")))
            }
        }
        ("entity", _) => Err(invalid(format!(
            "{name} must be the id of a {}",
            schema.refers_to.as_deref().unwrap_or("entity")
        ))),
        _ => Err(invalid(format!("{name} has an unknown unit"))),
    }
}

/// The parameters of a command against the operator's declaration: each
/// stated one checked, each missing one with a default filled in, and the
/// names of those that took a default.
fn resolve(
    doc: &Document,
    schema: &OperatorSchema,
    given: &Properties,
) -> Result<(Properties, Vec<String>), CommandError> {
    for key in given.keys() {
        if !schema.parameters.iter().any(|p| &p.name == key) {
            return Err(invalid(format!(
                "{} has no parameter {key:?}",
                schema.operator
            )));
        }
    }
    let mut resolved = Properties::new();
    let mut proposed = Vec::new();
    for p in &schema.parameters {
        match (given.get(&p.name), &p.default) {
            (Some(value), _) => {
                check_value(doc, p, value)?;
                resolved.insert(p.name.clone(), value.clone());
            }
            (None, Some(default)) => {
                resolved.insert(p.name.clone(), default.clone());
                proposed.push(p.name.clone());
            }
            (None, None) if p.required => {
                return Err(invalid(format!("{} is required", p.name)));
            }
            (None, None) => {}
        }
    }
    Ok((resolved, proposed))
}

/// Whether any entity map of `doc` holds `id`.
fn exists(doc: &Document, id: Uuid) -> bool {
    doc.walls.contains_key(&id)
        || doc.slabs.contains_key(&id)
        || doc.spaces.contains_key(&id)
        || doc.nodes.contains_key(&id)
        || doc.openings.contains_key(&id)
        || doc.occurrences.contains_key(&id)
        || doc.ceilings.contains_key(&id)
        || doc.roofs.contains_key(&id)
        || doc.storeys.contains_key(&id)
        || doc.datums.contains_key(&id)
        || doc.materials.contains_key(&id)
        || doc.element_types.contains_key(&id)
        || doc.layer_sets.contains_key(&id)
        || doc.constraints.contains_key(&id)
        || doc.features.contains_key(&id)
        || doc.coverings.contains_key(&id)
}

fn is_target(doc: &Document, kind: &str, id: Uuid) -> bool {
    match kind {
        "walls" => doc.walls.contains_key(&id),
        "slabs" => doc.slabs.contains_key(&id),
        _ => doc.spaces.contains_key(&id),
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
    if args.version != schema.version {
        return Err(invalid(format!(
            "{} is at version {}; version {} was requested",
            schema.operator, schema.version, args.version
        )));
    }
    let (parameters, proposed) = resolve(doc, &schema, &args.parameters)?;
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
            version: schema.version,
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

/// Wall geometry, found once for a regeneration and only if a wall operator
/// needs it. `None` while the walls cannot be built; the wall features then
/// keep the children they have (7.7 reports the walls).
struct Geometry {
    footprints: Option<BTreeMap<Uuid, WallGeometry>>,
    profiles: Option<BTreeMap<Uuid, WallProfile>>,
}

impl Geometry {
    fn of(doc: &Document) -> Self {
        let needed = doc
            .features
            .values()
            .any(|f| matches!(f.operator.as_str(), "baseboard" | "wall_finish"));
        if needed {
            Geometry {
                footprints: wall_geometry(doc).ok(),
                profiles: wall_profiles(doc).ok(),
            }
        } else {
            Geometry {
                footprints: None,
                profiles: None,
            }
        }
    }
}

/// Re-derives the children of every Feature from the document as it is
/// (8.5). Idempotent.
pub(crate) fn regenerate(doc: &mut Document) {
    if doc.features.is_empty() {
        return;
    }
    let geometry = Geometry::of(doc);
    let ids: Vec<Uuid> = doc.features.keys().copied().collect();
    for id in ids {
        regenerate_one(doc, id, &geometry);
    }
}

/// A child an operator wants, before it is stored.
enum Child {
    Covering(Covering),
    Light(LightSpec),
}

struct LightSpec {
    storey: Uuid,
    element_type: Uuid,
    at: Point,
    light: Light,
}

fn regenerate_one(doc: &mut Document, id: Uuid, geometry: &Geometry) {
    let Some(feature) = doc.features.get(&id).cloned() else {
        return;
    };
    let Some(schema) = schema_of(&feature.operator) else {
        return;
    };
    // The stored parameters, with a declared default for any that is
    // missing (a file written by hand); never an error.
    let mut props = feature.parameters.clone();
    for p in &schema.parameters {
        if let Some(default) = &p.default {
            props
                .entry(p.name.clone())
                .or_insert_with(|| default.clone());
        }
    }
    let planned = match feature.operator.as_str() {
        "baseboard" => plan_baseboard(doc, geometry, id, &feature, &props),
        "wall_finish" => plan_wall_finish(doc, geometry, id, &feature, &props),
        "floor_finish" => Some(plan_floor_finish(doc, id, &feature, &props)),
        "ceiling_light_grid" => Some(plan_lights(doc, &feature, &props)),
        _ => None,
    };
    let Some(planned) = planned else {
        return;
    };
    let wanted: BTreeSet<Uuid> = planned.iter().map(|(cid, _)| *cid).collect();
    let dropped: BTreeSet<Uuid> = feature
        .children
        .iter()
        .filter(|c| !wanted.contains(c))
        .copied()
        .collect();
    drop_children(doc, &dropped);
    for (cid, child) in planned {
        match child {
            Child::Covering(c) => {
                doc.coverings.insert(cid, c);
            }
            Child::Light(spec) => upsert_light(doc, cid, &spec),
        }
    }
    if let Some(f) = doc.features.get_mut(&id) {
        f.children = wanted.into_iter().collect();
    }
}

fn upsert_light(doc: &mut Document, id: Uuid, spec: &LightSpec) {
    let label = match doc.occurrences.get(&id) {
        Some(o) => o.label.clone(),
        None => match doc.labels.allocate("L") {
            Ok(label) => label,
            Err(_) => return,
        },
    };
    let derived = |value: Length| Sourced {
        value,
        source: Source::Derived,
    };
    let zero = Length::from_nanometers(0);
    doc.occurrences.insert(
        id,
        Occurrence {
            label,
            storey: spec.storey,
            element_type: spec.element_type,
            placement: Placement::CeilingMounted {
                x: derived(spec.at.x),
                y: derived(spec.at.y),
            },
            clearance: Clearance {
                front: derived(zero),
                back: derived(zero),
                left: derived(zero),
                right: derived(zero),
            },
            fixed: false,
            overlap_allowed: false,
            light: Some(spec.light.clone()),
            center: spec.at,
        },
    );
}

fn sides(props: &Properties) -> Vec<(WallSide, &'static str)> {
    let left = (WallSide::Left, "left");
    let right = (WallSide::Right, "right");
    match text_of(props, "side") {
        Some("left") => vec![left],
        Some("right") => vec![right],
        _ => vec![left, right],
    }
}

fn material_of(doc: &Document, props: &Properties) -> Option<Uuid> {
    text_of(props, "material")
        .and_then(uuid_of)
        .filter(|m| doc.materials.contains_key(m))
}

/// One finished face of a wall, as plan and elevation numbers.
struct Face {
    /// The face's coordinate across the wall's axis.
    across: i128,
    /// The face's extent along the axis.
    lo: i128,
    hi: i128,
    /// Absolute elevation of the wall's base and of the lowest point of its top.
    base: i128,
    top_min: i128,
    /// Each void: its extent along the axis (low, high) and its absolute sill.
    voids: Vec<(i128, i128, i128)>,
}

fn wall_face(doc: &Document, geometry: &Geometry, wall: Uuid, side: WallSide) -> Option<Face> {
    let w = doc.walls.get(&wall)?;
    let footprint = &geometry.footprints.as_ref()?.get(&wall)?.footprint;
    let profile = geometry.profiles.as_ref()?.get(&wall)?;
    let along_x = matches!(w.direction, Direction::PosX | Direction::NegX);
    let across_of = |p: &Point| if along_x { nm(p.y) } else { nm(p.x) };
    let along_of = |p: &Point| if along_x { nm(p.x) } else { nm(p.y) };
    // Left is a quarter turn counterclockwise from the direction.
    let left_is_high = matches!(w.direction, Direction::PosX | Direction::NegY);
    let want_high = left_is_high == (side == WallSide::Left);
    let crosses = footprint.iter().map(across_of);
    let across = if want_high {
        crosses.max()?
    } else {
        crosses.min()?
    };
    let on_face: Vec<i128> = footprint
        .iter()
        .filter(|p| across_of(p) == across)
        .map(along_of)
        .collect();
    let (lo, hi) = (*on_face.iter().min()?, *on_face.iter().max()?);
    let top_min = profile.top_edge.iter().map(|(_, h)| nm(*h)).min()?;
    let voids = profile
        .voids
        .iter()
        .map(|v| {
            let (a, b) = (nm(v.start), nm(v.end));
            (a.min(b), a.max(b), nm(v.sill))
        })
        .collect();
    Some(Face {
        across,
        lo,
        hi,
        base: nm(profile.base),
        top_min,
        voids,
    })
}

/// What a wall covering has besides its place and size.
struct Made {
    feature: Uuid,
    kind: CoveringKind,
    storey: Uuid,
    material: Option<Uuid>,
}

fn wall_covering(
    made: &Made,
    wall: (Uuid, WallSide),
    face: &Face,
    run: (i128, i128),
    size: (i128, i128),
) -> Option<Covering> {
    Some(Covering {
        feature: made.feature,
        kind: made.kind,
        storey: made.storey,
        host: CoveringHost::Wall {
            wall: wall.0,
            side: wall.1,
            face: to_len(face.across)?,
            start: to_len(run.0)?,
            end: to_len(run.1)?,
        },
        bottom: to_len(face.base)?,
        height: to_len(size.0)?,
        thickness: to_len(size.1)?,
        material: made.material,
    })
}

fn plan_baseboard(
    doc: &Document,
    geometry: &Geometry,
    feature: Uuid,
    f: &Feature,
    props: &Properties,
) -> Option<Vec<(Uuid, Child)>> {
    let height = nm(length_of(props, "height")?);
    let thickness = nm(length_of(props, "thickness")?);
    let material = material_of(doc, props);
    // Only when the walls can be built; otherwise keep what is there.
    geometry.footprints.as_ref()?;
    let mut out = Vec::new();
    for target in &f.targets {
        let Some(wall) = doc.walls.get(target) else {
            continue;
        };
        for (side, name) in sides(props) {
            let Some(face) = wall_face(doc, geometry, *target, side) else {
                continue;
            };
            // Openings whose sill is below the strip's top interrupt it.
            let mut blocked: Vec<(i128, i128)> = face
                .voids
                .iter()
                .filter(|(_, _, sill)| sill - face.base < height)
                .map(|(a, b, _)| (*a, *b))
                .collect();
            blocked.sort();
            let mut runs = Vec::new();
            let mut at = face.lo;
            for (a, b) in blocked {
                if a > at {
                    runs.push((at, a.min(face.hi)));
                }
                at = at.max(b);
            }
            if at < face.hi {
                runs.push((at, face.hi));
            }
            let runs = runs.into_iter().filter(|(a, b)| a < b);
            for (n, run) in runs.enumerate() {
                let made = Made {
                    feature,
                    kind: CoveringKind::Baseboard,
                    storey: wall.storey,
                    material,
                };
                let covering =
                    wall_covering(&made, (*target, side), &face, run, (height, thickness));
                if let Some(c) = covering {
                    out.push((
                        Uuid::derive(*target, "baseboard", &format!("{name}:{n}")),
                        Child::Covering(c),
                    ));
                }
            }
        }
    }
    Some(out)
}

fn plan_wall_finish(
    doc: &Document,
    geometry: &Geometry,
    feature: Uuid,
    f: &Feature,
    props: &Properties,
) -> Option<Vec<(Uuid, Child)>> {
    let thickness = nm(length_of(props, "thickness")?);
    let stated = length_of(props, "height").map(nm);
    let material = material_of(doc, props);
    geometry.footprints.as_ref()?;
    let mut out = Vec::new();
    for target in &f.targets {
        let Some(wall) = doc.walls.get(target) else {
            continue;
        };
        for (side, name) in sides(props) {
            let Some(face) = wall_face(doc, geometry, *target, side) else {
                continue;
            };
            let height = stated.unwrap_or(face.top_min - face.base);
            if height <= 0 || face.lo >= face.hi {
                continue;
            }
            let made = Made {
                feature,
                kind: CoveringKind::WallFinish,
                storey: wall.storey,
                material,
            };
            let covering = wall_covering(
                &made,
                (*target, side),
                &face,
                (face.lo, face.hi),
                (height, thickness),
            );
            if let Some(c) = covering {
                out.push((
                    Uuid::derive(*target, "wall_finish", &format!("{name}:0")),
                    Child::Covering(c),
                ));
            }
        }
    }
    Some(out)
}

fn plan_floor_finish(
    doc: &Document,
    feature: Uuid,
    f: &Feature,
    props: &Properties,
) -> Vec<(Uuid, Child)> {
    let Some(thickness) = length_of(props, "thickness") else {
        return Vec::new();
    };
    let material = material_of(doc, props);
    let mut out = Vec::new();
    for target in &f.targets {
        let Some(slab) = doc.slabs.get(target) else {
            continue;
        };
        let Some(storey) = doc.storeys.get(&slab.storey) else {
            continue;
        };
        // The finish lies on the slab's top.
        let Some(top) = to_len(nm(storey.elevation.value) + nm(slab.elevation.value)) else {
            continue;
        };
        out.push((
            Uuid::derive(*target, "floor_finish", "floor:0"),
            Child::Covering(Covering {
                feature,
                kind: CoveringKind::FloorFinish,
                storey: slab.storey,
                host: CoveringHost::Slab { slab: *target },
                bottom: top,
                height: thickness,
                thickness,
                material,
            }),
        ));
    }
    out
}

/// Whether the point is strictly inside the polygon (never on its edge).
fn strictly_inside(poly: &[Point], x: i128, y: i128) -> bool {
    let mut inside = false;
    for (i, a) in poly.iter().enumerate() {
        let b = poly.get((i + 1) % poly.len()).unwrap_or(a);
        let (ax, ay, bx, by) = (nm(a.x), nm(a.y), nm(b.x), nm(b.y));
        // On the edge.
        let cross = (bx - ax) * (y - ay) - (by - ay) * (x - ax);
        if cross == 0 && x >= ax.min(bx) && x <= ax.max(bx) && y >= ay.min(by) && y <= ay.max(by) {
            return false;
        }
        if (ay > y) != (by > y) {
            // The edge crosses the horizontal through the point; is the
            // crossing to its right?
            let to_right = if by > ay {
                (x - ax) * (by - ay) < (bx - ax) * (y - ay)
            } else {
                (x - ax) * (by - ay) > (bx - ax) * (y - ay)
            };
            if to_right {
                inside = !inside;
            }
        }
    }
    inside
}

/// `count` positions `spacing` apart, centered in `lo..hi` and rounded to
/// the 1/16 in grid: as many as fit, and at least one.
fn centered_positions(lo: i128, hi: i128, spacing: i128) -> Vec<i128> {
    let width = hi - lo;
    let count = (width / spacing).max(1);
    let first = lo + (width - (count - 1) * spacing) / 2;
    let grid = i128::from(GRID_NM);
    (0..count)
        .map(|i| (first + i * spacing + grid / 2).div_euclid(grid) * grid)
        .collect()
}

fn plan_lights(doc: &Document, f: &Feature, props: &Properties) -> Vec<(Uuid, Child)> {
    let fixture = text_of(props, "fixture")
        .and_then(uuid_of)
        .filter(|id| doc.element_types.contains_key(id));
    let (Some(fixture), Some(sx), Some(sy), Some(lumens), Some(kelvin)) = (
        fixture,
        length_of(props, "spacing_x").map(nm),
        length_of(props, "spacing_y").map(nm),
        integer_of(props, "lumens").and_then(|v| u32::try_from(v).ok()),
        integer_of(props, "kelvin").and_then(|v| u32::try_from(v).ok()),
    ) else {
        return Vec::new();
    };
    if sx <= 0 || sy <= 0 {
        return Vec::new();
    }
    let source = |name: &str| {
        if f.proposed.iter().any(|p| p == name) {
            Source::Proposed
        } else {
            Source::UserStated
        }
    };
    let mut out = Vec::new();
    for target in &f.targets {
        let Some(space) = doc.spaces.get(target) else {
            continue;
        };
        let xs: Vec<i128> = space.boundary.iter().map(|p| nm(p.x)).collect();
        let ys: Vec<i128> = space.boundary.iter().map(|p| nm(p.y)).collect();
        let (Some(x0), Some(x1), Some(y0), Some(y1)) = (
            xs.iter().min(),
            xs.iter().max(),
            ys.iter().min(),
            ys.iter().max(),
        ) else {
            continue;
        };
        let cols = centered_positions(*x0, *x1, sx);
        for (row, y) in centered_positions(*y0, *y1, sy).into_iter().enumerate() {
            for (col, x) in cols.iter().enumerate() {
                if !strictly_inside(&space.boundary, *x, y) {
                    continue;
                }
                let (Some(px), Some(py)) = (to_len(*x), to_len(y)) else {
                    continue;
                };
                out.push((
                    Uuid::derive(*target, "ceiling_light_grid", &format!("{row}:{col}")),
                    Child::Light(LightSpec {
                        storey: space.storey,
                        element_type: fixture,
                        at: Point { x: px, y: py },
                        light: Light {
                            kind: LightKind::Rect,
                            lumens: Sourced {
                                value: lumens,
                                source: source("lumens"),
                            },
                            kelvin: Sourced {
                                value: kelvin,
                                source: source("kelvin"),
                            },
                            ies: None,
                        },
                    }),
                ));
            }
        }
    }
    out
}
