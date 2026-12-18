use super::*;

/// Parses a typed distance (5.2): bare numbers in the project unit, the
/// 1/16 in grid enforced with the nearest grid value offered (5.3), never
/// negative. The caller echoes the result with `format_length`.
pub fn parse_value(text: &str, unit: ProjectUnit) -> Result<Length, String> {
    match parse_signed(text, unit) {
        Ok(length) if length.nanometers() < 0 => Err("a distance cannot be negative".to_string()),
        other => other,
    }
}

/// A user-typed coordinate, which may be negative, on the 1/16 in grid (5.3).
pub fn parse_signed(text: &str, unit: ProjectUnit) -> Result<Length, String> {
    match parse_length(text, InputContext::User, unit) {
        Ok(parsed) => Ok(parsed.length),
        Err(ParseError::OffGrid { nearest }) => Err(format!(
            "finer than 1/16 in; the nearest value is {}",
            format_length(nearest)
        )),
        Err(e) => Err(e.to_string()),
    }
}

/// The driving Distance between the picked references, with `a` the one at
/// the lower coordinate now so `value` is the distance between them (7.1,
/// Q-13): user-stated, or Measured with provenance Transcribed when read off
/// the underlay (6.6).
pub fn distance_action(
    doc: &Document,
    pair: &Pair,
    value: Length,
    transcribed: bool,
) -> Result<Action, String> {
    let at = |r: &Reference| reference_coordinate(doc, r, pair.axis).map_err(|e| format!("{e:?}"));
    let (a, b) = if at(&pair.b.reference)? < at(&pair.a.reference)? {
        (&pair.b, &pair.a)
    } else {
        (&pair.a, &pair.b)
    };
    Ok(Action::AddConstraint(AddConstraint {
        kind: ConstraintKind::Distance {
            a: a.reference,
            b: b.reference,
            axis: pair.axis,
            value,
            tolerance: None,
        },
        status: None,
        // Read off the paper plan: Measured, provenance Transcribed (6.6).
        source: if transcribed {
            Source::Measured
        } else {
            Source::UserStated
        },
        provenance: transcribed.then_some(Provenance::Transcribed),
    }))
}

/// The Align of the picked references on their axis, user-stated (7.1).
pub fn align_action(pair: &Pair) -> Action {
    Action::AddConstraint(AddConstraint {
        kind: ConstraintKind::Align {
            a: pair.a.reference,
            b: pair.b.reference,
            axis: pair.axis,
        },
        status: None,
        source: Source::UserStated,
        provenance: None,
    })
}

/// The Equal of two Distance dimensions: the second takes the first's
/// value (Q-14).
pub fn equal_action(first: Uuid, second: Uuid) -> Action {
    Action::AddConstraint(AddConstraint {
        kind: ConstraintKind::Equal { first, second },
        status: None,
        source: Source::UserStated,
        provenance: None,
    })
}

fn sum(a: Length, b: Length) -> Result<Length, String> {
    a.nanometers()
        .checked_add(b.nanometers())
        .map(Length::from_nanometers)
        .ok_or_else(|| "that value is out of range".to_string())
}

/// The Fixed of `picked` at `typed` from the origin datum on its axis
/// (7.1): the stored value is the coordinate, the origin plus `typed`.
pub fn fixed_action(doc: &Document, picked: &Picked, typed: Length) -> Result<Action, String> {
    let axis = picked.axis.ok_or("a point has no axis")?;
    let value = sum(origin_coordinate(doc, axis), typed)?;
    Ok(Action::AddConstraint(AddConstraint {
        kind: ConstraintKind::Fixed {
            reference: picked.reference,
            axis,
            value,
        },
        status: None,
        source: Source::UserStated,
        provenance: None,
    }))
}

/// A dimension's value as the plan shows it: a Distance's value, a Fixed's
/// from the origin datum. None for a constraint with no value.
pub fn shown_value(doc: &Document, constraint: Uuid) -> Option<Length> {
    match &doc.constraints.get(&constraint)?.kind {
        ConstraintKind::Distance { value, .. } => Some(*value),
        ConstraintKind::Fixed { axis, value, .. } => Some(from_origin(doc, *axis, *value)),
        _ => None,
    }
}

/// A measurement against the model (7.2, 7.5): its typed value, the value
/// the driving geometry gives and core's residual, `computed - typed`. A
/// Fixed's values read from the origin datum, as the plan shows it. None for
/// a constraint with no value.
pub fn residual_text(
    doc: &Document,
    kind: &ConstraintKind,
    value: Option<Length>,
    computed: Option<Length>,
    residual: Option<Length>,
) -> Option<String> {
    let shown = |l: Length| match kind {
        ConstraintKind::Fixed { axis, .. } => from_origin(doc, *axis, l),
        _ => l,
    };
    let typed = format!("typed {}", format_length(shown(value?)));
    let (Some(computed), Some(residual)) = (computed, residual) else {
        return Some(format!(
            "{typed}; no driving dimensions tie its references, so there is no computed \
             value or residual"
        ));
    };
    let agrees = if residual.nanometers() == 0 {
        " (they agree)"
    } else {
        ""
    };
    Some(format!(
        "{typed}, computed {}, residual {}{agrees}",
        format_length(shown(computed)),
        format_length(residual)
    ))
}

/// [`residual_text`] of a Reference Distance or Fixed of `doc`, from core's
/// constraint report; None for any other constraint.
pub fn reference_check(doc: &Document, constraint: Uuid) -> Option<String> {
    let c = doc.constraints.get(&constraint)?;
    if c.status != ConstraintStatus::Reference || shown_value(doc, constraint).is_none() {
        return None;
    }
    let solution = match LayerA::default().solve(doc) {
        Ok(solution) => solution,
        Err(e) => return Some(format!("The residual cannot be computed: {e}")),
    };
    let report = solution.constraints.get(&constraint)?;
    residual_text(doc, &c.kind, report.value, report.computed, report.residual)
}

/// Retypes a dimension: SetConstraintValue with `typed` as the plan shows
/// it (a Fixed's is from the origin datum). Only a Distance or Fixed has a
/// value.
pub fn set_value_action(doc: &Document, constraint: Uuid, typed: Length) -> Result<Action, String> {
    let c = doc
        .constraints
        .get(&constraint)
        .ok_or("no such dimension")?;
    let value = match &c.kind {
        ConstraintKind::Distance { .. } => typed,
        ConstraintKind::Fixed { axis, .. } => sum(origin_coordinate(doc, *axis), typed)?,
        _ => return Err("only a distance or fixed dimension has a value".to_string()),
    };
    Ok(Action::SetConstraintValue(SetConstraintValue {
        target: DimensionTarget::Constraint { constraint },
        value,
        status: None,
        source: None,
    }))
}

/// Makes a dimension Driving or Reference, keeping its value (7.2).
pub fn set_status_action(
    doc: &Document,
    constraint: Uuid,
    status: ConstraintStatus,
) -> Result<Action, String> {
    let c = doc
        .constraints
        .get(&constraint)
        .ok_or("no such dimension")?;
    let value = match &c.kind {
        ConstraintKind::Distance { value, .. } | ConstraintKind::Fixed { value, .. } => *value,
        _ => return Err("only a distance or fixed dimension has a status".to_string()),
    };
    Ok(Action::SetConstraintValue(SetConstraintValue {
        target: DimensionTarget::Constraint { constraint },
        value,
        status: Some(status),
        source: None,
    }))
}
