//! T-587: what a large model costs the 3D view (DEC-130).

use std::time::{Duration, Instant};

use super::*;

/// A field of `2 * columns * rows` peaks' triangles, every edge of them a
/// crease: the worst such a model costs.
fn field(columns: i64, rows: i64) -> Vec<[[i64; 3]; 3]> {
    let at = |i: i64, j: i64| [(i - 100) * IN / 5, (j - 125) * IN / 5, (i + j) % 2 * IN];
    let mut out = Vec::new();
    for i in 0..columns {
        for j in 0..rows {
            out.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            out.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    out
}

/// The middle and the slowest of `times`.
fn middle_and_slowest(mut times: Vec<Duration>) -> (Duration, Duration) {
    times.sort();
    let at = |i: usize| times.get(i).copied().unwrap_or_default();
    (at(times.len() / 2), at(times.len().saturating_sub(1)))
}

/// The view has no triangle limit (DEC-131): one model past what the view
/// once drew in all is drawn, not boxed.
#[test]
fn a_single_model_over_500_000_triangles_is_drawn() {
    let (mut doc, library) = folder("viewer-huge");
    let triangles = field(500, 501);
    let hash = keep(&library, &glb(&triangles, [500_000; 3], None), "glb");
    let t = add_import(&mut doc, 1, hash, [100 * IN, 1002 * IN / 10, IN]);
    let id = place(&mut doc, 1, t);
    let v = viewer(&doc, &library);
    let drawn = item(&v, id);
    assert_eq!((drawn.triangles.len(), drawn.note), (501_000, None));
}

/// Done when: a large model does not slow the view past the recorded budget
/// (DEC-130). Six items of 100,000 triangles are all drawn. Turning the view
/// writes nothing to the GPU, and the work of a frame, a pick under the
/// pointer included, stays in the budget. The middle of ten frames is judged:
/// other tests run beside this one.
#[test]
fn a_large_model_stays_within_the_view_budget() {
    const FRAME: Duration = Duration::from_millis(200);
    let (mut doc, library) = folder("viewer-budget");
    let large = field(200, 250);
    assert_eq!(large.len(), TRIANGLE_BUDGET);
    let hash = keep(&library, &glb(&large, [500_000; 3], None), "glb");
    let t = add_import(&mut doc, 1, hash, [40 * IN, 50 * IN, IN]);
    let items: Vec<Uuid> = (1..7).map(|n| place(&mut doc, n, t)).collect();
    let start = Instant::now();
    let mut v = viewer(&doc, &library);
    let built = start.elapsed();
    for id in &items {
        let drawn = item(&v, *id);
        assert_eq!((drawn.triangles.len(), drawn.note), (TRIANGLE_BUDGET, None));
    }
    let rs = gpu();
    if let Some(rs) = &rs {
        v.draw_gpu(rs, [640, 480], SIZE, 1, None).expect("drawn");
    }
    // Over the middle of the first large item.
    let target = [i128::from(100 * IN), 0, 0];
    v.camera.look_at(target, f64::from(60 * IN as i32));
    // Each frame's pick, then the frame handed to the GPU, then the frame
    // until the GPU was done with it.
    let [mut picks, mut frames, mut drawn] = [const { Vec::new() }; 3];
    for _ in 0..10 {
        v.camera.drag(3.0, 1.0);
        let start = Instant::now();
        let at = [SIZE[0] / 2.0, SIZE[1] / 2.0];
        let camera = v.camera.clone();
        let picked = v
            .model()
            .and_then(|m| m.pick_vertex(&camera, at, SIZE))
            .map(|(i, _)| i.id);
        assert_eq!(picked, Some(items[0]));
        picks.push(start.elapsed());
        if let Some(rs) = &rs {
            v.draw_gpu(rs, [640, 480], SIZE, 1, None).expect("drawn");
            frames.push(start.elapsed());
            // The readback copies the picture too, which a window does not.
            v.gpu.as_ref().expect("a renderer").read(rs).expect("done");
        }
        drawn.push(start.elapsed());
    }
    let model = v.model().expect("a model").clone();
    assert!(matches!(
        v.buffered
            .update((1, None), &model, &v.decals, frame::Lit::default()),
        frame::Update::Parts(p) if p.is_empty()
    ));
    let [pick, frame, drawn] = [picks, frames, drawn].map(middle_and_slowest);
    println!(
        "3D view budget, middle and slowest: build {built:?}, pick {pick:?}, \
         frame {frame:?} (limit {FRAME:?}), until drawn and read back {drawn:?}"
    );
    assert!(frame.0.max(pick.0) < FRAME, "{frame:?} {pick:?}");
    // Not part of the budget (Q-220): a new section cuts every triangle.
    if let Some(rs) = &rs {
        let section = Some(Section {
            axis: 2,
            at: 10_000_000,
            keep_below: true,
        });
        let start = Instant::now();
        v.draw_gpu(rs, [640, 480], SIZE, 1, section).expect("drawn");
        println!("3D view, a new section: {:?}", start.elapsed());
    }
}
