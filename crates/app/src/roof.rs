//! The Shed roof form's logic (T-218, spec 6.5, 7.4; DEC-5, DEC-20; Q-86
//! (8)(a); Q-90).
//!
//! With a space selected, the form proposes one CreateRoof. The footprint is
//! the space (`FromSpace`) or the space and its walls (`FromSpaces`); a
//! ledger is an existing wall face, and then core derives the slope
//! direction and cuts the footprint at the ledger face (DEC-20). Without a
//! ledger the user picks the slope direction. A typed length is UserStated;
//! a blank overhang, thickness or fascia is left to core's catalog, applied
//! with source Proposed (6.4). With a blank pitch and low edge height, core
//! applies the catalog pitch, Proposed (Q-91). "Walls follow the roof"
//! (checked by default, Q-92 (2), DEC-22) adds a SetWallTop for each new wall
//! core says bounds the space, in the same proposal; existing and demolished
//! walls keep their tops. The form computes no geometry.

use archviz_core::{
    Action, Boundary, Command, CreateRoof, Direction, Document, Function, Length, Overhang, Pitch,
    ProjectUnit, Reference, SetRoof, SetWallTop, Source, Sourced, Uuid, WallSide, WallTop,
    bounding_walls, format_length,
};

use crate::dimension::parse_value;
use crate::scene::Scene;

/// The picked ledger: an existing wall and the face of it.
pub type Ledger = (Uuid, WallSide);

/// A roof being proposed over a space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub space: Uuid,
    /// The footprint is the space and its walls (`FromSpaces`, DEC-5), not
    /// only the space (`FromSpace`).
    pub with_walls: bool,
    pub ledger: Option<Ledger>,
    /// "Walls follow the roof": the new walls bounding the space take the
    /// roof's underside as their top (DEC-22).
    pub walls_follow: bool,
    /// The way the roof slopes down; used only without a ledger.
    pub direction: Option<Direction>,
    /// Blank where not typed.
    pub high: String,
    pub low: String,
    /// `rise:run`, for example `3:12`.
    pub pitch: String,
    /// One distance for every edge.
    pub overhang: String,
    pub thickness: String,
    pub fascia: String,
}

impl Draft {
    /// A draft over `space` with every box blank and no slope direction
    /// chosen.
    pub fn new(space: Uuid) -> Draft {
        Draft {
            space,
            with_walls: true,
            ledger: None,
            walls_follow: true,
            direction: None,
            high: String::new(),
            low: String::new(),
            pitch: String::new(),
            overhang: String::new(),
            thickness: String::new(),
            fascia: String::new(),
        }
    }

    /// The CreateRoof command, `ids` being its (id, key). An error names
    /// the first box that does not parse or is missing.
    pub fn command(
        &self,
        unit: ProjectUnit,
        storey: Uuid,
        ids: (Uuid, Uuid),
    ) -> Result<Command, String> {
        let length = |label: &str, text: &str| -> Result<Option<Sourced<Length>>, String> {
            if text.trim().is_empty() {
                return Ok(None);
            }
            let v = parse_value(text, unit).map_err(|e| format!("{label}: {e}"))?;
            Ok(Some(user_stated(v)))
        };
        let positive = |label: &str, text: &str| -> Result<Option<Sourced<Length>>, String> {
            let found = length(label, text)?;
            match found {
                Some(v) if v.value.nanometers() <= 0 => {
                    Err(format!("{label}: must be more than 0"))
                }
                other => Ok(other),
            }
        };
        let high = length("high edge height", &self.high)?;
        let low = length("low edge height", &self.low)?;
        let pitch = if self.pitch.trim().is_empty() {
            None
        } else {
            Some(Sourced {
                value: parse_pitch(&self.pitch).map_err(|e| format!("pitch: {e}"))?,
                source: Source::UserStated,
            })
        };
        if high.is_none() && (low.is_none() || pitch.is_none()) {
            return Err(
                "high edge height: type it, or type both a low edge height and a pitch".to_string(),
            );
        }
        let slope_direction = match (self.ledger, self.direction) {
            (Some(_), _) => None,
            (None, Some(d)) => Some(d),
            (None, None) => {
                return Err("slope direction: choose one, or pick a ledger".to_string());
            }
        };
        let overhang = length("overhang", &self.overhang)?.map(|each| Overhang {
            pos_x: each.clone(),
            neg_x: each.clone(),
            pos_y: each.clone(),
            neg_y: each,
        });
        let footprint = if self.with_walls {
            Boundary::FromSpaces {
                spaces: vec![self.space],
            }
        } else {
            Boundary::FromSpace { space: self.space }
        };
        let action = Action::CreateRoof(CreateRoof {
            storey,
            footprint,
            slope_direction,
            high_edge_height: high,
            low_edge_height: low,
            pitch,
            ledger: self.ledger.map(|(wall, side)| Reference::WallFace {
                wall,
                side,
                boundary: 0,
            }),
            overhang,
            thickness: positive("thickness", &self.thickness)?,
            fascia_depth: positive("fascia depth", &self.fascia)?,
            material_slots: std::collections::BTreeMap::new(),
        });
        Ok(Command {
            id: ids.0,
            idempotency_key: ids.1,
            action,
        })
    }
}

