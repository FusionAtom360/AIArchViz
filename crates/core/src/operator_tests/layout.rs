//! T-624: where a version 2 light grid puts its lights (Q-501, DEC-441).
//! As many lights as fit at the spacing, their fixtures clear of the walls;
//! the distance to the walls plays no other part.

use proptest::prelude::*;

use super::*;
use crate::create::CreateElementType;
use crate::defaults::fixtures::CAN_TRIM_EXTRA;
use crate::document::Authority;
use crate::fixture_model::Fixture;
use crate::items::footprint;

const SIXTEENTH: i64 = IN / 16;

/// `room_doc` with the room's boundary at `corners` (inches) and a type for
/// a can of `aperture` nanometers.
fn can_room(
    corners: &[(i64, i64)],
    aperture: i64,
) -> Result<(Document, Uuid, Uuid), Box<dyn Error>> {
    let (mut doc, _, space, _, _) = room_doc()?;
    let room = doc.spaces.get_mut(&space).ok_or("no space")?;
    room.boundary = corners
        .iter()
        .map(|&(x, y)| Point { x: l(x), y: l(y) })
        .collect();
    let t = Fixture::can_light(l(aperture))?.element_type("Can", Authority::ProposedDefault)?;
    let c = cmd(
        1,
        Action::CreateElementType(CreateElementType {
            name: t.name,
            declared_dimensions: t.declared_dimensions,
            fidelity: Some(t.fidelity),
            properties: t.properties,
            source: t.source,
            license: t.license,
        }),
    );
    let can = feature_id(&c);
    Ok((apply(&doc, &c)?, space, can))
}

fn rect(w: i64, h: i64) -> [(i64, i64); 4] {
    [(0, 0), (w, 0), (w, h), (0, h)]
}

fn command(version: u32, space: Uuid, can: Uuid, spacing: i64) -> Command {
    let spacing = PropertyValue::Length(l(spacing));
    cmd(
        2,
        Action::ApplyOperator(ApplyOperator {
            operator: "ceiling_light_grid".into(),
            version,
            parameters: params(&[
                ("fixture", text(&can.to_string())),
                ("spacing_x", spacing.clone()),
                ("spacing_y", spacing),
            ]),
            targets: vec![space],
        }),
    )
}

/// The light centers, sorted, in nanometers.
fn centers(doc: &Document, c: &Command) -> Result<Vec<(i64, i64)>, Box<dyn Error>> {
    let f = doc.features.get(&feature_id(c)).ok_or("no feature")?;
    let mut out = Vec::new();
    for id in &f.children {
        let o = doc.occurrences.get(id).ok_or("no light")?;
        out.push((o.center.x.nanometers(), o.center.y.nanometers()));
    }
    out.sort_unstable();
    Ok(out)
}

/// The distinct X and Y positions, in inches.
fn axes(at: &[(i64, i64)]) -> (Vec<i64>, Vec<i64>) {
    let of = |v: BTreeSet<i64>| v.into_iter().map(|v| v / IN).collect();
    (
        of(at.iter().map(|p| p.0).collect()),
        of(at.iter().map(|p| p.1).collect()),
    )
}

fn grid(
    version: u32,
    corners: &[(i64, i64)],
    aperture: i64,
    spacing: i64,
) -> Result<Vec<(i64, i64)>, Box<dyn Error>> {
    let (doc, space, can) = can_room(corners, aperture)?;
    let c = command(version, space, can, spacing);
    let after = apply(&doc, &c)?;
    centers(&after, &c)
}

/// The example of Q-501: a 12 ft by 14 ft room, 6 in cans at 4 ft.
#[test]
fn as_many_lights_as_fit_and_the_spacing_is_kept() -> Res {
    let at = grid(2, &rect(144 * IN, 168 * IN), 6 * IN, 48 * IN)?;
    assert_eq!(axes(&at), (vec![24, 72, 120], vec![12, 60, 108, 156]));
    assert_eq!(at.len(), 12);
    // 9 ft: a third light, 6 in from each wall.
    let at = grid(2, &rect(108 * IN, 108 * IN), 6 * IN, 48 * IN)?;
    assert_eq!(axes(&at).0, vec![6, 54, 102]);
    Ok(())
}

/// The trim of a 6 in can, what must stay clear of the walls.
fn trim() -> i64 {
    6 * IN + CAN_TRIM_EXTRA.nanometers()
}

