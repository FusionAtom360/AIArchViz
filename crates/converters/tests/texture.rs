//! The texture converter through its sandbox (spec 10.3, 10.5, D-10; T-511).
//!
//! Every image here is made by these tests (System-generated, 10.4), except
//! the gate G-12 material, which stays outside the repository.

#![cfg(windows)]

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use archviz_converters::{
    FolderImport, FolderOutcome, Isolation, TextureConfig, TextureImportError, convert_map,
    import_texture_folder,
};
use archviz_core::{
    Authority, ColorSpace, Length, LicenseClass, MapKind, NormalConvention, TextureScale, TileSize,
    texture_set_problems,
};
use image::{ImageFormat, Luma, Rgb, RgbImage};

fn config() -> TextureConfig {
    let mut c = TextureConfig::discover();
    c.worker = PathBuf::from(env!("CARGO_BIN_EXE_archviz-texture-worker"));
    c
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-texture-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn save_rgb(path: &Path, w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 3]) {
    RgbImage::from_fn(w, h, |x, y| Rgb(f(x, y)))
        .save(path)
        .unwrap();
}

fn save_gray(path: &Path, w: u32, h: u32, value: u8) {
    image::GrayImage::from_fn(w, h, |_, _| Luma([value]))
        .save(path)
        .unwrap();
}

fn decode(png: &[u8]) -> image::DynamicImage {
    image::load_from_memory_with_format(png, ImageFormat::Png).unwrap()
}

fn tile(width_mm: i64, height_mm: i64) -> TileSize {
    TileSize {
        width: Length::from_millimeters(width_mm).unwrap(),
        height: Length::from_millimeters(height_mm).unwrap(),
        authority: Authority::MeasuredWithTolerance,
    }
}

fn request(tile_size: TileSize) -> FolderImport {
    FolderImport {
        tile_size,
        license_class: LicenseClass::Commercial,
        license: "Commercial License (Individual)".into(),
        may_package: Some(false),
        source_note: "bought from a texture library, receipt held by the owner".into(),
        normal_default: NormalConvention::OpenGl,
    }
}

/// A PNG that declares `w` x `h` one-bit gray pixels and holds all zeros:
/// a few hundred KB on disk, far more decoded.
fn bomb(path: &Path, w: u32, h: u32) {
    let mut enc = png::Encoder::new(BufWriter::new(File::create(path).unwrap()), w, h);
    enc.set_color(png::ColorType::Grayscale);
    enc.set_depth(png::BitDepth::One);
    enc.set_compression(png::Compression::Fast);
    let mut stream = enc.write_header().unwrap().into_stream_writer().unwrap();
    let row = vec![0u8; w.div_ceil(8) as usize];
    for _ in 0..h {
        stream.write_all(&row).unwrap();
    }
    stream.finish().unwrap();
}

#[test]
fn a_directx_normal_map_converts_to_the_expected_pixels() {
    let dir = scratch("dx");
    let path = dir.join("n.png");
    save_rgb(&path, 64, 64, |x, y| [(x * 4) as u8, (y * 4) as u8, 200]);
    let r = convert_map(&config(), MapKind::Normal, &path, NormalConvention::DirectX).unwrap();
    assert!(r.report.normal_converted);
    assert!(
        r.log
            .iter()
            .any(|l| l.contains("DirectX") && l.contains("OpenGL"))
    );
    assert_eq!(r.map.color_space, ColorSpace::Linear);
    let out = decode(&r.png).to_rgb8();
    assert_eq!(out.dimensions(), (64, 64));
    for (x, y, px) in out.enumerate_pixels() {
        assert_eq!(
            px.0,
            [(x * 4) as u8, 255 - (y * 4) as u8, 200],
            "({x}, {y})"
        );
    }
    assert_eq!(r.isolation, Isolation::AppContainer);
}

#[test]
fn an_opengl_normal_map_is_left_alone() {
    let dir = scratch("gl");
    let path = dir.join("n.png");
    save_rgb(&path, 32, 32, |x, y| [x as u8, y as u8, 255]);
    let r = convert_map(&config(), MapKind::Normal, &path, NormalConvention::OpenGl).unwrap();
    assert!(!r.report.normal_converted);
    let out = decode(&r.png).to_rgb8();
    assert_eq!(out.get_pixel(5, 9).0, [5, 9, 255]);
}

#[test]
fn a_map_is_resized_to_a_power_of_two_and_a_jpeg_base_color_gives_its_mean() {
    let dir = scratch("resize");
    let path = dir.join("c.jpg");
    save_rgb(&path, 300, 200, |_, _| [200, 100, 50]);
    let r = convert_map(
        &config(),
        MapKind::BaseColor,
        &path,
        NormalConvention::OpenGl,
    )
    .unwrap();
    assert_eq!(r.report.source, [300, 200]);
    assert_eq!(r.report.output, [256, 256]);
    assert_eq!((r.map.width_px, r.map.height_px), (256, 256));
    assert_eq!(r.map.color_space, ColorSpace::Srgb);
    let mean = r.report.mean.unwrap();
    for (got, want) in mean.iter().zip([200u8, 100, 50]) {
        assert!(got.abs_diff(want) <= 3, "{mean:?}");
    }
    assert!(r.report.seam_ppm < 5_000, "{}", r.report.seam_ppm);
    assert_eq!(decode(&r.png).to_rgb8().dimensions(), (256, 256));
}

