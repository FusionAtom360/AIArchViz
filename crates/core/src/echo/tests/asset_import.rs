//! The echo text of an asset import says the fidelity, the license class and
//! whether the files go into a delivered package (T-333f (d); mockup 09).

use super::*;

fn model(asset: Asset) -> Action {
    Action::ImportModel(Box::new(ImportModel {
        name: "Bench".into(),
        declared_dimensions: DeclaredDimensions {
            width: l(48 * IN),
            depth: l(24 * IN),
            height: l(36 * IN),
            authority: Authority::ManufacturerSpec,
        },
        source: "maker".into(),
        asset,
    }))
}

fn material(asset: Asset) -> Action {
    Action::ImportMaterial(Box::new(ImportMaterial {
        name: "Ash".into(),
        tile_size: TileSize::square(l(24 * IN), Authority::ManufacturerSpec),
        asset,
        base_color: [200, 180, 150],
        category: None,
    }))
}

fn text(action: Action) -> String {
    let (doc, ..) = labeled_chain();
    echo(&doc, action).0
}

#[test]
fn a_model_import_says_its_fidelity_class_and_that_the_file_is_packaged() {
    assert_eq!(
        text(model(model_asset())),
        r#"Import model "Bench", 4'-0" wide, 2'-0" deep, 3'-0" high, fidelity Library, license "CC0 1.0" (public domain or CC0); its file goes into exports"#
    );
}

#[test]
fn a_model_import_says_when_the_file_stays_out_of_a_package() {
    let mut asset = model_asset();
    asset.fidelity = Fidelity::Exact;
    asset.license_class = LicenseClass::Commercial;
    asset.may_package = None;
    assert_eq!(
        text(model(asset)),
        r#"Import model "Bench", 4'-0" wide, 2'-0" deep, 3'-0" high, fidelity Exact, license "CC0 1.0" (commercial); its file stays out of exports (Proxy box)"#
    );
}

#[test]
fn a_material_import_says_its_fidelity_class_and_that_the_files_are_packaged() {
    assert_eq!(
        text(material(texture_set())),
        r#"Import material "Ash" with its textures, fidelity Library, tile size 2'-0", license "CC0 1.0" (public domain or CC0); its texture files go into exports"#
    );
}

#[test]
fn every_license_class_has_its_own_words() {
    let words = [
        (LicenseClass::PublicDomainCc0, "(public domain or CC0)"),
        (LicenseClass::Attribution, "(attribution)"),
        (LicenseClass::Commercial, "(commercial)"),
        (LicenseClass::Restricted, "(restricted)"),
        (LicenseClass::Unknown, "(unknown)"),
    ];
    for (class, want) in words {
        let mut asset = texture_set();
        asset.license_class = class;
        let said = text(material(asset));
        assert!(said.contains(want), "{said}");
    }
}
