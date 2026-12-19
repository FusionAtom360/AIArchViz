//! Tests of the covering solids the app's 3D view draws (T-506b; Q-137 (b)).

use super::tests::{IN, l_room, len, uid};
use super::*;
use archviz_core::*;

fn glb(doc: &Document) -> Vec<u8> {
    write_glb(doc).unwrap_or_else(|e| panic!("{e}"))
}

/// The L-room with `operator` applied to `targets`, committed.
fn with_operator(operator: &str, parameters: &[(&str, i64)], targets: Vec<Uuid>) -> Document {
    let parameters: Properties = parameters
        .iter()
        .map(|(k, v)| ((*k).to_string(), PropertyValue::Length(len(*v))))
        .collect();
    let command = Command {
        id: uid(0x70, 0),
        idempotency_key: uid(0x70, 1),
        action: Action::ApplyOperator(ApplyOperator {
            operator: operator.into(),
            version: 1,
            parameters,
            targets,
        }),
    };
    let mut history = History::new(l_room(true));
    let proposal = propose(
        &history,
        &ProposedAction::Commands {
            commands: vec![command],
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    commit(&mut history, &proposal, 1, "test").unwrap_or_else(|e| panic!("{e}"));
    history.document().clone()
}

fn wall_named(doc: &Document, label: &str) -> Uuid {
    doc.walls
        .iter()
        .find(|(_, w)| w.label.to_string() == label)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("no wall {label}"))
}

/// The box around a solid's points: (min, max).
fn bounds(solid: &Solid) -> ([i128; 3], [i128; 3]) {
    let points = solid.faces.iter().flat_map(|f| f.points.iter().copied());
    points.fold(([i128::MAX; 3], [i128::MIN; 3]), |(mut lo, mut hi), p| {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
        (lo, hi)
    })
}

/// Every baseboard strip is a box on its wall face: its along extent is the
/// covering's start to end, it stands out by the thickness away from the wall
/// (the wall's centerline is y = 0 along W-001), and it rises from the bottom
/// by the height, all exact nanometers.
#[test]
fn a_baseboard_is_a_box_standing_out_from_its_wall_face() {
    let base = l_room(true);
    let wall = wall_named(&base, "W-001");
    let doc = with_operator(
        "baseboard",
        &[("height", 6 * IN), ("thickness", IN)],
        vec![wall],
    );
    let found = covering_solids(&doc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(found.len(), doc.coverings.len());
    assert!(!found.is_empty());
    for solid in &found {
        assert_eq!(solid.kind, "covering");
        let covering = doc
            .coverings
            .get(&solid.id)
            .unwrap_or_else(|| panic!("a covering"));
        let CoveringHost::Wall {
            side,
            face,
            start,
            end,
            ..
        } = covering.host
        else {
            panic!("a wall covering");
        };
        let (lo, hi) = bounds(solid);
        let (face, thickness) = (i128::from(face.nanometers()), i128::from(IN));
        // The wall runs along +X, so its left face is the one at +Y.
        let across = if side == WallSide::Left {
            (face, face + thickness)
        } else {
            (face - thickness, face)
        };
        assert_eq!(
            (lo[0], hi[0]),
            (i128::from(start.nanometers()), i128::from(end.nanometers()))
        );
        assert_eq!((lo[1], hi[1]), across);
        let bottom = i128::from(covering.bottom.nanometers());
        assert_eq!((lo[2], hi[2]), (bottom, bottom + i128::from(6 * IN)));
    }
}

/// A floor finish is the slab's outline over the slab's top, by its thickness.
#[test]
fn a_floor_finish_covers_the_slab_top() {
    let base = l_room(true);
    let slab = *base.slabs.keys().next().unwrap_or_else(|| panic!("a slab"));
    let doc = with_operator("floor_finish", &[("thickness", IN)], vec![slab]);
    let found = covering_solids(&doc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(found.len(), 1);
    let covering = doc
        .coverings
        .values()
        .next()
        .unwrap_or_else(|| panic!("a covering"));
    let (lo, hi) = bounds(&found[0]);
    let bottom = i128::from(covering.bottom.nanometers());
    assert_eq!((lo[2], hi[2]), (bottom, bottom + i128::from(IN)));
    let outline =
        boundary_outline(&doc, &doc.slabs[&slab].boundary).unwrap_or_else(|e| panic!("{e}"));
    let xs = outline.iter().map(|p| i128::from(p.x.nanometers()));
    let ys = outline.iter().map(|p| i128::from(p.y.nanometers()));
    assert_eq!(
        (lo[0], hi[0]),
        (xs.clone().min().unwrap_or(0), xs.max().unwrap_or(0))
    );
    assert_eq!(
        (lo[1], hi[1]),
        (ys.clone().min().unwrap_or(0), ys.max().unwrap_or(0))
    );
}

/// Drawing coverings is not export: the solids, the GLB and so the Scene
/// Package are what they were without coverings (Q-137 (b)).
#[test]
fn coverings_are_not_in_the_exported_solids_or_the_glb() {
    let base = l_room(true);
    let wall = wall_named(&base, "W-001");
    let doc = with_operator("baseboard", &[], vec![wall]);
    assert!(!doc.coverings.is_empty());
    let kinds: Vec<&str> = solids(&doc)
        .unwrap_or_else(|e| panic!("{e}"))
        .iter()
        .map(|s| s.kind)
        .collect();
    assert!(!kinds.contains(&"covering"), "{kinds:?}");
    let mut plain = doc.clone();
    plain.coverings.clear();
    assert_eq!(glb(&doc), glb(&plain));
}

/// The same document gives the same solids.
#[test]
fn covering_solids_are_deterministic() {
    let base = l_room(true);
    let wall = wall_named(&base, "W-001");
    let doc = with_operator("wall_finish", &[], vec![wall]);
    assert_eq!(covering_solids(&doc), covering_solids(&doc));
}