/// The last light that fits touches the wall; a sixteenth less drops it.
#[test]
fn a_fixture_may_touch_the_wall_and_never_cross_it() -> Res {
    let spacing = 48 * IN;
    let width = 2 * spacing + trim();
    let touching = grid(2, &rect(width, 60 * IN), 6 * IN, spacing)?;
    let xs: BTreeSet<i64> = touching.iter().map(|p| p.0).collect();
    let first = trim() / 2;
    assert_eq!(
        xs.into_iter().collect::<Vec<_>>(),
        vec![first, first + spacing, first + 2 * spacing]
    );
    let narrower = grid(2, &rect(width - SIXTEENTH, 60 * IN), 6 * IN, spacing)?;
    assert_eq!(axes(&narrower).0.len(), 2);
    Ok(())
}

/// A room narrower than the fixture still gets one, in its middle.
#[test]
fn a_room_too_narrow_for_the_fixture_gets_one_light_in_the_middle() -> Res {
    let at = grid(2, &rect(4 * IN, 4 * IN), 6 * IN, 48 * IN)?;
    assert_eq!(at, vec![(2 * IN, 2 * IN)]);
    Ok(())
}

/// In an L-shaped room a light whose fixture would cross the inner walls of
/// the notch is left out.
#[test]
fn a_light_that_would_cross_a_notch_wall_is_left_out() -> Res {
    // 10 ft square with the part above y = 5 ft, right of x = 5 ft, cut out.
    let corners = [
        (0, 0),
        (120 * IN, 0),
        (120 * IN, 60 * IN),
        (60 * IN, 60 * IN),
        (60 * IN, 120 * IN),
        (0, 120 * IN),
    ];
    // Positions along each side: 12, 60, 108. (60, 108) stands on the
    // notch's wall.
    let at = grid(2, &corners, 6 * IN, 48 * IN)?;
    let want: Vec<(i64, i64)> = [(12, 12), (12, 60), (12, 108), (60, 12), (108, 12)]
        .iter()
        .map(|&(x, y)| (x * IN, y * IN))
        .collect();
    assert_eq!(at, want);
    Ok(())
}

/// A stored version 1 grid keeps the rule it was made with; a new one is
/// made at version 2.
#[test]
fn a_version_1_grid_keeps_its_positions_and_cannot_be_proposed() -> Res {
    let (doc, space, can) = can_room(&rect(144 * IN, 168 * IN), 6 * IN)?;
    let c = command(1, space, can, 48 * IN);
    let after = apply(&doc, &c)?;
    assert_eq!(
        axes(&centers(&after, &c)?),
        (vec![24, 72, 120], vec![36, 84, 132])
    );
    // The same after its features are derived again, as on a replayed log.
    assert_eq!(derive(after.clone())?.document, after);
    let history = History::new(derive(doc)?.document);
    let old = ProposedAction::Commands {
        commands: vec![command(1, space, can, 48 * IN)],
    };
    let why = propose(&history, &old)
        .err()
        .ok_or("version 1 was proposed")?
        .to_string();
    assert!(why.contains("version 2"), "{why}");
    Ok(())
}

proptest! {
    #[test]
    fn every_fixture_is_clear_of_the_walls_and_the_spacing_is_exact(
        width in 16i64..800,
        height in 16i64..800,
        step in 1i64..200,
        aperture in 4i64..7,
    ) {
        let (width, height) = (width * IN + SIXTEENTH, height * IN);
        let (spacing, aperture) = (step * 6 * IN / 8 + 6 * IN, aperture * IN);
        let spacing = spacing / SIXTEENTH * SIXTEENTH;
        let fail = |e: Box<dyn Error>| TestCaseError::fail(e.to_string());
        let (doc, space, can) = can_room(&rect(width, height), aperture).map_err(fail)?;
        let c = command(2, space, can, spacing);
        let Ok(after) = apply(&doc, &c) else {
            return Ok(());
        };
        let at = centers(&after, &c).map_err(fail)?;
        for (side, values) in [
            (width, at.iter().map(|p| p.0).collect::<BTreeSet<_>>()),
            (height, at.iter().map(|p| p.1).collect()),
        ] {
            let values: Vec<i64> = values.into_iter().collect();
            prop_assert!(values.windows(2).all(|w| w[1] - w[0] == spacing));
            prop_assert!(values.iter().all(|v| v % SIXTEENTH == 0));
            // One more would not fit.
            let trim = aperture + CAN_TRIM_EXTRA.nanometers();
            prop_assert!(values.len() as i64 * spacing + trim > side - 2 * SIXTEENTH);
        }
        for id in &after.features.values().next().map(|f| f.children.clone()).unwrap_or_default() {
            let f = footprint(&after, *id).map_err(|e| TestCaseError::fail(e.to_string()))?;
            prop_assert!(f.min.x.nanometers() >= 0 && f.max.x.nanometers() <= width);
            prop_assert!(f.min.y.nanometers() >= 0 && f.max.y.nanometers() <= height);
        }
    }
}
