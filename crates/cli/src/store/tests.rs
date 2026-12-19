use super::{GENESIS, LOG, committed, create};
use crate::ErrorCode;
use archviz_core::{
    Building, Document, Project as ProjectInfo, ProjectUnit, Uuid, from_canonical_json,
};

fn genesis(i: u8) -> Document {
    Document::new(
        ProjectInfo {
            id: Uuid::from_bytes([i; 16]),
            name: format!("P{i}"),
            default_unit: ProjectUnit::Inches,
        },
        Building {
            id: Uuid::from_bytes([i.wrapping_add(100); 16]),
            name: format!("B{i}"),
        },
    )
}

/// T-194 (REVIEW-1 H-4): threads racing `create` on one folder leave
/// exactly one project, the winner's, with an empty log; every loser
/// gets PROJECT_EXISTS or LOCKED.
#[test]
fn racing_creates_leave_exactly_one_project() {
    for round in 0..200 {
        let dir = std::env::temp_dir().join(format!(
            "archviz-create-race-{round}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
        let racers: Vec<_> = (0..8u8)
            .map(|i| {
                let dir = dir.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    (i, create(&dir, &genesis(i)))
                })
            })
            .collect();
        let mut winners = Vec::new();
        for racer in racers {
            let (i, result) = racer.join().unwrap_or_else(|_| panic!("racer panicked"));
            match result {
                Ok(()) => winners.push(i),
                Err(e) => assert!(
                    matches!(e.code, ErrorCode::ProjectExists | ErrorCode::Locked),
                    "round {round} racer {i}: {e:?}"
                ),
            }
        }
        assert_eq!(winners.len(), 1, "round {round}: winners {winners:?}");
        let text = std::fs::read_to_string(dir.join(GENESIS)).unwrap_or_default();
        let on_disk = from_canonical_json(&text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(on_disk, genesis(winners[0]), "round {round}");
        let log = std::fs::read(dir.join(LOG)).unwrap_or_else(|e| panic!("{e}"));
        assert!(log.is_empty(), "round {round}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Q-77 (x): "Save a copy as" writes the committed project into a new
/// folder, leaves out a torn append, and never overwrites a project.
#[test]
fn a_copy_holds_the_committed_project_and_never_overwrites() {
    let base = std::env::temp_dir().join(format!("archviz-copy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (src, dest) = (base.join("src"), base.join("dest"));
    create(&src, &genesis(1)).unwrap_or_else(|e| panic!("{e:?}"));
    std::fs::write(src.join(LOG), b"{\"torn\"").unwrap_or_else(|e| panic!("{e}"));
    let project = super::open(&src).unwrap_or_else(|e| panic!("{e:?}"));
    project.copy_to(&dest).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        std::fs::read(dest.join(GENESIS)).ok(),
        std::fs::read(src.join(GENESIS)).ok()
    );
    assert_eq!(std::fs::read(dest.join(LOG)).ok(), Some(Vec::new()));
    let again = project.copy_to(&dest).err().map(|e| e.code);
    assert_eq!(again, Some(ErrorCode::ProjectExists));
    let into_itself = project.copy_to(&src).err().map(|e| e.code);
    assert_eq!(into_itself, Some(ErrorCode::Locked));
    let copy = super::open(&dest).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(copy.history.document(), project.history.document());
    drop((project, copy));
    let _ = std::fs::remove_dir_all(&base);
}

/// An underlay image in `assets` goes with the copy (DEC-14).
#[test]
fn a_copy_carries_the_assets_folder() {
    let base = std::env::temp_dir().join(format!("archviz-copy-assets-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (src, dest) = (base.join("src"), base.join("dest"));
    create(&src, &genesis(1)).unwrap_or_else(|e| panic!("{e:?}"));
    std::fs::create_dir_all(src.join(super::ASSETS)).unwrap_or_else(|e| panic!("{e}"));
    let name = format!("{}.png", "a".repeat(64));
    std::fs::write(src.join(super::ASSETS).join(&name), b"image bytes")
        .unwrap_or_else(|e| panic!("{e}"));
    // So does a texture in the library (T-513b).
    let library = crate::acquire::LIBRARY;
    std::fs::create_dir_all(src.join(library)).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(src.join(library).join(&name), b"texture bytes")
        .unwrap_or_else(|e| panic!("{e}"));
    let project = super::open(&src).unwrap_or_else(|e| panic!("{e:?}"));
    project.copy_to(&dest).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        std::fs::read(dest.join(super::ASSETS).join(&name)).ok(),
        Some(b"image bytes".to_vec())
    );
    assert_eq!(
        std::fs::read(dest.join(library).join(&name)).ok(),
        Some(b"texture bytes".to_vec())
    );
    drop(project);
    let _ = std::fs::remove_dir_all(&base);
}

/// T-295: creating a project syncs genesis.json, then log.jsonl, and a
/// folder that already holds a project is still refused.
#[test]
fn creating_a_project_syncs_genesis_then_log() {
    let dir = std::env::temp_dir().join(format!("archviz-create-sync-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let synced = std::cell::RefCell::new(Vec::new());
    super::write_new_with(&dir, b"genesis bytes", b"log", |f| {
        synced.borrow_mut().push(f.metadata()?.len());
        Ok(())
    })
    .unwrap_or_else(|e| panic!("{e:?}"));
    // Genesis is 13 bytes, the log 3: one sync each, genesis first.
    assert_eq!(*synced.borrow(), vec![13, 3]);
    let again = super::write_new_with(&dir, b"g", b"", |_| Ok(()))
        .err()
        .map(|e| e.code);
    assert_eq!(again, Some(ErrorCode::ProjectExists));
    assert_eq!(
        std::fs::read(dir.join(GENESIS)).ok(),
        Some(b"genesis bytes".to_vec())
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// T-280: a line that is written but cannot be synced is cut off at
/// once, so opening the project again does not replay it.
#[test]
fn a_line_that_cannot_be_synced_is_cut_off() {
    let path = std::env::temp_dir().join(format!("archviz-unsynced-{}", std::process::id()));
    std::fs::write(
        &path,
        b"one
torn",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap_or_else(|e| panic!("{e}"));
    let seen = std::cell::RefCell::new(Vec::new());
    let result = super::write_synced(
        &mut file,
        4,
        b"two
",
        |_| {
            let now = std::fs::read(&path)?;
            seen.borrow_mut().push(now);
            Err(std::io::Error::other("the disk would not sync"))
        },
    );
    assert_eq!(
        result.err().map(|e| e.to_string()),
        Some("the disk would not sync".to_string())
    );
    // The line had reached the file when the sync failed.
    assert_eq!(
        seen.borrow().first(),
        Some(
            &b"one
two
"
            .to_vec()
        )
    );
    assert_eq!(
        std::fs::read(&path).ok(),
        Some(
            b"one
"
            .to_vec()
        )
    );
    drop(file);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn the_committed_part_ends_at_the_last_newline() {
    let table: [(&[u8], &[u8]); 6] = [
        (b"", b""),
        (b"\n", b"\n"),
        (b"{\"a\":1}\n", b"{\"a\":1}\n"),
        (b"{\"a\":1}\n{\"a\"", b"{\"a\":1}\n"),
        (b"{\"a\"", b""),
        (b"{\"a\":1}\n\xC3", b"{\"a\":1}\n"),
    ];
    for (log, expected) in table {
        assert_eq!(committed(log), expected, "{log:?}");
    }
}
