use super::*;

#[test]
fn l_join_is_mitered_exactly() -> Result<(), GeometryError> {
    let g = wall_geometry(&l_join())?;
    // Wall 1 faces y = -2 and 2; wall 2 faces x = 98 and 102.
    // Outer corner (102, -2), inner corner (98, 2).
    assert_eq!(
        g.get(&wall_id(1)).map(|w| w.footprint.clone()),
        Some(vec![pt(0, -2), pt(102, -2), pt(98, 2), pt(0, 2)])
    );
    assert_eq!(
        g.get(&wall_id(2)).map(|w| w.footprint.clone()),
        Some(vec![pt(98, 2), pt(102, -2), pt(102, 80), pt(98, 80)])
    );
    Ok(())
}

#[test]
fn t_join_butts_the_stem_against_the_through_pair() -> Result<(), GeometryError> {
    let g = wall_geometry(&t_join(5))?;
    // The pair's faces are y = -3 and 3; the stem (x 98..102) starts at y = 3.
    assert_eq!(
        g.get(&wall_id(3)).map(|w| w.footprint.clone()),
        Some(vec![pt(98, 3), pt(102, 3), pt(102, 60), pt(98, 60)])
    );
    assert_eq!(
        g.get(&wall_id(1)).map(|w| w.footprint.clone()),
        Some(vec![pt(0, -3), pt(100, -3), pt(100, 3), pt(0, 3)])
    );
    // With the stem lowest, it runs through to y = -3 and the pair butts at x = 98 and 102.
    let g = wall_geometry(&t_join(0))?;
    assert_eq!(
        g.get(&wall_id(3)).map(|w| w.footprint.clone()),
        Some(vec![pt(98, -3), pt(102, -3), pt(102, 60), pt(98, 60)])
    );
    assert_eq!(
        g.get(&wall_id(1)).map(|w| w.footprint.clone()),
        Some(vec![pt(0, -3), pt(98, -3), pt(98, 3), pt(0, 3)])
    );
    assert_eq!(
        g.get(&wall_id(2)).map(|w| w.footprint.clone()),
        Some(vec![pt(102, -3), pt(200, -3), pt(200, 3), pt(102, 3)])
    );
    Ok(())
}

#[test]
fn join_types() -> Result<(), GeometryError> {
    let mut doc = build(
        &[(1, 0, 0), (2, 10, 0), (3, 20, 0), (9, 50, 50)],
        &[
            (1, spec(1, 2, PosX, &[4], 2, 0)),
            (2, spec(2, 3, PosX, &[4], 2, 0)),
        ],
    );
    let joins = node_joins(&doc)?;
    assert_eq!(joins.get(&node_id(1)), Some(&JoinType::FreeEnd));
    assert_eq!(joins.get(&node_id(2)), Some(&JoinType::Straight));
    assert_eq!(joins.get(&node_id(9)), Some(&JoinType::Isolated));
    assert_eq!(node_joins(&l_join())?.get(&node_id(2)), Some(&JoinType::L));
    assert_eq!(node_joins(&t_join(5))?.get(&node_id(2)), Some(&JoinType::T));
    assert_eq!(node_joins(&x_join())?.get(&node_id(5)), Some(&JoinType::X));
    update_joins(&mut doc)?;
    assert_eq!(
        doc.nodes.get(&node_id(2)).map(|n| n.join),
        Some(JoinType::Straight)
    );
    // Collinear walls meet square at the node.
    let g = wall_geometry(&doc)?;
    assert_eq!(
        g.get(&wall_id(1)).map(|w| w.footprint.clone()),
        Some(vec![pt(0, -2), pt(10, -2), pt(10, 2), pt(0, 2)])
    );
    Ok(())
}

#[test]
fn bad_input_is_an_error() {
    // Two walls leaving node 1 in the same direction.
    let doc = build(
        &[(1, 0, 0), (2, 10, 0), (3, 20, 0)],
        &[
            (1, spec(1, 2, PosX, &[4], 2, 0)),
            (2, spec(1, 3, PosX, &[4], 2, 0)),
        ],
    );
    assert_eq!(
        wall_geometry(&doc),
        Err(GeometryError::SameDirection { node: node_id(1) })
    );
    // node_b is behind node_a for a +X wall.
    let doc = build(
        &[(1, 10, 0), (2, 0, 0)],
        &[(1, spec(1, 2, PosX, &[4], 2, 0))],
    );
    assert_eq!(
        wall_geometry(&doc),
        Err(GeometryError::BadWall { wall: wall_id(1) })
    );
    // Nodes not on one horizontal line.
    let doc = build(
        &[(1, 0, 0), (2, 10, 1)],
        &[(1, spec(1, 2, PosX, &[4], 2, 0))],
    );
    assert_eq!(
        wall_geometry(&doc),
        Err(GeometryError::BadWall { wall: wall_id(1) })
    );
    // Zero length.
    let doc = build(
        &[(1, 0, 0), (2, 0, 0)],
        &[(1, spec(1, 2, PosX, &[4], 2, 0))],
    );
    assert_eq!(
        wall_geometry(&doc),
        Err(GeometryError::BadWall { wall: wall_id(1) })
    );
}
