use super::*;
use crate::document::*;
use crate::items::tests::{IN, STOREY, base, len, uid};
use crate::proposal::derive;

const FT: i64 = 12 * IN;

fn user<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

fn proposed(nm: i64) -> Sourced<Length> {
    Sourced {
        value: len(nm),
        source: Source::Proposed,
    }
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Boundary {
    let p = |x, y| Point {
        x: len(x),
        y: len(y),
    };
    Boundary::Explicit {
        points: vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)],
    }
}

const ROOF: Uuid = Uuid::from_bytes([15; 16]);

fn put_roof(
    doc: &mut Document,
    footprint: Boundary,
    slope: Direction,
    ledger: Option<Reference>,
    pitch: Option<(u32, u32)>,
    low: Option<Sourced<Length>>,
) {
    doc.roofs.insert(
        ROOF,
        Roof {
            storey: STOREY,
            footprint,
            slope_direction: user(slope),
            high_edge_height: user(len(10 * FT)),
            low_edge_height: low,
            pitch: pitch.map(|(rise, run)| user(Pitch { rise, run })),
            ledger,
            overhang: Overhang {
                pos_x: proposed(12 * IN),
                neg_x: proposed(12 * IN),
                pos_y: proposed(12 * IN),
                neg_y: proposed(12 * IN),
            },
            thickness: proposed(8 * IN),
            fascia_depth: proposed(6 * IN),
            material_slots: Default::default(),
        },
    );
}

fn low(doc: &Document) -> Option<Sourced<Length>> {
    doc.roofs.get(&ROOF).and_then(|r| r.low_edge_height.clone())
}

/// Done when: a 3:12 pitch over a 12 ft run gives exactly a 3 ft rise.
#[test]
fn a_3_in_12_pitch_over_12_ft_rises_3_ft() -> Result<(), RoofProblem> {
    let mut doc = base();
    // Slopes down toward +X across x = 0 to 12 ft.
    put_roof(
        &mut doc,
        rect(0, 0, 12 * FT, 20 * FT),
        Direction::PosX,
        None,
        Some((3, 12)),
        None,
    );
    let g = roof_geometry(&doc, ROOF)?;
    assert_eq!(
        (g.high_edge, g.low_edge, g.run),
        (len(0), len(12 * FT), len(12 * FT))
    );
    assert_eq!(g.low_height, Some(len(7 * FT)));
    assert_eq!(
        g.high_height.nanometers() - len(7 * FT).nanometers(),
        3 * FT
    );
    derive_roofs(&mut doc);
    assert_eq!(
        low(&doc),
        Some(Sourced {
            value: len(7 * FT),
            source: Source::Derived
        })
    );
    Ok(())
}

#[test]
fn inexact_rises_round_half_to_even() -> Result<(), RoofProblem> {
    // 1:3 over 10 in: 3 1/3 in = 84,666,666.67 nm, rounded to 84,666,667.
    let mut doc = base();
    put_roof(
        &mut doc,
        rect(0, 0, 10 * IN, 20 * FT),
        Direction::NegX,
        None,
        Some((1, 3)),
        None,
    );
    let g = roof_geometry(&doc, ROOF)?;
    assert_eq!((g.high_edge, g.low_edge), (len(10 * IN), len(0)));
    assert_eq!(g.low_height, Some(len(10 * FT - 84_666_667)));
    Ok(())
}

/// Done when: the ledger case derives its direction.
#[test]
fn a_ledger_derives_the_slope_direction() -> Result<(), RoofProblem> {
    let mut doc = base();
    if let Some(w) = doc.walls.get_mut(&uid(2, 1)) {
        w.function = Function::Existing;
    }
    // The +X wall's left face is at y = 2 in and faces +Y: a lean-to off it.
    let ledger = Reference::WallFace {
        wall: uid(2, 1),
        side: WallSide::Left,
        boundary: 0,
    };
    put_roof(
        &mut doc,
        rect(0, 2 * IN, 20 * FT, 2 * IN + 12 * FT),
        Direction::NegX,
        Some(ledger),
        Some((3, 12)),
        None,
    );
    let g = roof_geometry(&doc, ROOF)?;
    assert_eq!(g.slope_direction, Direction::PosY);
    assert_eq!((g.high_edge, g.run), (len(2 * IN), len(12 * FT)));
    assert_eq!(g.low_height, Some(len(7 * FT)));
    derive_roofs(&mut doc);
    let slope = doc.roofs.get(&ROOF).map(|r| r.slope_direction.clone());
    assert_eq!(
        slope,
        Some(Sourced {
            value: Direction::PosY,
            source: Source::Derived
        })
    );
    // The right face of the same wall faces -Y.
    let mut doc2 = doc.clone();
    if let Some(r) = doc2.roofs.get_mut(&ROOF) {
        r.ledger = Some(Reference::WallFace {
            wall: uid(2, 1),
            side: WallSide::Right,
            boundary: 0,
        });
        r.footprint = rect(0, -2 * IN - 12 * FT, 20 * FT, -2 * IN);
    }
    assert_eq!(
        roof_geometry(&doc2, ROOF).map(|g| g.slope_direction),
        Ok(Direction::NegY)
    );
    Ok(())
}

