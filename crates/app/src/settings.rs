//! Project and storey settings (T-219; spec 5.2, 6; Q-86 (9); Q-93).
//!
//! The project's default unit is how a bare number is read (5.2); changing it
//! stores no length, so every committed length is unchanged. A storey's
//! name, elevation, floor-to-floor and default ceiling height are replaced
//! through SetStorey, which takes all four, so a blank box keeps the stored
//! value and its source and a typed one is UserStated. Ceilings that take the
//! default read it from the storey (DEC-21), so changing it moves them and
//! no other. The app computes no geometry here.

use archviz_core::{Action, Length, ProjectUnit, SetStorey, Source, Sourced, Uuid};

use crate::dimension::{parse_signed, parse_value};

/// SetProjectUnits when `chosen` is not already the unit; None otherwise.
pub fn unit_action(current: ProjectUnit, chosen: ProjectUnit) -> Option<Action> {
    (current != chosen).then_some(Action::SetProjectUnits(archviz_core::SetProjectUnits {
        default_unit: chosen,
    }))
}

/// The unit as a user reads it.
pub fn unit_name(unit: ProjectUnit) -> &'static str {
    match unit {
        ProjectUnit::Inches => "inches",
        ProjectUnit::Feet => "feet",
    }
}

/// The four boxes of a storey: name, elevation, floor-to-floor and default
/// ceiling height.
pub type Boxes = [String; 4];

/// SetStorey for what is typed on the storey `current` (whose `storey` names
/// it). A blank box leaves that field, with its source, as it is; a typed
/// one is UserStated. None when all four are blank; an error naming the
/// first box that does not parse. A floor-to-floor or ceiling height of zero
/// or less is refused here, an elevation may be negative.
pub fn storey_action(
    current: &SetStorey,
    typed: &Boxes,
    unit: ProjectUnit,
) -> Result<Option<Action>, String> {
    let [name, elevation, floor_to_floor, ceiling] = typed;
    let stated = |value: Length| Sourced {
        value,
        source: Source::UserStated,
    };
    let length = |label: &str,
                  text: &str,
                  signed: bool,
                  now: &Sourced<Length>|
     -> Result<Sourced<Length>, String> {
        if text.trim().is_empty() {
            return Ok(now.clone());
        }
        let v = if signed {
            parse_signed(text, unit)
        } else {
            parse_value(text, unit)
        }
        .map_err(|e| format!("{label}: {e}"))?;
        if !signed && v.nanometers() <= 0 {
            return Err(format!("{label}: must be more than 0"));
        }
        Ok(stated(v))
    };
    let next = SetStorey {
        storey: current.storey,
        name: if name.trim().is_empty() {
            current.name.clone()
        } else {
            name.trim().to_string()
        },
        elevation: length("elevation", elevation, true, &current.elevation)?,
        floor_to_floor: length(
            "floor-to-floor",
            floor_to_floor,
            false,
            &current.floor_to_floor,
        )?,
        default_ceiling_height: length(
            "default ceiling height",
            ceiling,
            false,
            &current.default_ceiling_height,
        )?,
    };
    Ok((next != *current).then_some(Action::SetStorey(next)))
}

/// What the settings controls hold between frames.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Panel {
    /// The boxes typed for each storey; blank leaves a field unchanged.
    pub storeys: std::collections::BTreeMap<Uuid, Boxes>,
    /// The Site section's drafts (T-603).
    pub(crate) site: crate::settings_ui::site::Form,
}

#[cfg(test)]
mod tests {
    use super::*;

    const IN: i64 = 25_400_000;
    const FT: i64 = 12 * IN;

    fn sourced(value: i64, source: Source) -> Sourced<Length> {
        Sourced {
            value: Length::from_nanometers(value),
            source,
        }
    }

    fn storey() -> SetStorey {
        SetStorey {
            storey: Some(Uuid::from_bytes([7; 16])),
            name: "Ground".to_string(),
            elevation: sourced(0, Source::UserStated),
            floor_to_floor: sourced(10 * FT, Source::Proposed),
            default_ceiling_height: sourced(9 * FT, Source::Proposed),
        }
    }

