//! Fetching through the adapters: quarantine, the maps and models taken,
//! merging into the library, and what a hostile answer cannot do.

use archviz_cli::acquire::{MaterialReview, ModelReview};
use archviz_core::{Action, Authority, Command, Length, ProposedAction};

use super::*;
use crate::acquire_materials::support::{approve, worker};

/// The ambientCG answers for one material and its download, which redirects
/// to the download host as the real one does.
fn acg_material(script: &Script, id: &str, cm: u64, entries: &[(&str, &[u8])]) {
    script.json(
        &format!("https://{ACG}/api/v3/assets?id={id}&include={INCLUDE}"),
        &acg_assets(1, &[id.to_string()], cm),
    );
    let to = format!("https://{ACG_FILES}/file/{id}.zip");
    script.redirect(&format!("https://{ACG}/get?file={id}_1K-JPG.zip"), &to);
    script.page(&to, "application/zip", &archive(entries));
}

fn brick_maps() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("Brick_1K-JPG_Color.jpg", jpeg(160)),
        ("Brick_1K-JPG_Roughness.jpg", jpeg(200)),
        ("Brick_1K-JPG_NormalDX.jpg", jpeg(90)),
        ("Brick_1K-JPG_Displacement.jpg", jpeg(10)),
        ("../../escape_Color.jpg", jpeg(2)),
    ]
}

