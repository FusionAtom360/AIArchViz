use super::*;

// Counterpart: the_four_fidelity_tiers_round_trip_by_name,
// declared_dimensions_carry_their_authority_and_the_type_its_source.

#[test]
fn a_material_carries_fidelity_and_a_missing_one_reads_as_proxy() {
    let m = material(Fidelity::Library, Some(tex_id()));
    let json = serde_json::to_string(&m).unwrap_or_default();
    assert!(json.contains(r#""fidelity":"library""#), "{json}");
    assert_eq!(serde_json::from_str::<Material>(&json).ok(), Some(m));
    // Proxy is the stored default: a material without textures is written
    // as it was before T-509.
    let proxy = material(Fidelity::Proxy, None);
    let json = serde_json::to_string(&proxy).unwrap_or_default();
    assert!(!json.contains("fidelity"), "{json}");
    let old = r#"{"name":"Oak","asset":null,"tile_size":null,"properties":{}}"#;
    let read: Material = serde_json::from_str(old).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(read.fidelity, Fidelity::Proxy);
}

#[test]
fn a_tile_size_is_a_width_and_height_with_an_authority() {
    let t = TileSize {
        width: len(48 * IN),
        height: len(8 * IN),
        authority: Authority::ManufacturerSpec,
    };
    let json = serde_json::to_string(&t).unwrap_or_default();
    assert_eq!(
        json,
        format!(
            r#"{{"width":{},"height":{},"authority":"manufacturer_spec"}}"#,
            48 * IN,
            8 * IN
        )
    );
    assert_eq!(serde_json::from_str::<TileSize>(&json).ok(), Some(t));
    let extra = r#"{"width":1,"height":1,"authority":"proposed_default","x":1}"#;
    assert!(serde_json::from_str::<TileSize>(extra).is_err());
}

#[test]
fn the_old_one_length_tile_size_reads_as_a_square_with_the_authority_of_its_source() {
    for (source, authority) in [
        ("user_stated", Authority::UserStatedExact),
        // A library-published size ranks as measured (D-11, 10.2).
        ("measured", Authority::MeasuredWithTolerance),
        ("imported", Authority::MeasuredWithTolerance),
        ("proposed", Authority::ProposedDefault),
        ("derived", Authority::MeshDerived),
    ] {
        let old = format!(r#"{{"value":{},"source":"{source}"}}"#, 12 * IN);
        let t: TileSize = serde_json::from_str(&old).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(t, TileSize::square(len(12 * IN), authority), "{source}");
    }
}

#[test]
fn a_texture_set_is_an_asset_kind_and_a_model_is_the_default() {
    let model: Asset = serde_json::from_str(&format!(
            r#"{{"content_hash":"sha256:{}","source_url":null,"license":"x","fidelity":"proxy","converter_log":[]}}"#,
            "a".repeat(64)
        ))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(model.kind, AssetKind::Model);
    assert!(model.maps.is_empty());
    let json = serde_json::to_string(&model).unwrap_or_default();
    assert!(!json.contains("kind") && !json.contains("maps"), "{json}");
    let set = texture_set();
    let json = serde_json::to_string(&set).unwrap_or_default();
    assert!(json.contains(r#""kind":"texture_set""#), "{json}");
    assert!(json.contains(r#""color_space":"srgb""#), "{json}");
    assert_eq!(serde_json::from_str::<Asset>(&json).ok(), Some(set));
}

#[test]
fn the_hash_of_a_texture_set_is_the_sha256_of_its_map_kinds_and_hashes() {
    // printf 'base_color:sha256:<64 c>\nnormal:sha256:<64 d>\n' | sha256sum
    assert_eq!(
        texture_set().content_hash.as_str(),
        "sha256:3057a948d936acb5fd882e1aaba0ca6ef6412a323d1d241a75823ddc8d8caf92"
    );
    let changed = with_maps(|m| {
        m.insert(MapKind::Normal, map('e', 1024, 512, ColorSpace::Linear));
    });
    assert_ne!(changed.content_hash, texture_set().content_hash);
}

// Counterpart: unknown_is_blocked_without_a_note and the three after it.

#[test]
fn an_unknown_texture_set_is_blocked_unless_the_user_recorded_a_note() {
    let mut set = texture_set();
    set.license_class = LicenseClass::Unknown;
    assert_eq!(check_license(&set), Err(LicenseBlocked));
    set.license_override_note = Some("bought from the supplier".into());
    assert_eq!(check_license(&set), Ok(()));
}

// Counterpart: a_permitted_model_exports_as_its_model and the five after.

#[test]
fn a_permitted_texture_set_exports_as_its_files() {
    let m = material(Fidelity::Library, Some(tex_id()));
    assert_eq!(
        material_package_form(&m, Some(&texture_set())),
        PackageForm::Model
    );
}

#[test]
fn a_material_without_an_asset_exports_its_proxy_values_with_no_reason() {
    let m = material(Fidelity::Proxy, None);
    assert_eq!(material_package_form(&m, None), PackageForm::Proxy(None));
}

#[test]
fn a_texture_set_that_may_not_be_packaged_falls_back_to_the_proxy_values() {
    let m = material(Fidelity::Library, Some(tex_id()));
    let mut set = texture_set();
    set.may_package = Some(false);
    assert_eq!(
        material_package_form(&m, Some(&set)),
        PackageForm::Proxy(Some(Reason::PackagingNotPermitted))
    );
    set.may_package = None;
    assert_eq!(
        material_package_form(&m, Some(&set)),
        PackageForm::Proxy(Some(Reason::PackagingUnknown))
    );
}

#[test]
fn a_restricted_or_blocked_texture_set_falls_back_even_when_marked_permitted() {
    let m = material(Fidelity::Library, Some(tex_id()));
    let mut set = texture_set();
    set.license_class = LicenseClass::Restricted;
    assert_eq!(
        material_package_form(&m, Some(&set)),
        PackageForm::Proxy(Some(Reason::LicenseRestricted))
    );
    set.license_class = LicenseClass::Unknown;
    assert_eq!(
        material_package_form(&m, Some(&set)),
        PackageForm::Proxy(Some(Reason::LicenseUnknown))
    );
    set.license_override_note = Some("approved".into());
    assert_eq!(material_package_form(&m, Some(&set)), PackageForm::Model);
}

#[test]
fn a_material_downgraded_to_proxy_exports_its_proxy_values_whatever_its_asset() {
    let m = material(Fidelity::Proxy, Some(tex_id()));
    assert_eq!(
        material_package_form(&m, Some(&texture_set())),
        PackageForm::Proxy(None)
    );
}
