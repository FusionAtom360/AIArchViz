use super::*;

/// The same wall described from the other end: nodes swapped, direction
/// reversed, layers reversed, left extent measured from the other side.
fn reversed(s: &Spec) -> Spec {
    let total: i64 = s.layers.iter().sum();
    Spec {
        a: s.b,
        b: s.a,
        direction: match s.direction {
            PosX => NegX,
            NegX => PosX,
            PosY => NegY,
            NegY => PosY,
        },
        layers: s.layers.iter().rev().copied().collect(),
        left: total - s.left,
        priority: s.priority,
    }
}

/// Node positions in inches and wall specs, as `build` takes them.
type Fixture = (Vec<(u8, i64, i64)>, Vec<(u8, Spec)>);

fn fixtures() -> Vec<Fixture> {
    let parts = |d: Document| -> Fixture {
        let nodes = d
            .nodes
            .iter()
            .map(|(id, n)| {
                (
                    id.as_bytes()[15],
                    n.x.nanometers() / IN,
                    n.y.nanometers() / IN,
                )
            })
            .collect();
        let walls = d
            .walls
            .iter()
            .map(|(id, w)| {
                let set = d
                    .layer_sets
                    .get(&w.layer_set)
                    .map(|s| {
                        s.layers
                            .iter()
                            .map(|l| l.thickness.value.nanometers() / IN)
                            .collect()
                    })
                    .unwrap_or_default();
                (
                    id.as_bytes()[15],
                    Spec {
                        a: w.node_a.as_bytes()[15],
                        b: w.node_b.as_bytes()[15],
                        direction: w.direction,
                        layers: set,
                        left: w.left_extent.value.nanometers() / IN,
                        priority: w.join_priority,
                    },
                )
            })
            .collect();
        (nodes, walls)
    };
    vec![
        parts(l_join()),
        parts(t_join(5)),
        parts(t_join(0)),
        parts(x_join()),
        parts(unequal_l()),
    ]
}

proptest! {
    /// Creating the walls in any order, and describing any of them from
    /// the other end, gives the same footprints and the same layers.
    #[test]
    fn independent_of_creation_order_and_wall_sense(
        which in 0usize..5,
        rotate in 0usize..8,
        flips in proptest::collection::vec(any::<bool>(), 4),
    ) {
        let (nodes, walls) = fixtures().swap_remove(which);
        let reference = wall_geometry(&build(&nodes, &walls));
        prop_assert!(reference.is_ok(), "{:?}", reference);
        let reference = reference.map_err(|e| TestCaseError::fail(e.to_string()))?;
        let mut changed: Vec<(u8, Spec)> = walls
            .iter()
            .enumerate()
            .map(|(i, (n, s))| (*n, if flips[i] { reversed(s) } else { s.clone() }))
            .collect();
        let k = rotate % changed.len();
        changed.rotate_left(k);
        let got = wall_geometry(&build(&nodes, &changed)).map_err(|e| TestCaseError::fail(e.to_string()))?;
        for (i, (n, _)) in walls.iter().enumerate() {
            let (a, b) = (reference.get(&wall_id(*n)), got.get(&wall_id(*n)));
            prop_assert_eq!(a.map(|g| &g.footprint), b.map(|g| &g.footprint));
            let mut expected_layers = a.map(|g| g.layers.clone()).unwrap_or_default();
            if flips[i] {
                expected_layers.reverse();
            }
            prop_assert_eq!(Some(expected_layers), b.map(|g| g.layers.clone()));
        }
    }
}