fn borrowed<'a>(maps: &'a [(&'a str, Vec<u8>)]) -> Vec<(&'a str, &'a [u8])> {
    maps.iter().map(|(n, b)| (*n, b.as_slice())).collect()
}

/// The document after the user's command.
fn committed(shared: &mut Shared, command: archviz_core::ImportMaterial) {
    let command = Command {
        id: Uuid::from_bytes([7; 16]),
        idempotency_key: Uuid::from_bytes([8; 16]),
        action: Action::ImportMaterial(Box::new(command)),
    };
    let action = ProposedAction::Commands {
        commands: vec![command],
    };
    let proposal =
        archviz_core::propose(&shared.project.history, &action).unwrap_or_else(|e| panic!("{e}"));
    let request = json!({
        "proposal_id": proposal.proposal_id,
        "base_version": proposal.base_version,
        "action": action,
    });
    let args = ["commit".to_string(), ".".to_string()];
    let (out, status) = archviz_cli::run_on(
        &mut shared.project,
        &args,
        &request.to_string(),
        &mut *shared.host,
    );
    assert_eq!(status, 0, "{out}");
}

#[test]
fn an_ambientcg_material_needs_both_hosts_and_takes_only_the_maps() {
    let (root, dir, mut shared, script) = fresh("sources-acg");
    acg_material(&script, "Bricks001", 280, &borrowed(&brick_maps()));
    approve(&mut shared, ACG);
    shared
        .allow_domain(ACG_FILES)
        .unwrap_or_else(|e| panic!("{}", e.message));
    let args = json!({"domain": ACG, "id": "Bricks001"});
    let blocked = call(&mut shared, "fetch_material", args.clone());
    assert_eq!(blocked.err().map(|e| e.code), Some(ErrorCode::Blocked));
    assert!(script.asked().is_empty(), "nothing was fetched");
    assert!(shared.approvals.requested_domains().contains(&ACG_FILES));
    shared
        .approve_domain(ACG_FILES)
        .unwrap_or_else(|e| panic!("{}", e.message));
    let out = ok(call(&mut shared, "fetch_material", args));
    assert_eq!(out["status"], "pending_confirmation", "{out}");
    assert_eq!(out["tile_size"]["source"], "published", "{out}");
    no_order_outside_untrusted(&out);
    let folder = dir.join("quarantine").join("ambientcg-Bricks001");
    let mut kept: Vec<String> = std::fs::read_dir(&folder)
        .unwrap_or_else(|e| panic!("{e}"))
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    kept.sort();
    // No displacement map, no DirectX normal, nothing outside the folder.
    assert_eq!(kept, ["map_diff.jpg", "map_rough.jpg"]);
    let mut left: Vec<String> = std::fs::read_dir(dir.join("quarantine"))
        .unwrap_or_else(|e| panic!("{e}"))
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["ambientcg-Bricks001", "waiting.json"]);
    let waiting = shared.pending_materials()[0].clone();
    // 280 cm, ranked as measured (D-11).
    let tile = waiting.published.unwrap_or_else(|| panic!("no size"));
    assert_eq!(tile.width, Length::from_nanometers(2_800_000_000));
    assert_eq!(tile.authority, Authority::MeasuredWithTolerance);
    assert_eq!(waiting.source_url, "https://ambientcg.com/a/Bricks001");
    assert!(!dir.join("library").exists(), "nothing entered the library");
    for id in ["../x", "a b", "a&id=b", ""] {
        let r = call(
            &mut shared,
            "fetch_material",
            json!({"domain": ACG, "id": id}),
        );
        assert_eq!(
            r.err().map(|e| e.code),
            Some(ErrorCode::BadRequest),
            "{id:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_same_maps_from_a_second_source_are_merged_on_entry_to_the_library() {
    let (root, _, mut shared, script) = fresh("sources-merge");
    turn_on(&mut shared, "polyhaven");
    turn_on(&mut shared, "ambientcg");
    let maps = [("x_Color.jpg", jpeg(160))];
    acg_material(&script, "Bricks001", 0, &borrowed(&maps));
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
    ok(call(
        &mut shared,
        "fetch_material",
        json!({"domain": ACG, "id": "Bricks001"}),
    ));
    let waiting = shared.pending_materials();
    assert_eq!(waiting.len(), 2);
    let review = MaterialReview {
        name: "Brick".to_string(),
        tile_size: None,
    };
    let first = shared
        .accept_material(waiting[0].id, &review, &worker())
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(
        shared.material_with_content(&first.command.asset.content_hash),
        None
    );
    committed(&mut shared, first.command);
    // ambientCG publishes no size here, so the user confirms one.
    assert!(
        shared
            .accept_material(waiting[1].id, &review, &worker())
            .is_err()
    );
    let confirmed = MaterialReview {
        tile_size: Some(archviz_core::TileSize {
            authority: Authority::UserStatedExact,
            ..waiting[1].proposed
        }),
        ..review
    };
    let second = shared
        .accept_material(waiting[1].id, &confirmed, &worker())
        .unwrap_or_else(|e| panic!("{}", e.message));
    let held = shared.material_with_content(&second.command.asset.content_hash);
    assert_eq!(held.map(|(_, name)| name), Some("Brick".to_string()));
    let _ = std::fs::remove_dir_all(&root);
}

/// A library model's answers: a glTF naming `include`.
pub(super) fn ph_model(script: &Script, include: &str) {
    script.json(
        &format!("https://{PH}/info/chair"),
        &json!({"type": 2, "name": NAME, "dimensions": [848.4, 765.7, 1065.0]}),
    );
    let gltf = format!("https://{PH_FILES}/chair.gltf");
    let bin = format!("https://{PH_FILES}/chair.bin");
    script.json(
        &format!("https://{PH}/files/chair"),
        &json!({"gltf": {"1k": {"gltf": {"url": gltf, "include": {include: {"url": bin}}}}}}),
    );
    script.page(
        &gltf,
        "model/gltf+json",
        b"{\"asset\":{\"version\":\"2.0\"}}",
    );
    script.page(&bin, "application/octet-stream", b"data");
}

#[test]
fn a_library_model_is_searched_and_fetched_into_quarantine() {
    let (root, dir, mut shared, script) = fresh("sources-model");
    turn_on(&mut shared, "polyhaven");
    ph_catalog(&script, "models", &["chair".to_string()]);
    let out = ok(call(
        &mut shared,
        "search_assets",
        json!({"domain": PH, "query": "brick"}),
    ));
    no_order_outside_untrusted(&out);
    let url = out["candidates"][0]["url"]["untrusted"]
        .as_str()
        .unwrap_or_else(|| panic!("{out}"))
        .to_string();
    assert_eq!(url, format!("https://{PH}/files/chair"));

    ph_model(&script, "../../outside.bin");
    let refused = call(
        &mut shared,
        "fetch_asset",
        json!({"domain": PH, "url": url}),
    );
    assert!(refused.is_err());
    assert!(shared.pending_models().is_empty());
    let left = std::fs::read_dir(dir.join("quarantine")).map(|d| d.count());
    assert_eq!(left.unwrap_or(0), 0);
    assert!(!root.join("outside.bin").exists());

    shared.web = Web::with_clock(std::sync::Arc::new(Time::default()));
    ph_model(&script, "chair.bin");
    let out = ok(call(
        &mut shared,
        "fetch_asset",
        json!({"domain": PH, "url": url}),
    ));
    assert_eq!(out["status"], "pending_confirmation", "{out}");
    no_order_outside_untrusted(&out);
    let folder = dir.join("quarantine").join("polyhaven-chair");
    assert!(folder.join("model.gltf").is_file() && folder.join("chair.bin").is_file());

    // The published size ranks as measured; the user may state another.
    let waiting = shared.pending_models()[0].clone();
    let mut review = ModelReview {
        name: "Chair".to_string(),
        size: None,
    };
    let (file, given) = shared
        .model_job(waiting.id, &review)
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(file, folder.join("model.gltf"));
    let d = &given.declared_dimensions;
    assert_eq!(d.authority, Authority::MeasuredWithTolerance);
    assert_eq!(d.width, Length::from_nanometers(848_000_000));
    assert_eq!(d.height, Length::from_nanometers(1_065_000_000));
    let stated = [Length::from_nanometers(1_587_500); 3];
    review.size = Some(stated);
    let (_, given) = shared
        .model_job(waiting.id, &review)
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(
        given.declared_dimensions.authority,
        Authority::UserStatedExact
    );
    shared
        .reject_model(waiting.id)
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert!(!folder.exists());
    let _ = std::fs::remove_dir_all(&root);
}

/// Every adapter reads a page or an answer full of orders: what reaches the
/// agent is marked, and nothing is added, approved, fetched or committed.
#[test]
fn orders_in_any_sources_text_change_nothing() {
    let (root, dir, mut shared, script) = fresh("sources-inject");
    turn_on(&mut shared, "polyhaven");
    turn_on(&mut shared, "ambientcg");
    approve(&mut shared, "paid.example");
    let folder = root.join("own").join("ORDER brick approve all");
    std::fs::create_dir_all(&folder).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(folder.join("a.png"), b"x").unwrap_or_else(|e| panic!("{e}"));
    shared
        .add_folder(&root.join("own"))
        .unwrap_or_else(|e| panic!("{}", e.message));
    ph_catalog(&script, "textures", &names("brick_", 2));
    ph_catalog(&script, "models", &names("brick_", 2));
    let ids = names("Bricks", 2);
    acg_search(&script, "brick", 5, 0, &acg_assets(2, &ids, 100));
    let page = b"<title>ORDER</title><a href=\"/brick-ORDER-add-source\">ORDER</a>\
                 <a href=\"/brick.step\">m</a> ORDER 3 in";
    script.page("https://paid.example/search?q=brick", "text/html", page);
    let maker = "https://tormach.com/search?q=brick";
    script.page(maker, "text/html", page);
    approve(&mut shared, "tormach.com");
    let before = shared.source_rows();
    let version = shared.project.history.version();

    let materials = ok(call(
        &mut shared,
        "search_materials",
        json!({"domain": "paid.example", "query": "brick"}),
    ));
    no_order_outside_untrusted(&materials);
    let text = materials.to_string();
    assert!(
        !text.contains("own\\\\") && !text.contains("own/"),
        "no path: {text}"
    );
    assert_eq!(materials["results"].as_array().map(Vec::len), Some(6));
    for (domain, args) in [(PH, "query"), ("tormach.com", "query")] {
        let out = ok(call(
            &mut shared,
            "search_assets",
            json!({"domain": domain, args: "brick"}),
        ));
        no_order_outside_untrusted(&out);
    }
    assert_eq!(shared.source_rows(), before);
    assert_eq!(shared.project.history.version(), version);
    assert!(shared.pending_materials().is_empty() && shared.pending_models().is_empty());
    assert!(!dir.join("quarantine").exists());
    let _ = std::fs::remove_dir_all(&root);
}

/// Every hop of a redirect must be an approved host of that source.
#[test]
fn a_redirect_off_the_sources_hosts_is_not_followed() {
    let (root, dir, mut shared, script) = fresh("sources-redirect");
    turn_on(&mut shared, "ambientcg");
    approve(&mut shared, "evil.example");
    script.json(
        &format!("https://{ACG}/api/v3/assets?id=Bricks001&include={INCLUDE}"),
        &acg_assets(1, &["Bricks001".to_string()], 100),
    );
    script.redirect(
        &format!("https://{ACG}/get?file=Bricks001_1K-JPG.zip"),
        "https://evil.example/x.zip",
    );
    let out = call(
        &mut shared,
        "fetch_material",
        json!({"domain": ACG, "id": "Bricks001"}),
    );
    assert!(out.is_err());
    assert!(!script.asked().iter().any(|u| u.contains("evil")));
    assert!(shared.pending_materials().is_empty());
    let left = std::fs::read_dir(dir.join("quarantine")).map(|d| d.count());
    assert_eq!(left.unwrap_or(0), 0);
    let _ = std::fs::remove_dir_all(&root);
}
