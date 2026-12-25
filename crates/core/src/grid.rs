//! The 1/16 in grid rule for user-stated command values (spec 5.3, T-190).
//!
//! The text parser already rejects user input finer than the grid; this is
//! the same rule for commands, which carry nanometers. `propose` runs it on
//! every submitted command, before defaults are filled or moves resolved, so
//! commands the System generates are not checked. User-stated means:
//!
//! - every `Sourced<Length>` with source UserStated;
//! - the length values of an AddConstraint with source UserStated;
//! - the value of a SetConstraintValue (it states the dimension);
//! - the delta or target of a move;
//! - declared dimensions with authority UserStatedExact.
//!
//! Derived, Measured, Imported and Proposed values, and manufacturer or CAD
//! dimensions, are exempt.

use crate::command::{Action, CommandError, Motion};
use crate::create::{CreateRoof, CreateWall};
use crate::document::{
    Authority, Clearance, ConstraintKind, DeclaredDimensions, Layer, Overhang, Placement,
    PropertyValue, Source, Sourced, WallTop,
};
use crate::length::Length;
use crate::opening_style::StyleRequest;
use crate::units::{GRID_NM, round_half_even};

/// The source of `value` after a command rewrote a value that had `source`
/// (T-285, 5.3). A user-stated value that no longer lies on the grid was
/// never stated by the user, so it becomes Derived; every other case keeps
/// its source.
pub(crate) fn source_after_rewrite(source: Source, value: Length) -> Source {
    if source == Source::UserStated && value.nanometers() % GRID_NM != 0 {
        Source::Derived
    } else {
        source
    }
}

/// User-stated lengths of one command, as (JSON pointer in the command, value).
struct Stated(Vec<(String, Length)>);

impl Stated {
    fn always(&mut self, at: &str, v: Length) {
        self.0.push((at.to_string(), v));
    }

    fn declared(&mut self, d: &DeclaredDimensions) {
        if d.authority == Authority::UserStatedExact {
            self.always("/args/declared_dimensions/width", d.width);
            self.always("/args/declared_dimensions/depth", d.depth);
            self.always("/args/declared_dimensions/height", d.height);
        }
    }

    fn sourced(&mut self, at: &str, s: &Sourced<Length>) {
        if s.source == Source::UserStated {
            self.always(at, s.value);
        }
    }

    fn option(&mut self, at: &str, s: &Option<Sourced<Length>>) {
        if let Some(s) = s {
            self.sourced(at, s);
        }
    }

    fn layers(&mut self, at: &str, layers: &[Layer]) {
        for (i, l) in layers.iter().enumerate() {
            self.sourced(&format!("{at}/{i}/thickness"), &l.thickness);
        }
    }

    fn motion(&mut self, m: &Motion) {
        match m {
            Motion::Delta { delta, .. } => self.always("/args/motion/delta", *delta),
            Motion::Target { target, .. } => self.always("/args/motion/target", *target),
        }
    }

    fn placement(&mut self, p: &Placement) {
        match p {
            Placement::Floor {
                x, y, elevation, ..
            } => {
                self.sourced("/args/placement/x", x);
                self.sourced("/args/placement/y", y);
                self.sourced("/args/placement/elevation", elevation);
            }
            Placement::WallMounted {
                offset, elevation, ..
            } => {
                self.sourced("/args/placement/offset", offset);
                self.sourced("/args/placement/elevation", elevation);
            }
            Placement::CeilingMounted { x, y, .. } => {
                self.sourced("/args/placement/x", x);
                self.sourced("/args/placement/y", y);
            }
        }
    }

    fn clearance(&mut self, c: &Clearance) {
        self.sourced("/args/clearance/front", &c.front);
        self.sourced("/args/clearance/back", &c.back);
        self.sourced("/args/clearance/left", &c.left);
        self.sourced("/args/clearance/right", &c.right);
    }

    fn overhang(&mut self, o: &Overhang) {
        self.sourced("/args/overhang/pos_x", &o.pos_x);
        self.sourced("/args/overhang/neg_x", &o.neg_x);
        self.sourced("/args/overhang/pos_y", &o.pos_y);
        self.sourced("/args/overhang/neg_y", &o.neg_y);
    }

    fn wall(&mut self, w: &CreateWall) {
        if let Some(layers) = &w.layers {
            self.layers("/args/layers", layers);
        }
        self.option("/args/left_extent", &w.left_extent);
        self.option("/args/base_offset", &w.base_offset);
        if let Some(WallTop::Height { height }) = &w.top {
            self.sourced("/args/top/height", height);
        }
    }