#[test]
fn a_ledger_must_be_on_an_existing_wall() {
    let mut doc = base();
    let ledger = Reference::WallFace {
        wall: uid(2, 1),
        side: WallSide::Left,
        boundary: 0,
    };
    put_roof(
        &mut doc,
        rect(0, 2 * IN, 20 * FT, 2 * IN + 12 * FT),
        Direction::PosY,
        Some(ledger),
        Some((3, 12)),
        None,
    );
    assert_eq!(
        roof_geometry(&doc, ROOF),
        Err(RoofProblem::LedgerNotExistingWallFace)
    );
    let violations = derive(doc).map(|d| d.violations).unwrap_or_default();
    assert_eq!(
        violations.iter().map(|v| v.key.kind).collect::<Vec<_>>(),
        vec![ViolationKind::RoofDefinition]
    );
}

#[test]
fn a_stated_low_edge_must_match_the_pitch() {
    let mut doc = base();
    put_roof(
        &mut doc,
        rect(0, 0, 12 * FT, 20 * FT),
        Direction::PosX,
        None,
        Some((3, 12)),
        Some(user(len(8 * FT))),
    );
    assert_eq!(
        roof_geometry(&doc, ROOF),
        Err(RoofProblem::PitchDisagrees {
            stated: len(8 * FT),
            derived: len(7 * FT)
        })
    );
    // Without a pitch, a stated low edge is simply used.
    let mut doc = base();
    put_roof(
        &mut doc,
        rect(0, 0, 12 * FT, 20 * FT),
        Direction::PosX,
        None,
        None,
        Some(user(len(8 * FT))),
    );
    assert_eq!(
        roof_geometry(&doc, ROOF).map(|g| g.low_height),
        Ok(Some(len(8 * FT)))
    );
}

/// Done when: a missing pitch or low edge appears in required_parameters().
#[test]
fn a_missing_pitch_or_low_edge_is_required() -> Result<(), String> {
    let mut doc = base();
    put_roof(
        &mut doc,
        rect(0, 0, 12 * FT, 20 * FT),
        Direction::PosX,
        None,
        None,
        None,
    );
    let r = crate::params::required_parameters(&doc).map_err(|e| e.to_string())?;
    let missing: Vec<_> = r
        .iter()
        .filter(|p| p.reason == crate::params::Reason::Missing)
        .collect();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].collection, "roofs");
    assert_eq!(missing[0].field, "/pitch");
    assert_eq!(
        missing[0].alternatives,
        vec!["/low_edge_height".to_string()]
    );
    assert_eq!(missing[0].unit, crate::params::Unit::Pitch);
    assert_eq!(missing[0].proposed, None);
    assert!(crate::params::is_provisional(&doc));
    // Supplying the low edge clears it.
    if let Some(roof) = doc.roofs.get_mut(&ROOF) {
        roof.low_edge_height = Some(user(len(8 * FT)));
    }
    let r = crate::params::required_parameters(&doc).map_err(|e| e.to_string())?;
    assert!(r.iter().all(|p| p.reason != crate::params::Reason::Missing));
    Ok(())
}

fn ledger_roof(doc: &mut Document) {
    if let Some(w) = doc.walls.get_mut(&uid(2, 1)) {
        w.function = Function::Existing;
    }
    // A lean-to off the +X wall's left face at y = 2 in, sloping to +Y.
    put_roof(
        doc,
        rect(0, 2 * IN, 20 * FT, 2 * IN + 12 * FT),
        Direction::NegX,
        Some(Reference::WallFace {
            wall: uid(2, 1),
            side: WallSide::Left,
            boundary: 0,
        }),
        Some((3, 12)),
        None,
    );
}

fn pt(x: i64, y: i64) -> Point {
    Point {
        x: len(x),
        y: len(y),
    }
}

