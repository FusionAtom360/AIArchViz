//! IES light profiles in the package (T-643).

use super::*;

const PROFILE: &[u8] = b"TILT=NONE\n1 700 1 2 1 1 2 0 0 0 1 1 9\n0 90\n0\n1000 0\n";

fn hex() -> String {
    sha256_hex(PROFILE)
}

/// The shared document with its light's asset made a profile.
fn profiled(may_package: Option<bool>) -> Document {
    let mut doc = scene_doc();
    let asset = doc.assets.get_mut(&uid(17, 1)).unwrap_or_else(|| panic!());
    asset.kind = AssetKind::LightProfile;
    asset.content_hash =
        ContentHash::parse(&format!("sha256:{}", hex())).unwrap_or_else(|| panic!());
    asset.may_package = may_package;
    asset.license_class = LicenseClass::Commercial;
    doc
}

fn library(hash: &ContentHash) -> Option<Vec<u8>> {
    if hash.as_str() == format!("sha256:{}", hex()) {
        Some(PROFILE.to_vec())
    } else {
        scene_library(hash)
    }
}

fn entry(scene: &Value) -> Option<String> {
    scene["proposed_items"]
        .as_array()?
        .iter()
        .find(|i| i["field"] == "/light/ies")
        .and_then(|i| {
            Some(format!(
                "{}: {}",
                i["label"].as_str()?,
                i["proposed_display"].as_str()?
            ))
        })
}

#[test]
fn a_profile_that_may_be_packaged_is_a_listed_file() -> Result<(), SceneError> {
    let files = write_scene_package_with(&profiled(Some(true)), &library)?;
    let path = format!("assets/{}.ies", hex());
    assert_eq!(files.get(&path).map(Vec::as_slice), Some(PROFILE));
    let manifest = String::from_utf8_lossy(&files[MANIFEST_FILE]).into_owned();
    assert!(
        manifest.contains(&format!("{}  {path}\n", hex())),
        "{manifest}"
    );
    let scene = scene_json(&files);
    assert_eq!(
        scene["lights"][0]["ies"]["content_hash"],
        json!(format!("sha256:{}", hex()))
    );
    assert_eq!(entry(&scene), None);
    Ok(())
}

#[test]
fn one_that_may_not_has_no_file_and_is_listed() -> Result<(), SceneError> {
    for may_package in [None, Some(false)] {
        let files = write_scene_package_with(&profiled(may_package), &library)?;
        assert!(files.keys().all(|p| !p.ends_with(".ies")));
        let found = entry(&scene_json(&files)).unwrap_or_default();
        assert!(found.contains("Light without its profile"), "{found}");
    }
    Ok(())
}

#[test]
fn a_missing_or_changed_library_file_is_an_error() {
    let doc = profiled(Some(true));
    let missing = write_scene_package_with(&doc, &scene_library).err();
    assert!(
        matches!(
            missing,
            Some(SceneError::ProfileFile {
                problem: TextureFileProblem::Missing,
                ..
            })
        ),
        "{missing:?}"
    );
    let changed = write_scene_package_with(&doc, &|h| {
        library(h).map(|mut b| {
            b.push(b' ');
            b
        })
    })
    .err()
    .map(|e| e.to_string())
    .unwrap_or_default();
    assert!(
        changed.contains(&hex()) || changed.contains("hash"),
        "{changed}"
    );
}

#[test]
fn a_checked_profile_is_not_read_again() -> Result<(), SceneError> {
    let doc = profiled(Some(true));
    let checked = &mut Checked::default();
    let path = format!("assets/{}.ies", hex());
    let first = build_scene_package(&doc, &library, checked)?;
    assert_eq!(first.get(&path), Some(&Some(PROFILE.to_vec())));
    let second = build_scene_package(&doc, &library, checked)?;
    assert_eq!(second.get(&path), Some(&None));
    Ok(())
}

#[test]
fn only_a_turned_fixture_says_how_it_is_turned() -> Result<(), SceneError> {
    let mut doc = profiled(Some(true));
    let light = scene_json(&write_scene_package_with(&doc, &library)?)["lights"][0].clone();
    assert_eq!(light.get("quarter_turns"), None);
    for o in doc.occurrences.values_mut() {
        if let Placement::CeilingMounted { rotation, .. } | Placement::Floor { rotation, .. } =
            &mut o.placement
        {
            *rotation = QuarterTurns::new(1).unwrap_or_else(|| panic!());
        }
    }
    let light = scene_json(&write_scene_package_with(&doc, &library)?)["lights"][0].clone();
    assert_eq!(light.get("quarter_turns"), Some(&json!(1)));
    Ok(())
}
