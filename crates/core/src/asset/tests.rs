use super::*;
use crate::document::{AssetKind, AssetProvenance, Authority, ContentHash, Fidelity, VariantSlot};
use crate::items::proxy_box;
use crate::items::tests::{BOX, IN, base, floor, len, put, uid as kind_uid};
use proptest::prelude::*;

fn uid(n: u8) -> Uuid {
    kind_uid(40, n)
}

fn opt() -> Uuid {
    uid(2)
}

fn asset(class: LicenseClass, note: Option<&str>, may_package: Option<bool>) -> Asset {
    Asset {
        content_hash: ContentHash::parse(&format!("sha256:{}", "a".repeat(64)))
            .unwrap_or_else(|| unreachable!()),
        source_url: None,
        license: "test".into(),
        fidelity: Fidelity::Library,
        converter_log: vec![],
        license_class: class,
        license_override_note: note.map(Into::into),
        may_package,
        provenance: AssetProvenance::default(),
        kind: AssetKind::Model,
        maps: BTreeMap::new(),
    }
}

fn dims(w: i64, d: i64, h: i64) -> DeclaredDimensions {
    DeclaredDimensions {
        width: len(w),
        depth: len(d),
        height: len(h),
        authority: Authority::ManufacturerSpec,
    }
}

// ---- Fidelity tiers, declared dimensions with source, provenance ----

#[test]
fn the_four_fidelity_tiers_round_trip_by_name() {
    for (tier, name) in [
        (Fidelity::Exact, "exact"),
        (Fidelity::Library, "library"),
        (Fidelity::Generated, "generated"),
        (Fidelity::Proxy, "proxy"),
    ] {
        let json = serde_json::to_string(&tier).unwrap_or_default();
        assert_eq!(json, format!("\"{name}\""));
        assert_eq!(serde_json::from_str::<Fidelity>(&json).ok(), Some(tier));
    }
}

#[test]
fn declared_dimensions_carry_their_authority_and_the_type_its_source() {
    let mut t = proxy_box(
        "Lathe",
        len(48 * IN),
        len(24 * IN),
        len(40 * IN),
        Authority::ManufacturerSpec,
    );
    t.source = "https://example.com/lathe-spec.pdf".into();
    let v = serde_json::to_value(&t).unwrap_or_default();
    assert_eq!(v["declared_dimensions"]["authority"], "manufacturer_spec");
    assert_eq!(v["source"], "https://example.com/lathe-spec.pdf");
}

#[test]
fn provenance_and_license_fields_round_trip_and_default_when_absent() {
    let mut a = asset(LicenseClass::Attribution, None, Some(true));
    a.provenance = AssetProvenance {
        source_urls: vec!["https://example.com/a".into()],
        generator: Some("triposr 0.1".into()),
        seed: Some(7),
        input_hash: ContentHash::parse(&format!("sha256:{}", "b".repeat(64))),
    };
    let json = serde_json::to_string(&a).unwrap_or_default();
    assert_eq!(serde_json::from_str::<Asset>(&json).ok(), Some(a));
    // A file written before T-501 has none of the new fields.
    let old = format!(
        r#"{{"content_hash":"sha256:{}","source_url":null,"license":"x","fidelity":"proxy","converter_log":[]}}"#,
        "c".repeat(64)
    );
    let a: Asset = serde_json::from_str(&old).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(a.license_class, LicenseClass::Unknown);
    assert_eq!(a.license_override_note, None);
    assert_eq!(a.may_package, None);
    assert_eq!(a.provenance, AssetProvenance::default());
}

// ---- License classes ----

#[test]
fn unknown_is_blocked_without_a_note() {
    for note in [None, Some(""), Some("   ")] {
        let a = asset(LicenseClass::Unknown, note, Some(true));
        assert_eq!(check_license(&a), Err(LicenseBlocked), "note {note:?}");
    }
}

#[test]
fn unknown_is_allowed_with_a_recorded_note() {
    let a = asset(
        LicenseClass::Unknown,
        Some("owner confirmed by email 2026-12-01"),
        None,
    );
    assert_eq!(check_license(&a), Ok(()));
}