/// The SetWallTop that makes each new wall bounding `space` follow the
/// roof the command `roof_command` creates, sorted by wall id. Empty when
/// the box is unchecked. The roof's id is the one core derives from the
/// command's key (`Uuid::derive(key, "command", "0")`).
pub fn follow_actions(
    doc: &Document,
    draft: &Draft,
    roof_command: &Command,
) -> Result<Vec<Action>, String> {
    if !draft.walls_follow {
        return Ok(Vec::new());
    }
    let roof = Uuid::derive(roof_command.idempotency_key, "command", "0");
    let walls = bounding_walls(doc, &[draft.space]).map_err(|e| format!("walls: {e}"))?;
    Ok(walls
        .into_iter()
        .filter(|w| {
            doc.walls
                .get(w)
                .is_some_and(|w| w.function == Function::New)
        })
        .map(|wall| {
            Action::SetWallTop(SetWallTop {
                wall,
                top: WallTop::Roof { roof },
            })
        })
        .collect())
}

/// The boxes of a selected roof's edit rows, in the order they are shown.
pub const EDIT_BOXES: [&str; 6] = [
    "high edge height",
    "low edge height",
    "pitch",
    "overhang",
    "thickness",
    "fascia depth",
];

/// SetRoof for what is typed on roof `roof`: high edge, low edge, pitch
/// (`rise:run`), overhang for every edge, thickness and fascia depth. A
/// blank box leaves that field as it is; None when all are blank, an error
/// naming the first box that does not parse. A thickness of zero or less is
/// left for core to refuse, so the error shown is core's (T-230, DEC-23).
pub fn roof_action(
    roof: Uuid,
    typed: &[String; 6],
    unit: ProjectUnit,
) -> Result<Option<Action>, String> {
    let length = |at: usize| -> Result<Option<Length>, String> {
        let text = &typed[at];
        if text.trim().is_empty() {
            return Ok(None);
        }
        parse_value(text, unit)
            .map(Some)
            .map_err(|e| format!("{}: {e}", EDIT_BOXES[at]))
    };
    let pitch = if typed[2].trim().is_empty() {
        None
    } else {
        Some(parse_pitch(&typed[2]).map_err(|e| format!("pitch: {e}"))?)
    };
    let edit = SetRoof {
        roof,
        high_edge_height: length(0)?,
        low_edge_height: length(1)?,
        pitch,
        overhang: length(3)?,
        thickness: length(4)?,
        fascia_depth: length(5)?,
        material_slots: None,
    };
    let blank = edit.high_edge_height.is_none()
        && edit.low_edge_height.is_none()
        && edit.pitch.is_none()
        && edit.overhang.is_none()
        && edit.thickness.is_none()
        && edit.fascia_depth.is_none();
    Ok((!blank).then_some(Action::SetRoof(edit)))
}

fn user_stated<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

/// `rise:run` with whole numbers and a run above zero.
pub fn parse_pitch(text: &str) -> Result<Pitch, String> {
    let bad = || "type rise:run, for example 3:12".to_string();
    let (rise, run) = text.trim().split_once(':').ok_or_else(bad)?;
    let rise: u32 = rise.trim().parse().map_err(|_| bad())?;
    let run: u32 = run.trim().parse().map_err(|_| bad())?;
    if run == 0 {
        return Err("the run must be more than 0".to_string());
    }
    Ok(Pitch { rise, run })
}

