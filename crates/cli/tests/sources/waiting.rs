//! Downloaded materials and models across a restart (T-658; spec 10.3).

use archviz_cli::acquire::{MaterialReview, ModelReview};

use super::fetch::ph_model;
use super::*;
use crate::acquire_materials::support::worker;

/// The project of `shared`, closed and opened again.
fn reopen(shared: archviz_cli::host::Shared) -> archviz_cli::host::Shared {
    let dir = shared.project.dir().to_path_buf();
    drop(shared);
    let project = archviz_cli::store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    let records = dir.with_file_name("records");
    archviz_cli::host::Shared::new(
        project,
        Box::new(crate::acquire_materials::support::Kept(records)),
    )
}

#[test]
fn a_material_is_accepted_after_reopening_unless_its_files_changed() {
    let (root, dir, mut shared, script) = fresh("waiting-material");
    turn_on(&mut shared, "polyhaven");
    script.json(
        &format!("https://{PH}/info/brick"),
        &json!({"type": 1, "name": "Brick", "dimensions": [2000, 2000]}),
    );
    let url = format!("https://{PH_FILES}/brick.jpg");
    script.json(
        &format!("https://{PH}/files/brick"),
        &json!({"Diffuse": {"4k": {"jpg": {"url": url}}}}),
    );
    script.page(&url, "image/jpeg", &jpeg(160));
    ok(call(
        &mut shared,
        "fetch_material",
        json!({"domain": PH, "id": "brick"}),
    ));
    let before = shared.pending_materials();
    let mut shared = reopen(shared);
    assert_eq!(shared.pending_materials(), before, "shown again");
    let id = before[0].id;
    let review = MaterialReview {
        name: "Brick".to_string(),
        tile_size: None,
    };
    let folder = dir.join("quarantine").join("polyhaven-brick");
    let map = folder.join("map_diff.jpg");
    let taken = std::fs::read(&map).unwrap_or_else(|e| panic!("{e}"));
    let refused = |shared: &mut archviz_cli::host::Shared| {
        shared
            .accept_material(id, &review, &worker())
            .is_err_and(|e| e.message.contains("changed"))
    };
    std::fs::write(&map, jpeg(20)).unwrap_or_else(|e| panic!("{e}"));
    assert!(refused(&mut shared), "a changed map");
    std::fs::write(&map, &taken).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(folder.join("map_rough.jpg"), jpeg(20)).unwrap_or_else(|e| panic!("{e}"));
    assert!(refused(&mut shared), "an added map");
    std::fs::remove_file(folder.join("map_rough.jpg")).unwrap_or_else(|e| panic!("{e}"));
    shared
        .accept_material(id, &review, &worker())
        .unwrap_or_else(|e| panic!("{}", e.message));
    let shared = reopen(shared);
    assert!(shared.pending_materials().is_empty());
    assert!(shared.unlisted_quarantine().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_model_waits_across_a_restart_and_a_changed_file_is_refused() {
    let (root, dir, mut shared, script) = fresh("waiting-model");
    turn_on(&mut shared, "polyhaven");
    ph_model(&script, "textures/chair.bin");
    ok(call(
        &mut shared,
        "fetch_asset",
        json!({"domain": PH, "url": format!("https://{PH}/files/chair")}),
    ));
    let before = shared.pending_models();
    let mut shared = reopen(shared);
    assert_eq!(shared.pending_models(), before, "shown again");
    let id = before[0].id;
    let review = ModelReview {
        name: "Chair".to_string(),
        size: None,
    };
    assert!(shared.model_job(id, &review).is_ok());
    let bin = dir
        .join("quarantine")
        .join("polyhaven-chair")
        .join("textures")
        .join("chair.bin");
    std::fs::write(&bin, b"date").unwrap_or_else(|e| panic!("{e}"));
    let refused = shared.model_job(id, &review);
    assert!(refused.is_err_and(|e| e.message.contains("changed")));
    // Rejected, it is gone for good.
    shared
        .reject_model(id)
        .unwrap_or_else(|e| panic!("{}", e.message));
    let shared = reopen(shared);
    assert!(shared.pending_models().is_empty() && shared.unlisted_quarantine().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}
