use super::*;
use archviz_core::{Reference, WallSide, reference_coordinate};

/// The shop slice fixture replayed into a fresh folder, and its document.
pub(crate) fn shop(tag: &str) -> (std::path::PathBuf, Document) {
    // T-240: the script is replayed once per test process; every caller
    // gets its own copy of the finished project.
    static BUILT: std::sync::OnceLock<(std::path::PathBuf, Document)> = std::sync::OnceLock::new();
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let (template, doc) = BUILT.get_or_init(|| shop_with("template", |_| true));
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir()
        .join(format!("archviz-app-{tag}-{}-c{n}", std::process::id()))
        .join("shop");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    for entry in std::fs::read_dir(template).unwrap_or_else(|e| panic!("{e}")) {
        let entry = entry.unwrap_or_else(|e| panic!("{e}"));
        if entry.file_name() != "project.lock" {
            std::fs::copy(entry.path(), dir.join(entry.file_name()))
                .unwrap_or_else(|e| panic!("{e}"));
        }
    }
    (dir, doc.clone())
}

/// The shop fixture with only the commands `keep` accepts replayed.
pub(crate) fn shop_with(tag: &str, keep: impl Fn(&str) -> bool) -> (std::path::PathBuf, Document) {
    shop_lines(tag, |l| keep(l).then(|| l.to_string()))
}

/// The shop fixture without its roof (T-218): the roof's command is
/// taken out of the line it shares with the three new walls.
pub(crate) fn shop_without_roof(tag: &str) -> (std::path::PathBuf, Document) {
    shop_lines(tag, |line| {
        let Some(json) = line.strip_prefix("apply ") else {
            return Some(line.to_string());
        };
        if !json.contains("\"create_roof\"") {
            return Some(line.to_string());
        }
        let mut value: serde_json::Value =
            serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}"));
        let commands = value
            .pointer_mut("/action/commands")
            .and_then(serde_json::Value::as_array_mut)
            .unwrap_or_else(|| panic!("a command set"));
        commands.retain(|c| c["kind"] != "create_roof");
        // The walls that took the roof as their top take the default.
        for c in commands.iter_mut() {
            if c["args"]["top"]["kind"] == "roof" {
                c["args"]["top"] = serde_json::Value::Null;
            }
        }
        Some(format!("apply {value}"))
    })
}

/// The shop fixture with each line replaced by what `map` returns, or
/// skipped when it returns None.
fn shop_lines(tag: &str, map: impl Fn(&str) -> Option<String>) -> (std::path::PathBuf, Document) {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let base = std::env::temp_dir().join(format!("archviz-app-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir = base.join("shop");
    let script = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/shop/commands.txt"),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    for line in script.lines().filter_map(&map) {
        let line = line.as_str();
        let (sub, json) = line.split_once(' ').unwrap_or((line, ""));
        let args = [sub.to_string(), dir.display().to_string()];
        let (out, status) = archviz_cli::run(&args, json, &mut crate::session::System);
        assert_eq!(status, 0, "{sub}: {out}");
    }
    let project = archviz_cli::store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    let doc = project.history.document().clone();
    (dir, doc)
}

/// T-240: the cached shop is the shop a fresh replay builds.
#[test]
fn the_cached_shop_equals_a_fresh_replay() {
    let (dir, doc) = shop("scene-cache");
    let (fresh_dir, fresh) = shop_with("scene-fresh", |_| true);
    assert_eq!(doc, fresh);
    let read = |d: &std::path::Path, f: &str| std::fs::read(d.join(f)).unwrap_or_default();
    for f in ["genesis.json", "log.jsonl"] {
        assert_eq!(read(&dir, f), read(&fresh_dir, f), "{f}");
    }
}

#[test]
fn faces_and_extents_match_core_references() {
    let (_, doc) = shop("scene-faces");
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(scene.walls.len(), doc.walls.len());
    assert!(!scene.openings.is_empty() && !scene.occurrences.is_empty());
    assert_eq!(scene.slabs.len(), doc.slabs.len());
    for w in &scene.walls {
        for (side, want) in [(WallSide::Left, w.left), (WallSide::Right, w.right)] {
            let r = Reference::WallFace {
                wall: w.id,
                side,
                boundary: 0,
            };
            let got = reference_coordinate(&doc, &r, w.across)
                .unwrap_or_else(|e| panic!("{e:?}"))
                .nanometers();
            assert_eq!(got, want, "{} {side:?}", w.label);
        }
    }
}

#[test]
fn picking_finds_each_kind_and_prefers_what_is_on_top() {
    let (_, doc) = shop("scene-pick");
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let w = &scene.walls[0];
    let mid = |r: &(World, World)| ((r.0.0 + r.1.0) / 2, (r.0.1 + r.1.1) / 2);
    let (lo, hi) = extent(&w.footprint, along(w.direction)).unwrap_or((0, 0));
    let a = (lo + hi) / 2;
    let c = (w.left + w.right) / 2;
    let p = match w.across {
        Axis::Y => (a, c),
        Axis::X => (c, a),
    };
    let expected = scene
        .openings
        .iter()
        .find(|o| o.host == w.id && near_range(a, o.start, o.end, 0))
        .map_or(Entity::Wall(w.id), |o| Entity::Opening(o.id));
    assert_eq!(scene.pick(p, 0), Some(expected));
    let o = &scene.openings[0];
    assert_eq!(scene.pick(mid(&o.rect), 0), Some(Entity::Opening(o.id)));
    let occ = &scene.occurrences[0];
    assert_eq!(scene.pick(occ.center, 0), Some(Entity::Occurrence(occ.id)));
    let ((x0, y0), _) = scene.bounds().unwrap_or(((0, 0), (0, 0)));
    assert_eq!(scene.pick((x0 - 1_000_000_000, y0), 1000), None);
}

#[test]
fn references_leave_out_the_dragged_entity_and_cover_datums() {
    let (_, doc) = shop("scene-refs");
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    let w = &scene.walls[0];
    let all = scene.references(w.across, None);
    let without = scene.references(w.across, Some(Entity::Wall(w.id)));
    assert!(all.iter().any(|(_, n)| n.starts_with(&w.label)));
    assert!(
        !without
            .iter()
            .any(|(_, n)| n.starts_with(&format!("{} ", w.label)))
    );
    assert!(
        all.iter().any(|(v, n)| *v == 0 && n.starts_with("datum")),
        "{all:?}"
    );
}

/// DEC-20: the shop's roof over `FromSpaces([Extension])` has the same
/// outline as its explicit footprint, because the part behind the
/// ledger face is cut off.
#[test]
fn a_from_spaces_roof_equals_the_shop_roof_at_the_ledger() {
    let (_, mut doc) = shop("scene-roof-dec20");
    let (&roof, _) = doc.roofs.iter().next().unwrap_or_else(|| panic!("roof"));
    let want = archviz_core::roof_outline(&doc, roof).unwrap_or_else(|e| panic!("{e}"));
    let extension = doc
        .spaces
        .iter()
        .find(|(_, s)| s.name == "Extension")
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("Extension"));
    if let Some(r) = doc.roofs.get_mut(&roof) {
        r.footprint = archviz_core::Boundary::FromSpaces {
            spaces: vec![extension],
        };
    }
    let got = archviz_core::roof_outline(&doc, roof).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(got, want);
}