    fn roof(&mut self, r: &CreateRoof) {
        self.option("/args/high_edge_height", &r.high_edge_height);
        self.option("/args/low_edge_height", &r.low_edge_height);
        if let Some(o) = &r.overhang {
            self.overhang(o);
        }
        self.option("/args/thickness", &r.thickness);
        self.option("/args/fascia_depth", &r.fascia_depth);
    }
}

/// Every user-stated length in `action`, in field order. The match is
/// exhaustive so that a new command kind has to be considered here.
fn user_stated(action: &Action) -> Vec<(String, Length)> {
    let mut s = Stated(Vec::new());
    match action {
        // Node positions are provisional until solved; datums, spaces and
        // the rest carry no length with a source.
        Action::CreateNode(_)
        | Action::MergeWalls(_)
        | Action::RotateOccurrence(_)
        | Action::SetOccurrenceType(_)
        | Action::SetSurfaceMaterial(_)
        | Action::DeleteEntity(_)
        | Action::RemoveConstraint(_)
        | Action::SetWallFunction(_)
        | Action::SetOpeningSwing(_)
        | Action::AcknowledgeViolations(_)
        | Action::RemoveOperator(_)
        | Action::SetVariantSelection(_)
        | Action::SetVariantSlot(_)
        | Action::CreateLightingPreset(_)
        | Action::SetProjectUnits(_)
        | Action::SetSite(_)
        | Action::SetWalkStart(_)
        | Action::RenameEntity(_)
        | Action::CreateDatum(_)
        | Action::ImportLightProfile(_) => {}
        // A stated parameter is the user's; a default is filled in later.
        Action::ApplyOperator(a) => {
            for (name, value) in &a.parameters {
                if let PropertyValue::Length(l) = value {
                    s.always(&format!("/args/parameters/{name}"), *l);
                }
            }
        }
        Action::CreateSpace(sp) => {
            s.always("/args/seed/x", sp.seed.x);
            s.always("/args/seed/y", sp.seed.y);
        }
        Action::CreateWall(w) => s.wall(w),
        // A viewpoint's place is where the user put it.
        Action::SetCameraBookmark(b) => {
            s.always("/args/position/x", b.position.x);
            s.always("/args/position/y", b.position.y);
            s.option("/args/eye_height", &b.eye_height);
        }
        Action::SetWallLayers(w) => {
            s.layers("/args/layers", &w.layers);
            s.sourced("/args/left_extent", &w.left_extent);
        }
        Action::SplitWall(w) => s.always("/args/offset", w.offset),
        Action::MoveWall(m) => s.motion(&m.motion),
        Action::MoveOpening(m) => s.motion(&m.motion),
        Action::MoveOccurrence(m) => s.motion(&m.motion),
        Action::CreateOpening(o) => {
            s.sourced("/args/offset", &o.offset);
            s.option("/args/width", &o.width);
            s.option("/args/height", &o.height);
            s.option("/args/sill", &o.sill);
        }
        Action::PlaceOccurrence(o) => {
            s.placement(&o.placement);
            if let Some(c) = &o.clearance {
                s.clearance(c);
            }
        }
        Action::AddConstraint(c) if c.source == Source::UserStated => match &c.kind {
            ConstraintKind::Distance { value, .. }
            | ConstraintKind::Fixed { value, .. }
            | ConstraintKind::MinClearance { value, .. }
            | ConstraintKind::Diagonal { value, .. } => s.always("/args/kind/value", *value),
            ConstraintKind::Align { .. } | ConstraintKind::Equal { .. } => {}
        },
        Action::AddConstraint(_) => {}
        Action::SetConstraintValue(v) => s.always("/args/value", v.value),
        Action::SetOpeningSize(o) => {
            for (at, v) in [
                ("/args/width", o.width),
                ("/args/height", o.height),
                ("/args/sill", o.sill),
            ] {
                if let Some(v) = v {
                    s.always(at, v);
                }
            }
        }
        Action::SetOpeningStyle(o) => {
            if let Some(StyleRequest::Barn {
                overlap,
                standoff,
                rail_height,
                leaf_thickness,
                ..
            }) = &o.style
            {
                for (at, v) in [
                    ("/args/style/overlap", overlap),
                    ("/args/style/standoff", standoff),
                    ("/args/style/rail_height", rail_height),
                    ("/args/style/leaf_thickness", leaf_thickness),
                ] {
                    if let Some(v) = v {
                        s.always(at, *v);
                    }
                }
            }
        }
        Action::SetSpace(sp) => {
            if let Some(seed) = sp.seed {
                s.always("/args/seed/x", seed.x);
                s.always("/args/seed/y", seed.y);
            }
        }
        Action::SetSlab(sl) => {
            for (at, v) in [
                ("/args/thickness", sl.thickness),
                ("/args/elevation", sl.elevation),
            ] {
                if let Some(v) = v {
                    s.always(at, v);
                }
            }
        }
        Action::SetCeiling(c) => {
            for (at, v) in [
                ("/args/thickness", c.thickness),
                ("/args/elevation", c.elevation),
            ] {
                if let Some(v) = v {
                    s.always(at, v);
                }
            }
        }
        Action::SetWallTop(t) => {
            if let WallTop::Height { height } = &t.top {
                s.always("/args/top/height/value", height.value);
            }
        }
        Action::SetRoof(r) => {
            for (at, v) in [
                ("/args/high_edge_height", r.high_edge_height),
                ("/args/low_edge_height", r.low_edge_height),
                ("/args/overhang", r.overhang),
                ("/args/thickness", r.thickness),
                ("/args/fascia_depth", r.fascia_depth),
            ] {
                if let Some(v) = v {
                    s.always(at, v);
                }
            }
        }
        Action::SetStorey(st) => {
            s.sourced("/args/elevation", &st.elevation);
            s.sourced("/args/floor_to_floor", &st.floor_to_floor);
            s.sourced("/args/default_ceiling_height", &st.default_ceiling_height);
        }
        Action::CreateMaterial(m) => {
            if let Some(t) = &m.tile_size
                && t.authority == Authority::UserStatedExact
            {
                s.always("/args/tile_size/width", t.width);
                s.always("/args/tile_size/height", t.height);
            }
        }
        Action::ImportMaterial(m) => {
            if m.tile_size.authority == Authority::UserStatedExact {
                s.always("/args/tile_size/width", m.tile_size.width);
                s.always("/args/tile_size/height", m.tile_size.height);
            }
        }
        Action::CreateSlab(sl) => {
            s.option("/args/thickness", &sl.thickness);
            s.option("/args/elevation", &sl.elevation);
        }
        Action::CreateCeiling(c) => {
            s.option("/args/thickness", &c.thickness);
            s.option("/args/elevation", &c.elevation);
        }
        Action::CreateRoof(r) => s.roof(r),
        Action::CreateUnderlay(u) => {
            s.sourced("/args/calibration/distance", &u.calibration.distance);
            if let Some(k) = &u.check {
                s.sourced("/args/check/distance", &k.distance);
            }
        }
        Action::SetUnderlayCalibration(u) => {
            s.sourced("/args/calibration/distance", &u.calibration.distance);
            if let Some(k) = &u.check {
                s.sourced("/args/check/distance", &k.distance);
            }
        }
        Action::CreateElementType(t) => s.declared(&t.declared_dimensions),
        Action::ImportModel(m) => s.declared(&m.declared_dimensions),
        Action::ReplaceAsset(a) => {
            for d in a.grown.values() {
                s.declared(d);
            }
        }
        Action::SetMaterial(m) => {
            if let Some(t) = &m.tile_size
                && t.authority == Authority::UserStatedExact
            {
                s.always("/args/tile_size/width", t.width);
                s.always("/args/tile_size/height", t.height);
            }
        }
    }
    s.0
}

/// The grid value nearest `v`, ties to even as the parser rounds (5.3). At
/// the ends of the range, where that value does not fit, the next grid value
/// toward zero.
pub(crate) fn nearest_grid(v: Length) -> Length {
    let n = i128::from(v.nanometers());
    let d = i128::from(GRID_NM);
    let fit = |q: i128| i64::try_from(q.saturating_mul(d)).ok();
    let nm = fit(round_half_even(n, d))
        .or_else(|| fit(n / d))
        .unwrap_or(0);
    Length::from_nanometers(nm)
}

/// The first user-stated length in `action` off the 1/16 in grid, as an
/// error naming it and the nearest grid value (5.3).
pub(crate) fn check_user_grid(action: &Action) -> Result<(), CommandError> {
    match user_stated(action)
        .into_iter()
        .find(|(_, v)| v.nanometers() % GRID_NM != 0)
    {
        Some((argument, value)) => Err(CommandError::OffGrid {
            argument,
            value,
            nearest: nearest_grid(value),
        }),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