    fn typed(a: &str, b: &str, c: &str, d: &str) -> Boxes {
        [a, b, c, d].map(str::to_string)
    }

    fn built(typed: &Boxes) -> Result<SetStorey, String> {
        match storey_action(&storey(), typed, ProjectUnit::Inches)? {
            Some(Action::SetStorey(s)) => Ok(s),
            other => Err(format!("not a SetStorey: {other:?}")),
        }
    }

    #[test]
    fn the_unit_is_set_only_when_it_changes() {
        assert_eq!(
            unit_action(ProjectUnit::Inches, ProjectUnit::Feet),
            Some(Action::SetProjectUnits(archviz_core::SetProjectUnits {
                default_unit: ProjectUnit::Feet
            }))
        );
        assert_eq!(unit_action(ProjectUnit::Feet, ProjectUnit::Feet), None);
        assert_eq!(unit_name(ProjectUnit::Feet), "feet");
        assert_eq!(unit_name(ProjectUnit::Inches), "inches");
    }

    #[test]
    fn all_blank_boxes_propose_nothing() {
        assert_eq!(
            storey_action(&storey(), &typed("", "  ", "", ""), ProjectUnit::Inches),
            Ok(None)
        );
    }

    #[test]
    fn each_box_changes_its_field_alone_and_a_typed_value_is_user_stated() -> Result<(), String> {
        let was = storey();
        let s = built(&typed("Main floor", "", "", ""))?;
        assert_eq!(
            s,
            SetStorey {
                name: "Main floor".to_string(),
                ..was.clone()
            }
        );
        let s = built(&typed("", "-6", "", ""))?;
        assert_eq!(
            s,
            SetStorey {
                elevation: sourced(-6 * IN, Source::UserStated),
                ..was.clone()
            }
        );
        let s = built(&typed("", "", "11'", ""))?;
        assert_eq!(
            s,
            SetStorey {
                floor_to_floor: sourced(11 * FT, Source::UserStated),
                ..was.clone()
            }
        );
        let s = built(&typed("", "", "", "10'-6\""))?;
        assert_eq!(
            s,
            SetStorey {
                default_ceiling_height: sourced(10 * FT + 6 * IN, Source::UserStated),
                ..was
            }
        );
        Ok(())
    }

    #[test]
    fn a_bare_number_follows_the_default_unit() -> Result<(), String> {
        let at = |unit| match storey_action(&storey(), &typed("", "", "", "9"), unit)? {
            Some(Action::SetStorey(s)) => Ok(s.default_ceiling_height.value),
            other => Err(format!("{other:?}")),
        };
        assert_eq!(at(ProjectUnit::Inches)?, Length::from_nanometers(9 * IN));
        assert_eq!(at(ProjectUnit::Feet)?, Length::from_nanometers(9 * FT));
        Ok(())
    }

    #[test]
    fn a_value_that_equals_the_stored_one_still_becomes_stated() -> Result<(), String> {
        // Typing 9'-0" for a Proposed 9'-0" is a change of source, which is
        // a change.
        let s = built(&typed("", "", "", "9'"))?;
        assert_eq!(
            s.default_ceiling_height,
            sourced(9 * FT, Source::UserStated)
        );
        Ok(())
    }

    #[test]
    fn a_bad_box_is_named_and_a_non_positive_height_is_refused() {
        let unit = ProjectUnit::Inches;
        for (boxes, label) in [
            (typed("", "x", "", ""), "elevation: "),
            (typed("", "", "x", ""), "floor-to-floor: "),
            (typed("", "", "", "x"), "default ceiling height: "),
            (typed("", "", "0", ""), "floor-to-floor: "),
            (typed("", "", "", "0"), "default ceiling height: "),
            (typed("", "", "", "-1"), "default ceiling height: "),
        ] {
            match storey_action(&storey(), &boxes, unit) {
                Err(e) => assert!(e.starts_with(label), "{boxes:?}: {e}"),
                other => panic!("{boxes:?}: {other:?}"),
            }
        }
    }
}