/// T-218: the shop's roof is in the scene with core's outline, its slope
/// and its high edge at the ledger face; the arrow runs down the slope.
#[test]
fn the_shop_roof_is_drawn_with_its_slope_and_high_edge() {
    let (_, doc) = shop("scene-roof");
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(scene.roofs.len(), 1);
    let r = &scene.roofs[0];
    let want = archviz_core::roof_outline(&doc, r.id).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(r.outline, want.iter().map(xy).collect::<Vec<_>>());
    assert!(r.ledger);
    let g = archviz_core::roof_geometry(&doc, r.id).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        (r.slope, r.high_edge),
        (g.slope_direction, g.high_edge.nanometers())
    );
    let (tail, head) = r.arrow().unwrap_or_else(|| panic!("arrow"));
    let s = along(r.slope);
    let step = on(s, head) - on(s, tail);
    let down = matches!(r.slope, Direction::PosX | Direction::PosY);
    assert!(if down { step > 0 } else { step < 0 }, "{step}");
    assert_eq!(on(across_axis(s), head), on(across_axis(s), tail));
    // The roof is part of what "fit" shows.
    let (lo, hi) = scene.bounds().unwrap_or(((0, 0), (0, 0)));
    for p in &r.outline {
        assert!(p.0 >= lo.0 && p.0 <= hi.0 && p.1 >= lo.1 && p.1 <= hi.1);
    }
}

fn across_axis(axis: Axis) -> Axis {
    match axis {
        Axis::X => Axis::Y,
        Axis::Y => Axis::X,
    }
}

#[test]
fn point_in_polygon_is_exact() {
    let l = vec![(0, 0), (10, 0), (10, 4), (4, 4), (4, 10), (0, 10)];
    assert!(inside(&l, (2, 8)));
    assert!(inside(&l, (8, 2)));
    assert!(!inside(&l, (8, 8)));
    assert!(!inside(&l, (-1, 2)));
    let big = vec![
        (i64::MIN, i64::MIN),
        (i64::MAX, i64::MIN),
        (i64::MAX, i64::MAX),
        (i64::MIN, i64::MAX),
    ];
    assert!(inside(&big, (0, 0)));
}

fn square(n: i64) -> Vec<World> {
    vec![(0, 0), (n, 0), (n, n), (0, n)]
}

