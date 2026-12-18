//! SetRoof (spec 6.5, 7.4, 8.2; DEC-19, DEC-20, DEC-23; Q-94 (17)).
//!
//! CreateRoof fixes a roof's heights, pitch, overhang, thickness and fascia
//! when it is made. SetRoof changes them afterwards, modelled on SetSlab and
//! SetCeiling (DEC-19): every field is optional, at least one is given, and a
//! field not named is untouched. A given length is stored UserStated, so it
//! must be on the 1/16 in grid (5.3). The footprint, slope direction and
//! ledger are not edited; the roof is deleted and drawn again for those.
//!
//! The overhang is one distance for every edge, as in the Shed roof form; a
//! ledger edge takes none, which `derive_roofs` restores at commit (Q-68).
//!
//! A pitch and a low edge height say the same thing twice once the high edge
//! is stated, so giving one clears the other, as CreateRoof resolves them:
//! a pitch clears the stated low edge, which is then derived from the high
//! edge; a low edge clears the pitch. A roof whose high edge is itself
//! derived from a low edge and a pitch keeps both, since each is needed.
//! Stating the high edge of a roof with a pitch likewise clears the stated
//! low edge. A thickness or fascia depth of zero or less, a negative
//! overhang and a pitch with no run are refused as InvalidArguments, so the
//! proposal shows the error before Confirm and nothing panics. Whether the
//! result is a well-defined roof is `propose`'s re-derivation (7.7).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::command::CommandError;
use crate::create::ensure_material;
use crate::document::{Document, Pitch, Source, Sourced};
use crate::identity::Uuid;
use crate::length::Length;

/// Changes a roof's heights, pitch, overhang, thickness, fascia and materials
/// (DEC-23, DEC-50).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetRoof {
    pub roof: Uuid,
    /// The underside at the high edge, user-stated; absent leaves it as is.
    pub high_edge_height: Option<Length>,
    /// The underside at the low side, user-stated; absent leaves it as is.
    pub low_edge_height: Option<Length>,
    /// The new pitch, user-stated; absent leaves it as is.
    pub pitch: Option<Pitch>,
    /// One overhang for every edge, user-stated; absent leaves them as are.
    pub overhang: Option<Length>,
    /// The new thickness, user-stated; absent leaves it as is.
    pub thickness: Option<Length>,
    /// The new fascia depth, user-stated; absent leaves it as is.
    pub fascia_depth: Option<Length>,
    /// The roof's materials by slot name, replaced together (DEC-50);
    /// absent leaves them as they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_slots: Option<BTreeMap<String, Uuid>>,
}

fn stated(value: Length) -> Sourced<Length> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

fn invalid(text: &str) -> CommandError {
    CommandError::InvalidArguments(text.to_string())
}

pub(crate) fn set_roof(doc: &mut Document, args: &SetRoof) -> Result<(), CommandError> {
    if [
        args.high_edge_height,
        args.low_edge_height,
        args.overhang,
        args.thickness,
        args.fascia_depth,
    ]
    .iter()
    .all(Option::is_none)
        && args.pitch.is_none()
        && args.material_slots.is_none()
    {
        return Err(invalid(
            "none of high edge height, low edge height, pitch, overhang, thickness, fascia depth and materials is given",
        ));
    }
    for material in args.material_slots.iter().flat_map(BTreeMap::values) {
        ensure_material(doc, *material)?;
    }
    for (name, value) in [
        ("thickness", args.thickness),
        ("fascia depth", args.fascia_depth),
    ] {
        if value.is_some_and(|v| v.nanometers() <= 0) {
            return Err(invalid(&format!("{name} must be more than 0")));
        }
    }
    if args.high_edge_height.is_some_and(|v| v.nanometers() <= 0) {
        return Err(invalid("high edge height must be more than 0"));
    }
    if args.overhang.is_some_and(|v| v.nanometers() < 0) {
        return Err(invalid("overhang must not be negative"));
    }
    if args.pitch.is_some_and(|p| p.run == 0) {
        return Err(invalid("the pitch run must be more than 0"));
    }
    let roof = doc
        .roofs
        .get_mut(&args.roof)
        .ok_or(CommandError::UnknownEntity(args.roof))?;
    if let Some(v) = args.high_edge_height {
        roof.high_edge_height = stated(v);
    }
    // With the high edge derived from the low edge and the pitch, both stay.
    let anchored = roof.high_edge_height.source != Source::Derived;
    if let Some(p) = args.pitch {
        roof.pitch = Some(Sourced {
            value: p,
            source: Source::UserStated,
        });
        if anchored && args.low_edge_height.is_none() {
            roof.low_edge_height = None;
        }
    }
    if let Some(v) = args.low_edge_height {
        roof.low_edge_height = Some(stated(v));
        if anchored && args.pitch.is_none() {
            roof.pitch = None;
        }
    }
    if args.high_edge_height.is_some() && args.low_edge_height.is_none() && roof.pitch.is_some() {
        roof.low_edge_height = None;
    }
    if let Some(v) = args.overhang {
        let each = stated(v);
        roof.overhang.pos_x = each.clone();
        roof.overhang.neg_x = each.clone();
        roof.overhang.pos_y = each.clone();
        roof.overhang.neg_y = each;
    }
    if let Some(v) = args.thickness {
        roof.thickness = stated(v);
    }
    if let Some(v) = args.fascia_depth {
        roof.fascia_depth = stated(v);
    }
    if let Some(slots) = &args.material_slots {
        roof.material_slots = slots.clone();
    }
    if args.high_edge_height.is_some() || args.low_edge_height.is_some() {
        low_below_high(&roof.high_edge_height, roof.low_edge_height.as_ref())?;
    }
    Ok(())
}

/// Refuses a stated low edge height that is not below the high edge: the
/// roof would rise against its slope direction (6.5, REVIEW-2 M-2). A
/// derived height is the solver's to keep consistent, not the command's.
pub(crate) fn low_below_high(
    high: &Sourced<Length>,
    low: Option<&Sourced<Length>>,
) -> Result<(), CommandError> {
    match low {
        Some(low)
            if low.source != Source::Derived
                && high.source != Source::Derived
                && low.value.nanometers() >= high.value.nanometers() =>
        {
            Err(invalid(
                "low edge height must be below the high edge height",
            ))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
pub(crate) mod tests;