/// Q-68: overhangs grow every edge but the ledger edge, which stays at
/// the ledger face; derive_roofs records that overhang as a derived 0.
#[test]
fn a_ledger_edge_takes_no_overhang() -> Result<(), RoofProblem> {
    let mut doc = base();
    ledger_roof(&mut doc);
    assert_eq!(
        roof_outline(&doc, ROOF)?,
        vec![
            pt(-12 * IN, 2 * IN),
            pt(20 * FT + 12 * IN, 2 * IN),
            pt(20 * FT + 12 * IN, 2 * IN + 13 * FT),
            pt(-12 * IN, 2 * IN + 13 * FT),
        ]
    );
    derive_roofs(&mut doc);
    let o = doc.roofs.get(&ROOF).map(|r| r.overhang.clone());
    assert_eq!(
        o.map(|o| (o.neg_y, o.pos_y.source)),
        Some((
            Sourced {
                value: len(0),
                source: Source::Derived
            },
            Source::Proposed
        ))
    );
    // Without a ledger, all four edges grow.
    let mut free = base();
    put_roof(
        &mut free,
        rect(0, 0, 12 * FT, 20 * FT),
        Direction::PosX,
        None,
        Some((3, 12)),
        None,
    );
    assert_eq!(
        roof_outline(&free, ROOF)?,
        vec![
            pt(-12 * IN, -12 * IN),
            pt(13 * FT, -12 * IN),
            pt(13 * FT, 21 * FT),
            pt(-12 * IN, 21 * FT),
        ]
    );
    Ok(())
}

/// DEC-20: a footprint that reaches behind the ledger face, as a
/// FromSpaces outline does through the ledger wall, is cut at the face.
#[test]
fn a_footprint_behind_the_ledger_is_cut_at_the_ledger_face() -> Result<(), RoofProblem> {
    let mut doc = base();
    ledger_roof(&mut doc);
    let at_face = roof_outline(&doc, ROOF)?;
    let g = roof_geometry(&doc, ROOF)?;
    // The same roof with its footprint starting 4 in behind the face.
    if let Some(r) = doc.roofs.get_mut(&ROOF) {
        r.footprint = rect(0, -2 * IN, 20 * FT, 2 * IN + 12 * FT);
    }
    assert_eq!(roof_outline(&doc, ROOF)?, at_face);
    assert_eq!(roof_geometry(&doc, ROOF)?, g);
    // A footprint wholly in front of the face is not moved.
    if let Some(r) = doc.roofs.get_mut(&ROOF) {
        r.footprint = rect(0, 6 * IN, 20 * FT, 2 * IN + 12 * FT);
    }
    assert_eq!(roof_outline(&doc, ROOF)?[0], pt(-12 * IN, 6 * IN));
    Ok(())
}

/// 6.5, Q-68: with a pitch and a stated low edge, the high edge is
/// derived when it is not given.
#[test]
fn the_high_edge_derives_from_the_low_edge_and_pitch() -> Result<(), RoofProblem> {
    let mut doc = base();
    put_roof(
        &mut doc,
        rect(0, 0, 12 * FT, 20 * FT),
        Direction::PosX,
        None,
        Some((3, 12)),
        Some(user(len(7 * FT))),
    );
    if let Some(r) = doc.roofs.get_mut(&ROOF) {
        r.high_edge_height = Sourced {
            value: len(0),
            source: Source::Derived,
        };
    }
    let g = roof_geometry(&doc, ROOF)?;
    assert_eq!(
        (g.high_height, g.low_height),
        (len(10 * FT), Some(len(7 * FT)))
    );
    derive_roofs(&mut doc);
    let r = doc.roofs.get(&ROOF).cloned();
    assert_eq!(
        r.map(|r| (r.high_edge_height, r.low_edge_height)),
        Some((
            Sourced {
                value: len(10 * FT),
                source: Source::Derived
            },
            Some(user(len(7 * FT)))
        ))
    );
    Ok(())
}

/// DEC-6: the underside at s is high - (s - high_edge) x rise / run,
/// rounded half to even, beyond the footprint too.
#[test]
fn the_underside_rounds_half_to_even() {
    let g = RoofGeometry {
        slope_direction: Direction::PosX,
        high_edge: len(0),
        low_edge: len(4),
        run: len(4),
        high_height: len(10),
        low_height: Some(len(9)),
    };
    let at = |s: i64| g.underside(len(s));
    assert_eq!(at(0), Ok(len(10)));
    assert_eq!(at(2), Ok(len(10)), "0.5 rounds to 0");
    assert_eq!(at(6), Ok(len(8)), "1.5 rounds to 2");
    assert_eq!(at(-2), Ok(len(10)), "-0.5 rounds to 0");
    assert_eq!(at(4), Ok(len(9)));
    let down_x = RoofGeometry {
        slope_direction: Direction::NegX,
        high_edge: len(4),
        low_edge: len(0),
        ..g
    };
    assert_eq!(down_x.underside(len(1)), Ok(len(9)), "3/4 rounds to 1");
    let undefined = RoofGeometry {
        low_height: None,
        ..g
    };
    assert_eq!(undefined.underside(len(1)), Err(RoofProblem::NoLowHeight));
}