#[test]
fn every_other_class_is_allowed() {
    for c in [
        LicenseClass::PublicDomainCc0,
        LicenseClass::Attribution,
        LicenseClass::Commercial,
        LicenseClass::Restricted,
    ] {
        assert_eq!(check_license(&asset(c, None, None)), Ok(()), "{c:?}");
    }
}

// ---- Packaging permission ----

#[test]
fn a_permitted_model_exports_as_its_model() {
    let a = asset(LicenseClass::PublicDomainCc0, None, Some(true));
    assert_eq!(package_form(Some(&a)), PackageForm::Model);
}

#[test]
fn a_type_without_a_model_exports_its_proxy_box_with_no_reason() {
    assert_eq!(package_form(None), PackageForm::Proxy(None));
}

#[test]
fn a_model_that_may_not_be_packaged_falls_back_to_the_proxy_box() {
    let a = asset(LicenseClass::Commercial, None, Some(false));
    assert_eq!(
        package_form(Some(&a)),
        PackageForm::Proxy(Some(Reason::PackagingNotPermitted))
    );
}

#[test]
fn unknown_packaging_permission_falls_back_to_the_proxy_box() {
    let a = asset(LicenseClass::Attribution, None, None);
    assert_eq!(
        package_form(Some(&a)),
        PackageForm::Proxy(Some(Reason::PackagingUnknown))
    );
}

#[test]
fn a_restricted_model_falls_back_even_when_packaging_is_marked_permitted() {
    let a = asset(LicenseClass::Restricted, None, Some(true));
    assert_eq!(
        package_form(Some(&a)),
        PackageForm::Proxy(Some(Reason::LicenseRestricted))
    );
}

#[test]
fn an_unknown_class_falls_back_unless_the_user_recorded_a_note() {
    let blocked = asset(LicenseClass::Unknown, None, Some(true));
    assert_eq!(
        package_form(Some(&blocked)),
        PackageForm::Proxy(Some(Reason::LicenseUnknown))
    );
    let noted = asset(LicenseClass::Unknown, Some("approved"), Some(true));
    assert_eq!(package_form(Some(&noted)), PackageForm::Model);
}

// ---- Normalization ----

fn ratio(n: i64, d: i64) -> Ratio {
    Ratio {
        numerator: n,
        denominator: d,
    }
}

