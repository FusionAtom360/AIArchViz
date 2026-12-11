//! T-320: a new project holds an origin datum (spec 6.1, 6.2, Q-125 (a)).
//! One Point datum at (0, 0) anchors both axes. An existing project is not
//! changed (Q-124 item 3, DEC-42).

use std::path::PathBuf;

use archviz_cli::{Host, NewRequest, new_project, store};
use archviz_core::{Building, DatumGeometry, Document, Length, Project, ProjectUnit, Uuid};

struct Counter(u8);

impl Host for Counter {
    fn new_uuid(&mut self) -> Uuid {
        self.0 += 1;
        Uuid::from_bytes([self.0; 16])
    }
    fn now_ms(&mut self) -> i64 {
        0
    }
}

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-origin-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("project")
}

fn request() -> NewRequest {
    NewRequest {
        name: "Room".into(),
        building: "Main".into(),
        project_id: None,
        building_id: None,
    }
}

#[test]
fn a_new_project_holds_an_origin_point_datum_before_any_commit() {
    let dir = temp("new");
    new_project(&dir, request(), &mut Counter(0)).unwrap_or_else(|e| panic!("{e:?}"));
    let project = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(project.history.version(), 0, "no commit yet");
    let zero = Length::from_nanometers(0);
    let datums: Vec<_> = project.history.document().datums.values().collect();
    assert_eq!(datums.len(), 1);
    assert_eq!(datums[0].name, "Origin");
    assert_eq!(
        datums[0].geometry,
        DatumGeometry::Point { x: zero, y: zero }
    );
}

#[test]
fn new_projects_from_the_same_request_are_byte_identical_whatever_the_host() {
    let (a, b) = (temp("same-a"), temp("same-b"));
    let mut req = request();
    req.project_id = Some(Uuid::from_bytes([7; 16]));
    req.building_id = Some(Uuid::from_bytes([8; 16]));
    new_project(&a, req.clone(), &mut Counter(0)).unwrap_or_else(|e| panic!("{e:?}"));
    new_project(&b, req, &mut Counter(50)).unwrap_or_else(|e| panic!("{e:?}"));
    let read =
        |d: &PathBuf| std::fs::read(d.join("genesis.json")).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(read(&a), read(&b));
}

#[test]
fn opening_an_old_project_without_datums_adds_nothing() {
    let dir = temp("old");
    let old = Document::new(
        Project {
            id: Uuid::from_bytes([1; 16]),
            name: "Old".into(),
            default_unit: ProjectUnit::Inches,
        },
        Building {
            id: Uuid::from_bytes([2; 16]),
            name: "Main".into(),
        },
    );
    store::create(&dir, &old).unwrap_or_else(|e| panic!("{e:?}"));
    let project = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(project.history.document().datums.is_empty());
    assert_eq!(project.history.version(), 0);
    let log = std::fs::read(dir.join("log.jsonl")).unwrap_or_else(|e| panic!("{e}"));
    assert!(log.is_empty(), "the log is untouched");
}
