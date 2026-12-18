//! Checking stated parameter values against their declarations.

use super::*;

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
pub(super) fn resolve(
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
pub(super) fn exists(doc: &Document, id: Uuid) -> bool {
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

pub(super) fn is_target(doc: &Document, kind: &str, id: Uuid) -> bool {
    match kind {
        "walls" => doc.walls.contains_key(&id),
        "slabs" => doc.slabs.contains_key(&id),
        _ => doc.spaces.contains_key(&id),
    }
}
