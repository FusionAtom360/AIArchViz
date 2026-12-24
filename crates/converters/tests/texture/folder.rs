//! The local-folder import through the texture converter.

use super::*;

/// A folder of maps named the way a library names them.
fn library_folder(name: &str, side: u32) -> PathBuf {
    let dir = scratch(name);
    save_rgb(&dir.join("Wood_BaseColor.jpg"), side, side, |_, _| {
        [150, 100, 60]
    });
    save_rgb(&dir.join("Wood_Normal.png"), side, side, |_, _| {
        [128, 128, 255]
    });
    save_gray(&dir.join("Wood_Roughness.jpg"), side, side, 90);
    save_gray(&dir.join("Wood_Metallic.jpg"), side, side, 0);
    save_gray(&dir.join("Wood_AmbientOcclusion.jpg"), side, side, 230);
    std::fs::write(dir.join("Wood_Displacement.tiff"), b"II*\0").unwrap();
    std::fs::write(dir.join("Wood.mtlx"), b"<materialx/>").unwrap();
    dir
}

#[test]
fn a_local_folder_imports_as_one_texture_set_stored_by_hash() {
    let dir = library_folder("folder", 100);
    let store = scratch("folder-store");
    let out = import_texture_folder(&config(), &dir, &request(tile(1000, 1000)), &store).unwrap();
    let FolderOutcome::Imported(set) = out else {
        panic!("{out:?}")
    };
    assert_eq!(set.scale, TextureScale::Exact);
    assert!(texture_set_problems(&set.asset).is_empty());
    assert_eq!(set.asset.maps.len(), 5);
    assert_eq!(set.asset.license_class, LicenseClass::Commercial);
    assert_eq!(set.asset.may_package, Some(false));
    assert_eq!(set.asset.license, "Commercial License (Individual)");
    assert!(
        set.asset
            .converter_log
            .iter()
            .any(|l| l.contains("bought from a texture library"))
    );
    // 100 px becomes 128 px, and each file is named by its content hash.
    for map in set.asset.maps.values() {
        assert_eq!((map.width_px, map.height_px), (128, 128));
        let hex = map.content_hash.as_str().strip_prefix("sha256:").unwrap();
        let stored = std::fs::read(store.join(format!("{hex}.png"))).unwrap();
        assert_eq!(decode(&stored).width(), 128);
    }
    assert_eq!(set.stored.len(), 5);
    // The TIFF height map and the MaterialX file are not PNG or JPEG.
    assert!(
        set.skipped
            .iter()
            .any(|s| s.contains("Wood_Displacement.tiff"))
    );
    assert!(set.skipped.iter().any(|s| s.contains("Wood.mtlx")));
    assert!(set.seam_warnings.is_empty());
}

#[test]
fn a_texture_aspect_within_two_percent_is_logged_and_beyond_it_downgrades() {
    let dir = library_folder("aspect", 100);
    let store = scratch("aspect-store");
    let near = import_texture_folder(&config(), &dir, &request(tile(1000, 1010)), &store).unwrap();
    let FolderOutcome::Imported(set) = near else {
        panic!("{near:?}")
    };
    assert!(matches!(set.scale, TextureScale::Logged { .. }));
    assert!(
        set.asset
            .converter_log
            .iter()
            .any(|l| l.contains("aspect differs"))
    );

    let far = import_texture_folder(&config(), &dir, &request(tile(1000, 1200)), &store).unwrap();
    let FolderOutcome::Downgraded { base_color, .. } = far else {
        panic!("{far:?}")
    };
    for (got, want) in base_color.iter().zip([150u8, 100, 60]) {
        assert!(got.abs_diff(want) <= 3, "{base_color:?}");
    }
}

#[test]
fn a_folder_with_a_bad_map_set_is_a_failed_import() {
    let store = scratch("bad-store");
    // No base color map.
    let dir = scratch("nobase");
    save_gray(&dir.join("Wood_Roughness.jpg"), 64, 64, 90);
    assert_eq!(
        import_texture_folder(&config(), &dir, &request(tile(1000, 1000)), &store),
        Err(TextureImportError::NoBaseColor)
    );
    // Two base color maps.
    let dir = library_folder("twobase", 64);
    save_rgb(&dir.join("Other_Albedo.png"), 64, 64, |_, _| [1, 2, 3]);
    assert_eq!(
        import_texture_folder(&config(), &dir, &request(tile(1000, 1000)), &store),
        Err(TextureImportError::AmbiguousMap(MapKind::BaseColor))
    );
    // A map with another pixel size than the base color.
    let dir = library_folder("sizes", 64);
    save_gray(&dir.join("Wood_Roughness.jpg"), 32, 32, 90);
    assert!(matches!(
        import_texture_folder(&config(), &dir, &request(tile(1000, 1000)), &store),
        Err(TextureImportError::SourceSizesDiffer {
            kind: MapKind::Roughness,
            ..
        })
    ));
    // One malformed map fails the whole import and stores nothing for it.
    let dir = library_folder("badmap", 64);
    std::fs::write(dir.join("Wood_Metallic.jpg"), b"junk").unwrap();
    let store = scratch("badmap-store");
    assert!(matches!(
        import_texture_folder(&config(), &dir, &request(tile(1000, 1000)), &store),
        Err(TextureImportError::Rejected(_))
    ));
    assert_eq!(std::fs::read_dir(&store).unwrap().count(), 0);
}

