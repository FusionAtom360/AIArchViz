use super::*;

fn item(n: u8) -> Item {
    let at = |x: i128, y: i128| [x + i128::from(n) * 10_000_000, y, 0];
    let triangles = vec![[at(0, 0), at(1_000_000, 0), at(0, 1_000_000)]];
    Item {
        id: Uuid::from_bytes([n; 16]),
        kind: "occurrence",
        name: format!("EQ-00{n}"),
        span: crate::model3d::around(triangles.iter().flatten()),
        triangles,
        edges: vec![[at(0, 0), at(1_000_000, 0)]],
        cuts: Vec::new(),
        colors: vec![None],
        note: None,
    }
}

fn three() -> Model {
    Model {
        items: vec![item(1), item(2), item(3)],
    }
}

fn all(update: Update) -> (Vec<Vertex>, Vec<Vertex>) {
    match update {
        Update::All(fills, lines) => (fills, lines),
        Update::Parts(_) => panic!("only parts"),
    }
}

fn parts(update: Update) -> Vec<(usize, Vec<Vertex>)> {
    match update {
        Update::Parts(p) => p,
        Update::All(..) => panic!("everything again"),
    }
}

/// T-587: an unchanged frame writes nothing, a highlight writes only the
/// elements it touches, and the buffer then holds what a fresh build would.
#[test]
fn only_what_changed_is_written() {
    let (model, none) = (three(), Model::default());
    let mut buffered = Buffered::default();
    let (mut fills, lines) = all(buffered.update((1, None), &model, &none, Lit::default()));
    assert_eq!((fills.len(), lines.len()), (9, 6));
    assert!(parts(buffered.update((1, None), &model, &none, Lit::default())).is_empty());
    for lit in [
        Lit {
            selected: None,
            hovered: Some(model.items[1].id),
        },
        Lit {
            selected: Some(model.items[2].id),
            hovered: Some(model.items[0].id),
        },
        Lit::default(),
    ] {
        let written = parts(buffered.update((1, None), &model, &none, lit));
        assert!(
            !written.is_empty() && written.len() <= 3,
            "{}",
            written.len()
        );
        for (first, vertices) in written {
            fills[first..first + vertices.len()].copy_from_slice(&vertices);
        }
        let (fresh, _) = all(Buffered::default().update((1, None), &model, &none, lit));
        assert_eq!(fills, fresh, "{lit:?}");
    }
}

#[test]
fn a_new_version_section_or_decal_writes_everything() {
    let (model, none) = (three(), Model::default());
    let decal = Model {
        items: vec![item(4)],
    };
    let section = Some(Section {
        axis: 2,
        at: 5,
        keep_below: true,
    });
    let mut buffered = Buffered::default();
    let lit = Lit::default();
    all(buffered.update((1, None), &model, &none, lit));
    all(buffered.update((2, None), &model, &none, lit));
    all(buffered.update((2, section), &model, &none, lit));
    let (fills, _) = all(buffered.update((2, section), &model, &decal, lit));
    assert_eq!(fills.len(), 12, "the decal follows the elements");
    buffered.clear();
    all(buffered.update((2, section), &model, &decal, lit));
}

/// Positions measured from a point, with the camera's rows moved to match,
/// land where positions measured from the eye did.
#[test]
fn rows_from_an_origin_project_like_rows_from_the_eye() {
    let mut camera = Camera::default();
    camera.fit([0, 0, 0], [9_000_000_000, 4_000_000_000, 3_000_000_000]);
    let origin: P3 = [4_500_000_000, 2_000_000_000, 1_500_000_000];
    let p: P3 = [1_000_000_000, 3_500_000_000, 250_000_000];
    let apply = |rows: [[f32; 4]; 4], v: [f32; 3]| {
        rows.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2] + r[3])
    };
    let size = [640.0, 480.0];
    let was = apply(camera.rows(size), meters(camera.relative(p)));
    let is = apply(rows(&camera, size, origin), offset(&p, origin));
    for k in 0..4 {
        assert!((was[k] - is[k]).abs() < 1e-4, "{was:?} {is:?}");
    }
}