/// T-223 done when: a roof on the plan is selected by a click inside
/// it, and a click where a room's slab, ceiling, space and roof overlap
/// steps through them as T-217b does.
#[test]
fn a_roof_is_picked_inside_its_outline_and_steps_with_the_floor_stack() {
    let id = |n: u8| Uuid::from_bytes([n; 16]);
    let mut scene = Scene::default();
    scene.roofs.push(RoofShape {
        id: id(4),
        outline: square(100),
        slope: Direction::PosY,
        high_edge: 100,
        ledger: false,
    });
    let at = (50, 50);
    assert_eq!(scene.pick(at, 0), Some(Entity::Roof(id(4))));
    assert_eq!(scene.pick((150, 50), 0), None, "outside the outline");
    assert!(scene.contains(Entity::Roof(id(4))));
    assert!(!scene.contains(Entity::Roof(id(5))));
    // A roof alone stays selected by a second click.
    let first = scene.pick_cycling(at, 0, None);
    assert_eq!(first, Some(Entity::Roof(id(4))));
    assert_eq!(scene.pick_cycling(at, 0, first), first);

    scene.slabs.push(SlabShape {
        id: id(1),
        outline: square(100),
    });
    scene.ceilings.push(SlabShape {
        id: id(2),
        outline: square(100),
    });
    scene.spaces.push(SlabShape {
        id: id(3),
        outline: square(100),
    });
    let mut current = None;
    let mut seen = Vec::new();
    for _ in 0..5 {
        current = scene.pick_cycling(at, 0, current);
        seen.push(current);
    }
    let want = [
        Entity::Slab(id(1)),
        Entity::Ceiling(id(2)),
        Entity::Space(id(3)),
        Entity::Roof(id(4)),
        Entity::Slab(id(1)),
    ];
    assert_eq!(seen, want.map(Some));
}

/// T-247: a click inside a space finds it without a slab or a roof, and
/// the order is slab, ceiling, space, roof, from whichever is first.
#[test]
fn a_space_or_ceiling_is_picked_without_a_slab() {
    let id = |n: u8| Uuid::from_bytes([n; 16]);
    let shape = |n: u8| SlabShape {
        id: id(n),
        outline: square(100),
    };
    let mut scene = Scene::default();
    scene.roofs.push(RoofShape {
        id: id(4),
        outline: square(100),
        slope: Direction::PosY,
        high_edge: 100,
        ledger: false,
    });
    scene.spaces.push(shape(3));
    let at = (50, 50);
    let space = Some(Entity::Space(id(3)));
    let roof = Some(Entity::Roof(id(4)));
    assert_eq!(scene.pick(at, 0), space);
    assert_eq!(scene.pick_cycling(at, 0, None), space);
    assert_eq!(scene.pick_cycling(at, 0, space), roof);
    assert_eq!(scene.pick_cycling(at, 0, roof), space);
    assert_eq!(scene.stack(at, 0).len(), 2);
    scene.ceilings.push(shape(2));
    let ceiling = Some(Entity::Ceiling(id(2)));
    assert_eq!(scene.pick(at, 0), ceiling);
    assert_eq!(scene.pick_cycling(at, 0, ceiling), space);
    assert_eq!(scene.pick_cycling(at, 0, roof), ceiling);
    scene.roofs.clear();
    scene.ceilings.clear();
    assert_eq!(scene.pick_cycling(at, 0, space), space, "alone it stays");
    assert_eq!(scene.pick((150, 50), 0), None);
}

/// The extent of what is selected, for "frame selected" (T-223): each
/// kind reads off its own outline or rectangle.
#[test]
fn the_extent_of_a_selection_is_its_own_outline() {
    let id = |n: u8| Uuid::from_bytes([n; 16]);
    let mut scene = Scene::default();
    scene.roofs.push(RoofShape {
        id: id(4),
        outline: vec![(10, 20), (110, 20), (110, 70), (10, 70)],
        slope: Direction::PosY,
        high_edge: 70,
        ledger: false,
    });
    scene.slabs.push(SlabShape {
        id: id(1),
        outline: square(30),
    });
    assert_eq!(
        scene.extent(Entity::Roof(id(4))),
        Some(((10, 20), (110, 70)))
    );
    assert_eq!(scene.extent(Entity::Slab(id(1))), Some(((0, 0), (30, 30))));
    assert_eq!(scene.extent(Entity::Slab(id(9))), None, "not in the scene");

    let (_, doc) = shop("scene-extent");
    let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
    for w in &scene.walls {
        let xs = w.footprint.iter().map(|p| p.0);
        let ys = w.footprint.iter().map(|p| p.1);
        let want = (
            (xs.clone().min().unwrap_or(0), ys.clone().min().unwrap_or(0)),
            (xs.max().unwrap_or(0), ys.max().unwrap_or(0)),
        );
        assert_eq!(scene.extent(Entity::Wall(w.id)), Some(want), "{}", w.label);
    }
    for o in &scene.occurrences {
        assert_eq!(scene.extent(Entity::Occurrence(o.id)), Some(o.rect));
    }
    for o in &scene.openings {
        assert_eq!(scene.extent(Entity::Opening(o.id)), Some(o.rect));
    }
}