#[test]
fn a_texture_set_with_its_maps_in_subfolders_imports() {
    let dir = scratch("nested");
    std::fs::create_dir_all(dir.join("Color")).unwrap();
    std::fs::create_dir_all(dir.join("Data/Surface")).unwrap();
    save_rgb(&dir.join("Color/Wood_BaseColor.png"), 64, 64, |_, _| {
        [150, 100, 60]
    });
    save_rgb(&dir.join("Data/Wood_Normal.png"), 64, 64, |_, _| {
        [128, 128, 255]
    });
    save_gray(&dir.join("Data/Surface/Wood_Roughness.jpg"), 64, 64, 90);
    std::fs::write(dir.join("Data/Surface/readme.txt"), b"notes").unwrap();
    let store = scratch("nested-store");
    let out = import_texture_folder(&config(), &dir, &request(tile(1000, 1000)), &store).unwrap();
    let FolderOutcome::Imported(set) = out else {
        panic!("{out:?}")
    };
    assert_eq!(
        set.asset.maps.keys().copied().collect::<Vec<_>>(),
        [MapKind::BaseColor, MapKind::Normal, MapKind::Roughness]
    );
    assert_eq!(
        set.skipped,
        ["Data/Surface/readme.txt: not a texture map, so not imported"]
    );
}

#[test]
fn a_map_nearer_the_top_wins_over_one_deeper_down() {
    let dir = library_folder("nearer", 64);
    std::fs::create_dir_all(dir.join("previews")).unwrap();
    save_rgb(&dir.join("previews/Thumb_Color.png"), 32, 32, |_, _| {
        [1, 2, 3]
    });
    let store = scratch("nearer-store");
    let out = import_texture_folder(&config(), &dir, &request(tile(1000, 1000)), &store).unwrap();
    let FolderOutcome::Imported(set) = out else {
        panic!("{out:?}")
    };
    assert_eq!(set.asset.maps.len(), 5);
    assert!(set.skipped.contains(
        &"previews/Thumb_Color.png: not imported, a base_color map is nearer the top".to_string()
    ));
}

#[test]
fn two_maps_of_one_kind_at_the_same_depth_are_ambiguous() {
    let dir = scratch("twosets");
    for size in ["1K", "2K"] {
        std::fs::create_dir_all(dir.join(size)).unwrap();
        save_rgb(
            &dir.join(size).join("Wood_BaseColor.png"),
            16,
            16,
            |_, _| [1, 2, 3],
        );
    }
    let store = scratch("twosets-store");
    assert_eq!(
        import_texture_folder(&config(), &dir, &request(tile(1000, 1000)), &store),
        Err(TextureImportError::AmbiguousMap(MapKind::BaseColor))
    );
}

#[test]
fn a_directx_named_normal_map_is_converted_without_being_told() {
    let dir = scratch("dxname");
    save_rgb(&dir.join("Brick_BaseColor.png"), 16, 16, |_, _| [9, 9, 9]);
    save_rgb(&dir.join("Brick_NormalDX.png"), 16, 16, |_, _| {
        [128, 10, 255]
    });
    let store = scratch("dxname-store");
    let out = import_texture_folder(&config(), &dir, &request(tile(500, 500)), &store).unwrap();
    let FolderOutcome::Imported(set) = out else {
        panic!("{out:?}")
    };
    assert!(
        set.asset
            .converter_log
            .iter()
            .any(|l| l.contains("DirectX"))
    );
    let hex = set.asset.maps[&MapKind::Normal].content_hash.as_str()[7..].to_string();
    let stored = std::fs::read(store.join(format!("{hex}.png"))).unwrap();
    assert_eq!(decode(&stored).to_rgb8().get_pixel(3, 3).0, [128, 245, 255]);
}

/// Gate G-12: a Poliigon wood veneer, 2.5 m x 2.5 m, bought by the owner. It
/// stays out of the repository (its license forbids redistribution, 10.4).
/// Set `ARCHVIZ_G12_DIR` to the folder of its maps, or leave it in
/// `target/test/Poliigon_WoodVeneerOak_7760/4K`.
#[test]
fn the_g12_material_normalizes_to_its_declared_tile_size() {
    let dir = std::env::var_os("ARCHVIZ_G12_DIR").map_or_else(
        || {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/test/Poliigon_WoodVeneerOak_7760/4K")
        },
        PathBuf::from,
    );
    if !dir.is_dir() {
        eprintln!(
            "SKIPPED: the G-12 material is not at {}; set ARCHVIZ_G12_DIR",
            dir.display()
        );
        return;
    }
    let store = scratch("g12-store");
    let started = Instant::now();
    let out = import_texture_folder(&config(), &dir, &request(tile(2500, 2500)), &store).unwrap();
    let FolderOutcome::Imported(set) = out else {
        panic!("{out:?}")
    };
    println!(
        "G-12 imported in {:.1}s, {:?}",
        started.elapsed().as_secs_f32(),
        set.isolation
    );
    for (kind, map) in &set.asset.maps {
        println!(
            "G-12 {} {}x{} {}",
            kind.name(),
            map.width_px,
            map.height_px,
            map.content_hash.as_str()
        );
    }
    for line in &set.asset.converter_log {
        println!("G-12 log: {line}");
    }
    println!(
        "G-12 seam warnings: {:?}, skipped: {:?}",
        set.seam_warnings, set.skipped
    );
    assert_eq!(set.scale, TextureScale::Exact);
    assert!(texture_set_problems(&set.asset).is_empty());
    assert_eq!(set.asset.maps[&MapKind::BaseColor].width_px, 4096);
    assert_eq!(set.asset.maps[&MapKind::BaseColor].height_px, 4096);
    assert_eq!(set.isolation, Isolation::AppContainer);
}