/// The faces an existing wall offers as a ledger, with a description naming
/// the wall, the side and the coordinate of the face, in label order.
pub fn ledger_faces(doc: &Document, scene: &Scene) -> Vec<(Ledger, String)> {
    let mut walls: Vec<_> = scene
        .walls
        .iter()
        .filter(|w| {
            doc.walls
                .get(&w.id)
                .is_some_and(|d| d.function == Function::Existing)
        })
        .collect();
    walls.sort_by(|a, b| (&a.label, a.id).cmp(&(&b.label, b.id)));
    let mut out = Vec::new();
    for w in walls {
        let axis = match w.across {
            archviz_core::Axis::X => "x",
            archviz_core::Axis::Y => "y",
        };
        for (side, name, at) in [
            (WallSide::Left, "left", w.left),
            (WallSide::Right, "right", w.right),
        ] {
            out.push((
                (w.id, side),
                format!(
                    "{} {name} face ({axis} = {})",
                    w.label,
                    format_length(Length::from_nanometers(at))
                ),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const IN: i64 = 25_400_000;
    const FT: i64 = 12 * IN;

    fn ids() -> (Uuid, Uuid) {
        (Uuid::from_bytes([1; 16]), Uuid::from_bytes([2; 16]))
    }

    fn boxes(typed: [&str; 6]) -> [String; 6] {
        typed.map(str::to_string)
    }

    #[test]
    fn blank_boxes_leave_fields_unchanged_and_all_blank_proposes_nothing() {
        let id = Uuid::from_bytes([9; 16]);
        let unit = ProjectUnit::Inches;
        assert_eq!(
            roof_action(id, &boxes(["", " ", "", "", "", ""]), unit),
            Ok(None)
        );
        let Ok(Some(Action::SetRoof(r))) =
            roof_action(id, &boxes(["", "", " 4 : 12 ", "6", "", "0"]), unit)
        else {
            panic!("a roof edit");
        };
        assert_eq!(r.roof, id);
        assert_eq!(r.pitch, Some(Pitch { rise: 4, run: 12 }));
        assert_eq!(r.overhang, Some(Length::from_nanometers(6 * IN)));
        // Zero is left for core to refuse, so the error shown is core's.
        assert_eq!(r.fascia_depth, Some(Length::from_nanometers(0)));
        assert!(r.high_edge_height.is_none() && r.low_edge_height.is_none());
        assert!(r.thickness.is_none());
    }

    #[test]
    fn a_bad_roof_edit_box_names_itself() {
        let id = Uuid::from_bytes([9; 16]);
        let unit = ProjectUnit::Inches;
        for (at, label) in [(0, "high edge height"), (3, "overhang"), (4, "thickness")] {
            let mut typed = boxes(["", "", "", "", "", ""]);
            typed[at] = "wide".to_string();
            let Err(e) = roof_action(id, &typed, unit) else {
                panic!("{label} should not parse");
            };
            assert!(e.starts_with(label), "{e}");
        }
        let Err(e) = roof_action(id, &boxes(["", "", "3:0", "", "", ""]), unit) else {
            panic!("a pitch with no run");
        };
        assert!(e.starts_with("pitch:"), "{e}");
    }

    fn command(d: &Draft) -> Result<CreateRoof, String> {
        let storey = Uuid::from_bytes([4; 16]);
        match d.command(ProjectUnit::Inches, storey, ids())? {
            Command {
                action: Action::CreateRoof(r),
                ..
            } => Ok(r),
            other => Err(format!("{other:?}")),
        }
    }

    fn ledgered() -> Draft {
        let mut d = Draft::new(Uuid::from_bytes([9; 16]));
        d.ledger = Some((Uuid::from_bytes([7; 16]), WallSide::Right));
        d.high = "9'".to_string();
        d.low = "8'".to_string();
        d
    }

    #[test]
    fn a_ledger_roof_names_the_face_and_leaves_the_direction_to_core() {
        let mut d = ledgered();
        d.direction = Some(Direction::NegY);
        let r = command(&d).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            r.footprint,
            Boundary::FromSpaces {
                spaces: vec![d.space]
            }
        );
        assert_eq!(r.slope_direction, None, "a ledger derives it");
        assert_eq!(
            r.ledger,
            Some(Reference::WallFace {
                wall: Uuid::from_bytes([7; 16]),
                side: WallSide::Right,
                boundary: 0
            })
        );
        assert_eq!(
            r.high_edge_height,
            Some(user_stated(Length::from_nanometers(9 * FT)))
        );
        assert_eq!(
            r.low_edge_height,
            Some(user_stated(Length::from_nanometers(8 * FT)))
        );
        assert_eq!(r.pitch, None);
        // Blank: core's catalog fills them, Proposed.
        assert_eq!(
            (r.overhang, r.thickness, r.fascia_depth),
            (None, None, None)
        );
        d.with_walls = false;
        let r = command(&d).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(r.footprint, Boundary::FromSpace { space: d.space });
    }

    #[test]
    fn without_a_ledger_the_direction_is_chosen_not_guessed() {
        let mut d = ledgered();
        d.ledger = None;
        assert!(command(&d).is_err_and(|e| e.starts_with("slope direction: ")));
        d.direction = Some(Direction::PosX);
        let r = command(&d).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((r.slope_direction, r.ledger), (Some(Direction::PosX), None));
    }

    #[test]
    fn a_high_edge_is_needed_unless_a_low_edge_and_a_pitch_give_it() {
        let mut d = ledgered();
        d.high.clear();
        assert!(command(&d).is_err_and(|e| e.starts_with("high edge height: ")));
        d.pitch = "3:12".to_string();
        let r = command(&d).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(r.high_edge_height, None);
        assert_eq!(r.pitch, Some(user_stated(Pitch { rise: 3, run: 12 })));
        d.low.clear();
        assert!(command(&d).is_err());
    }

    #[test]
    fn a_blank_pitch_and_low_edge_are_left_to_core_s_catalog() {
        let mut d = ledgered();
        d.low.clear();
        let r = command(&d).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((r.low_edge_height, r.pitch), (None, None));
    }

    #[test]
    fn typed_overhang_thickness_and_fascia_are_user_stated() {
        let mut d = ledgered();
        d.overhang = "12".to_string();
        d.thickness = "5 1/2".to_string();
        d.fascia = "6".to_string();
        let r = command(&d).unwrap_or_else(|e| panic!("{e}"));
        let each = user_stated(Length::from_nanometers(12 * IN));
        assert_eq!(
            r.overhang,
            Some(Overhang {
                pos_x: each.clone(),
                neg_x: each.clone(),
                pos_y: each.clone(),
                neg_y: each
            })
        );
        assert_eq!(
            r.thickness,
            Some(user_stated(Length::from_nanometers(11 * IN / 2)))
        );
        assert_eq!(
            r.fascia_depth,
            Some(user_stated(Length::from_nanometers(6 * IN)))
        );
    }

    #[test]
    fn a_bad_box_names_itself() {
        for (field, prefix) in [
            ("high", "high edge height: "),
            ("low", "low edge height: "),
            ("pitch", "pitch: "),
            ("overhang", "overhang: "),
            ("thickness", "thickness: "),
            ("fascia", "fascia depth: "),
        ] {
            let mut d = ledgered();
            let bad = "x".to_string();
            match field {
                "high" => d.high = bad,
                "low" => d.low = bad,
                "pitch" => d.pitch = bad,
                "overhang" => d.overhang = bad,
                "thickness" => d.thickness = bad,
                _ => d.fascia = bad,
            }
            let e = command(&d);
            assert!(
                e.as_ref().is_err_and(|e| e.starts_with(prefix)),
                "{field}: {e:?}"
            );
        }
        let mut d = ledgered();
        d.thickness = "0".to_string();
        assert!(command(&d).is_err_and(|e| e.starts_with("thickness: ")));
        d.thickness = "-1".to_string();
        assert!(command(&d).is_err());
    }

    #[test]
    fn a_pitch_is_whole_rise_over_a_run_above_zero() {
        assert_eq!(parse_pitch(" 3 : 12 "), Ok(Pitch { rise: 3, run: 12 }));
        assert_eq!(parse_pitch("0:12"), Ok(Pitch { rise: 0, run: 12 }));
        for bad in [
            "", "3", "3/12", "3:", ":12", "a:b", "3:0", "-3:12", "3:12:1", "1.5:12",
        ] {
            assert!(parse_pitch(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn only_existing_walls_offer_faces_and_each_names_its_coordinate() {
        let (_, doc) = crate::scene::tests::shop("roof-faces");
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let faces = ledger_faces(&doc, &scene);
        let existing = doc
            .walls
            .values()
            .filter(|w| w.function == Function::Existing)
            .count();
        assert_eq!(faces.len(), 2 * existing);
        for ((wall, _), _) in &faces {
            assert_eq!(doc.walls[wall].function, Function::Existing);
        }
        let w5 = scene
            .walls
            .iter()
            .find(|w| w.label == "W-005")
            .unwrap_or_else(|| panic!("W-005"));
        let right = faces
            .iter()
            .find(|((id, side), _)| *id == w5.id && *side == WallSide::Right)
            .map(|(_, text)| text.as_str());
        assert_eq!(right, Some("W-005 right face (x = 18'-0\")"));
    }
}