#[test]
fn a_gradient_has_a_seam() {
    let dir = scratch("seam");
    let path = dir.join("c.png");
    save_rgb(&path, 64, 64, |x, _| [(x * 4) as u8; 3]);
    let r = convert_map(
        &config(),
        MapKind::BaseColor,
        &path,
        NormalConvention::OpenGl,
    )
    .unwrap();
    assert!(
        r.report.seam_ppm > archviz_core::SEAM_WARNING_PPM,
        "{}",
        r.report.seam_ppm
    );
}

#[test]
fn the_same_input_gives_the_same_bytes() {
    let dir = scratch("same");
    let path = dir.join("c.png");
    save_rgb(&path, 100, 60, |x, y| {
        [(x * 2) as u8, (y * 3) as u8, (x ^ y) as u8]
    });
    let a = convert_map(
        &config(),
        MapKind::BaseColor,
        &path,
        NormalConvention::OpenGl,
    )
    .unwrap();
    let b = convert_map(
        &config(),
        MapKind::BaseColor,
        &path,
        NormalConvention::OpenGl,
    )
    .unwrap();
    assert_eq!(a.png, b.png);
    assert_eq!(a.map.content_hash, b.map.content_hash);
}

#[test]
fn a_malformed_image_is_a_failed_import() {
    let dir = scratch("malformed");
    let junk = dir.join("junk.png");
    std::fs::write(&junk, b"this is not an image at all").unwrap();
    let empty = dir.join("empty.jpg");
    std::fs::write(&empty, b"").unwrap();
    // A real PNG cut off in the middle of its pixel data.
    let whole = dir.join("whole.png");
    save_rgb(&whole, 64, 64, |x, y| [x as u8, y as u8, 7]);
    let bytes = std::fs::read(&whole).unwrap();
    let cut = dir.join("cut.png");
    std::fs::write(&cut, &bytes[..bytes.len() / 2]).unwrap();
    for path in [&junk, &empty, &cut] {
        let started = Instant::now();
        let e = convert_map(
            &config(),
            MapKind::BaseColor,
            path,
            NormalConvention::OpenGl,
        )
        .unwrap_err();
        assert!(
            matches!(e, TextureImportError::Rejected(_)),
            "{path:?}: {e:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(30));
    }
}

#[test]
fn an_oversized_image_is_a_failed_import() {
    let dir = scratch("oversized");
    let path = dir.join("big.png");
    bomb(&path, 9000, 9000);
    let started = Instant::now();
    let e = convert_map(
        &config(),
        MapKind::Roughness,
        &path,
        NormalConvention::OpenGl,
    )
    .unwrap_err();
    assert!(
        matches!(&e, TextureImportError::Rejected(m) if m.contains("pixels")),
        "{e:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_decompression_bomb_is_a_failed_import() {
    let dir = scratch("bomb");
    let path = dir.join("bomb.png");
    bomb(&path, 60_000, 60_000);
    assert!(std::fs::metadata(&path).unwrap().len() < 16 * 1024 * 1024);
    let started = Instant::now();
    let e = convert_map(
        &config(),
        MapKind::BaseColor,
        &path,
        NormalConvention::OpenGl,
    )
    .unwrap_err();
    assert!(
        matches!(&e, TextureImportError::Rejected(m) if m.contains("pixels")),
        "{e:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_file_over_the_byte_cap_is_refused_before_it_is_read() {
    let dir = scratch("bytes");
    let path = dir.join("huge.jpg");
    let f = File::create(&path).unwrap();
    f.set_len(archviz_core::MAX_SOURCE_FILE_BYTES + 1).unwrap();
    assert_eq!(
        convert_map(
            &config(),
            MapKind::BaseColor,
            &path,
            NormalConvention::OpenGl
        ),
        Err(TextureImportError::InputTooLarge)
    );
}

#[test]
fn a_converter_that_runs_too_long_is_stopped_and_reported() {
    let dir = scratch("slow");
    let path = dir.join("c.png");
    save_rgb(&path, 4096, 4096, |x, y| [x as u8, y as u8, 0]); // far over 20 ms of work
    let mut c = config();
    c.limits.wall_time = Duration::from_millis(20);
    let started = Instant::now();
    assert_eq!(
        convert_map(&c, MapKind::BaseColor, &path, NormalConvention::OpenGl),
        Err(TextureImportError::TimedOut)
    );
    assert!(started.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_converter_that_runs_out_of_memory_is_a_failed_import() {
    let dir = scratch("memory");
    let path = dir.join("c.png");
    // Decoding 2048 x 2048 RGB takes 12 MiB, three times the limit.
    save_rgb(&path, 2048, 2048, |x, y| [x as u8, y as u8, 0]);
    let mut c = config();
    c.limits.memory_bytes = 4 * 1024 * 1024;
    let e = convert_map(&c, MapKind::BaseColor, &path, NormalConvention::OpenGl).err();
    assert!(
        matches!(
            e,
            Some(TextureImportError::ToolFailed { .. } | TextureImportError::Sandbox(_))
        ),
        "{e:?}"
    );
}

#[test]
fn a_missing_worker_and_a_missing_input_are_reported() {
    let dir = scratch("missing");
    let path = dir.join("c.png");
    save_rgb(&path, 8, 8, |_, _| [1, 2, 3]);
    let mut c = config();
    c.worker = dir.join("no-such-worker.exe");
    assert!(matches!(
        convert_map(&c, MapKind::BaseColor, &path, NormalConvention::OpenGl),
        Err(TextureImportError::WorkerMissing(_))
    ));
    assert!(matches!(
        convert_map(
            &config(),
            MapKind::BaseColor,
            &dir.join("absent.png"),
            NormalConvention::OpenGl
        ),
        Err(TextureImportError::Io(_))
    ));
}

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
        eprintln!("SKIPPED: the G-12 material is not at {}", dir.display());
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
