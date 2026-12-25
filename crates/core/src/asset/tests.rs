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

/// DEC-140: an Unknown license is not blocked; only packaging permission
/// decides the form.
#[test]
fn an_unknown_class_follows_the_packaging_permission_without_a_note() {
    let permitted = asset(LicenseClass::Unknown, None, Some(true));
    assert_eq!(package_form(Some(&permitted)), PackageForm::Model);
    let unknown = asset(LicenseClass::Unknown, None, None);
    assert_eq!(
        package_form(Some(&unknown)),
        PackageForm::Proxy(Some(Reason::PackagingUnknown))
    );
}

// ---- Scaling a generated mesh ----

fn ratio(n: i64, d: i64) -> Ratio {
    Ratio {
        numerator: n,
        denominator: d,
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
