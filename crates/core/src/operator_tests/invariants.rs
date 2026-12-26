//! Invariants of the baseboard runs.

use proptest::prelude::*;

use super::*;

/// A door of `width` in from `at` on W-001 (all inches), a baseboard of
/// `height` inches; the runs on its left face.
fn runs(at: i64, width: i64, height: i64) -> Result<(Vec<(i64, i64)>, String), String> {
    let (mut doc, [a, _, _]) = chain_doc().map_err(|e| e.to_string())?;
    doc.openings.insert(
        uid(10, 2),
        Opening {
            kind: OpeningKind::Door,
            host: a,
            reference: Reference::Node { node: uid(1, 2) },
            anchor: OpeningEdge::Start,
            offset: Sourced {
                value: l(at * IN),
                source: Source::UserStated,
            },
            start: l(at * IN),
            width: Sourced {
                value: l(width * IN),
                source: Source::UserStated,
            },
            height: Sourced {
                value: l(80 * IN),
                source: Source::UserStated,
            },
            sill: Sourced {
                value: l(0),
                source: Source::UserStated,
            },
            centered: false,
            style: None,
            material: None,
        },
    );
    let doc = derive(doc).map_err(|e| e.to_string())?.document;
    let c = cmd(
        1,
        apply_op("baseboard", params(&[("height", length(height))]), &[a]),
    );
    let applied = apply(&doc, &c).map_err(|e| e.to_string())?;
    let once = derive(applied).map_err(|e| e.to_string())?.document;
    let twice = derive(once.clone()).map_err(|e| e.to_string())?.document;
    let bytes = to_canonical_json(&once).map_err(|e| e.to_string())?;
    if bytes != to_canonical_json(&twice).map_err(|e| e.to_string())? {
        return Err("regenerating twice changed the document".into());
    }
    let mut out = Vec::new();
    for n in 0.. {
        let id = Uuid::derive(a, "baseboard", &format!("left:{n}"));
        let Some(c) = once.coverings.get(&id) else {
            break;
        };
        if let CoveringHost::Wall { start, end, .. } = c.host {
            out.push((start.nanometers(), end.nanometers()));
        }
    }
    Ok((out, bytes))
}

proptest! {
    /// Runs are in order, disjoint, inside the face, and cover exactly
    /// the face less the door.
    #[test]
    fn runs_are_the_face_less_the_door(at in 8i64..40, width in 1i64..40, height in 1i64..12) {
        let (out, _) = runs(at, width, height).map_err(TestCaseError::fail)?;
        let face = 96 * IN;
        let mut covered = 0;
        let mut last = 0;
        for (s, e) in &out {
            prop_assert!(s < e && *s >= last && *e <= face);
            last = *e;
            covered += e - s;
        }
        let door_end = ((at + width) * IN).min(face);
        prop_assert_eq!(covered, face - (door_end - at * IN));
    }
}