#[test]
fn equal_ratios_are_a_free_uniform_scale() {
    // 2 : 1 on every axis, in different reduced forms.
    let mesh = [len(1000), len(500), len(250)];
    let declared = [len(2000), len(1000), len(500)];
    match normalize(mesh, declared) {
        Ok(Scale::Uniform(r)) => {
            for (m, d) in mesh.iter().zip(declared) {
                assert_eq!(
                    i128::from(m.nanometers()) * i128::from(r.numerator),
                    i128::from(d.nanometers()) * i128::from(r.denominator)
                );
            }
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(Scale::Uniform(ratio(2, 1)).log_entry(), None);
}

#[test]
fn a_non_uniform_scale_of_exactly_two_percent_is_permitted_and_logged() {
    // Axis ratios 1 and 1.02: max over min is exactly 102/100.
    let mesh = [len(1_000_000), len(1_000_000), len(1_000_000)];
    let declared = [len(1_000_000), len(1_020_000), len(1_000_000)];
    let s = normalize(mesh, declared).unwrap_or_else(|e| panic!("{e}"));
    match s {
        Scale::NonUniform {
            axes,
            deviation_ppm,
        } => {
            assert_eq!(deviation_ppm, 20_000);
            assert_eq!(axes[1], ratio(1_020_000, 1_000_000));
        }
        other => panic!("{other:?}"),
    }
    let log = s.log_entry().unwrap_or_default();
    assert!(
        log.contains("non-uniform") && log.contains("2.0000%"),
        "{log}"
    );
}

#[test]
fn a_non_uniform_scale_just_beyond_two_percent_is_rejected() {
    let mesh = [len(1_000_000), len(1_000_000), len(1_000_000)];
    let declared = [len(1_000_000), len(1_020_001), len(1_000_000)];
    assert_eq!(
        normalize(mesh, declared),
        Err(NormalizeError::BeyondTolerance {
            deviation_ppm: 20_001
        })
    );
}

#[test]
fn a_wildly_different_aspect_is_rejected_not_downgraded() {
    let mesh = [len(1000), len(1000), len(1000)];
    let declared = [len(1000), len(2000), len(1000)];
    assert!(matches!(
        normalize(mesh, declared),
        Err(NormalizeError::BeyondTolerance { .. })
    ));
}

#[test]
fn a_zero_or_negative_extent_is_refused() {
    let ok = [len(10), len(10), len(10)];
    for bad in [[len(0), len(10), len(10)], [len(10), len(-1), len(10)]] {
        assert_eq!(normalize(bad, ok), Err(NormalizeError::NotPositive));
        assert_eq!(normalize(ok, bad), Err(NormalizeError::NotPositive));
    }
}

#[test]
fn extents_beyond_the_integer_range_are_an_error_not_a_panic() {
    let big = [len(i64::MAX), len(i64::MAX), len(i64::MAX - 1)];
    let r = normalize(big, big);
    assert!(r.is_ok() || r == Err(NormalizeError::Overflow), "{r:?}");
}

proptest! {
    /// A mesh scaled by any whole factor normalizes uniformly, and every
    /// result reproduces the declared extents exactly.
    #[test]
    fn normalization_reproduces_the_declared_extents(
        m in prop::array::uniform3(1i64..1_000_000_000),
        d in prop::array::uniform3(1i64..1_000_000_000),
        k in 1i64..1000,
    ) {
        let mesh = m.map(len);
        let scaled = m.map(|v| len(v * k));
        prop_assert!(matches!(normalize(mesh, scaled), Ok(Scale::Uniform(_))));
        if let Ok(s) = normalize(mesh, d.map(len)) {
            let axes = match s {
                Scale::Uniform(r) => [r; 3],
                Scale::NonUniform { axes, deviation_ppm } => {
                    prop_assert!(deviation_ppm <= 20_000);
                    axes
                }
            };
            for i in 0..3 {
                prop_assert_eq!(
                    i128::from(m[i]) * i128::from(axes[i].numerator),
                    i128::from(d[i]) * i128::from(axes[i].denominator)
                );
            }
        }
    }
}

// ---- Materials and texture sets (T-509). Each test names its T-501
// counterpart above. ----

fn hash_of(c: char) -> ContentHash {
    ContentHash::parse(&format!("sha256:{}", c.to_string().repeat(64)))
        .unwrap_or_else(|| unreachable!())
}

fn map(c: char, w: u32, h: u32, color_space: ColorSpace) -> TextureMap {
    TextureMap {
        content_hash: hash_of(c),
        width_px: w,
        height_px: h,
        color_space,
    }
}

/// A texture set of base color (sRGB) and normal (linear) maps, 1024 x
/// 512, with a correct content hash.
fn texture_set() -> Asset {
    let maps: BTreeMap<MapKind, TextureMap> = [
        (MapKind::BaseColor, map('c', 1024, 512, ColorSpace::Srgb)),
        (MapKind::Normal, map('d', 1024, 512, ColorSpace::Linear)),
    ]
    .into();
    let mut a = asset(LicenseClass::PublicDomainCc0, None, Some(true));
    a.content_hash = texture_set_hash(&maps);
    a.kind = AssetKind::TextureSet;
    a.maps = maps;
    a
}

fn with_maps(f: impl FnOnce(&mut BTreeMap<MapKind, TextureMap>)) -> Asset {
    let mut a = texture_set();
    f(&mut a.maps);
    a.content_hash = texture_set_hash(&a.maps);
    a
}

fn material(fidelity: Fidelity, asset: Option<Uuid>) -> Material {
    Material {
        name: "Oak".into(),
        asset,
        tile_size: Some(TileSize::square(len(24 * IN), Authority::ManufacturerSpec)),
        fidelity,
        proxy: Default::default(),
        transparency: None,
        properties: Default::default(),
    }
}

fn tex_id() -> Uuid {
    uid(60)
}

fn mat_id() -> Uuid {
    uid(61)
}

/// The base document with a texture set and one material that names it.
fn tex_doc(material: Material, set: Asset) -> Document {
    let mut doc = base();
    doc.assets.insert(tex_id(), set);
    doc.materials.insert(mat_id(), material);
    doc
}

mod normalize;
mod slots;
mod textures;
mod tiles;
