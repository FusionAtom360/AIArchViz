//! Asset and material thumbnails (spec 10.1, 10.3; T-570). Every image and
//! model here is made by these tests (System-generated, 10.4). The preview
//! tests run the built `archviz-texture-worker`.

#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use archviz_cli::thumbs::{
    LicenseMark, MAX_PREVIEW_BYTES, Subject, THUMBS_DIR, Thumbnail, ThumbnailQueue,
    ThumbnailRequest, Thumbnails, fetch_preview, material_request, model_request,
};
use archviz_converters::TextureConfig;
use archviz_core::{
    Asset, AssetKind, AssetProvenance, ContentHash, Fidelity, LicenseClass, MapKind, Material,
    ProxyValues, TextureMap, TileSize,
};
use archviz_export::sha256_hex;

use crate::acquire_materials::support::{approve, fresh, worker};
use files::{bomb, glb};

#[path = "thumbnails/files.rs"]
mod files;
#[path = "thumbnails/finish.rs"]
mod finish;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-thumbs-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("library")).unwrap();
    dir
}

fn thumbnails(project: &Path) -> Thumbnails {
    Thumbnails::new(project, worker())
}

/// Puts `bytes` into the library under its own hash.
fn put(project: &Path, bytes: &[u8], extension: &str) -> ContentHash {
    let hex = sha256_hex(bytes);
    std::fs::write(
        project.join("library").join(format!("{hex}.{extension}")),
        bytes,
    )
    .unwrap();
    ContentHash::parse(&format!("sha256:{hex}")).unwrap()
}

fn png(width: u32, height: u32, f: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_fn(width, height, |x, y| image::Rgb(f(x, y)))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

fn brick(x: u32, y: u32) -> [u8; 3] {
    if x % 16 < 2 || y % 8 < 2 {
        [200, 200, 190]
    } else {
        [150, 60, 40]
    }
}

fn proxy_request(color: [u8; 3], size: u32) -> ThumbnailRequest {
    ThumbnailRequest {
        subject: Subject::Proxy(ProxyValues::new(color, 500, 0).unwrap()),
        fidelity: Fidelity::Proxy,
        license: None,
        size,
    }
}

fn textured(base_color: ContentHash, size: u32) -> ThumbnailRequest {
    ThumbnailRequest {
        subject: Subject::Textured {
            base_color,
            tile: None,
            proxy: ProxyValues::default(),
        },
        fidelity: Fidelity::Library,
        license: None,
        size,
    }
}

fn model(hash: ContentHash, size: u32) -> ThumbnailRequest {
    ThumbnailRequest {
        subject: Subject::Model(hash),
        fidelity: Fidelity::Library,
        license: None,
        size,
    }
}

fn preview(bytes: Vec<u8>) -> ThumbnailRequest {
    ThumbnailRequest {
        subject: Subject::Preview(bytes.into()),
        fidelity: Fidelity::Library,
        license: None,
        size: 128,
    }
}

/// The names in the cache folder, sorted.
fn cached(project: &Path) -> Vec<String> {
    let dir = project.join("library").join(THUMBS_DIR);
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn assert_drawn(t: &Thumbnail, size: u32) {
    assert_eq!(t.placeholder, None);
    assert_shape(t, size);
}

fn assert_shape(t: &Thumbnail, size: u32) {
    assert_eq!(t.size, size);
    assert_eq!(t.rgba.len(), (size * size * 4) as usize);
    let back = image::load_from_memory_with_format(&t.png, image::ImageFormat::Png).unwrap();
    assert_eq!(back.to_rgba8().into_raw(), t.rgba);
}

fn pixel(t: &Thumbnail, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * t.size + x) * 4) as usize;
    t.rgba[at..at + 4].try_into().unwrap()
}

#[test]
fn a_proxy_sphere_is_lit_and_the_same_on_repeat_and_after_the_cache_is_deleted() {
    let dir = scratch("proxy");
    let thumbs = thumbnails(&dir);
    let request = proxy_request([200, 40, 40], 128);
    let first = thumbs.thumbnail(&request);
    assert_drawn(&first, 128);
    // Red sphere, lit from the upper left, on a neutral ground.
    let [r, g, b, a] = pixel(&first, 64, 64);
    assert!(r > g && r > b && a == 255, "{r} {g} {b}");
    assert!(pixel(&first, 44, 44)[0] > pixel(&first, 90, 90)[0]);
    let corner = pixel(&first, 2, 125);
    assert_eq!(corner[0], corner[1]);

    let name = cached(&dir);
    assert_eq!(name.len(), 1);
    let (hex, rest) = name[0].split_once('-').unwrap();
    assert_eq!(hex.len(), 64);
    assert!(hex.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(rest, "128.png");

    assert_eq!(thumbs.thumbnail(&request), first);
    std::fs::remove_dir_all(dir.join("library").join(THUMBS_DIR)).unwrap();
    assert_eq!(thumbs.thumbnail(&request), first);
    assert_eq!(cached(&dir), name);
}

#[test]
fn a_damaged_cache_file_is_drawn_again() {
    let dir = scratch("damaged");
    let thumbs = thumbnails(&dir);
    let request = proxy_request([10, 120, 200], 64);
    let first = thumbs.thumbnail(&request);
    let file = dir.join("library").join(THUMBS_DIR).join(&cached(&dir)[0]);
    for damage in [&b"not a png"[..], &first.png[..20], &png(8, 8, brick)] {
        std::fs::write(&file, damage).unwrap();
        assert_eq!(thumbs.thumbnail(&request), first);
        assert_eq!(std::fs::read(&file).unwrap(), first.png);
    }
}

#[test]
fn a_textured_material_shows_a_sphere_and_a_two_by_two_tile() {
    let dir = scratch("textured");
    let map = png(64, 64, |x, _| if x < 4 { [255; 3] } else { [20, 90, 20] });
    let hash = put(&dir, &map, "png");
    let thumbs = thumbnails(&dir);
    let first = thumbs.thumbnail(&textured(hash.clone(), 256));
    assert_drawn(&first, 256);
    // The right half holds the flat tile: the map's edge lines repeat twice
    // across it, so the pale line shows at its left side and at its middle.
    let pale = |x: u32| pixel(&first, x, 128)[0] > 150;
    let runs = (128..256).filter(|&x| pale(x) && !pale(x - 1)).count();
    assert_eq!(runs, 2);
    std::fs::remove_dir_all(dir.join("library").join(THUMBS_DIR)).unwrap();
    assert_eq!(thumbs.thumbnail(&textured(hash, 256)), first);
}

#[test]
fn a_model_is_drawn_from_its_stored_glb_and_the_same_on_repeat() {
    let dir = scratch("model");
    let tall = put(&dir, &glb([200, 200, 1000]), "glb");
    let wide = put(&dir, &glb([1000, 200, 200]), "glb");
    let thumbs = thumbnails(&dir);
    let a = thumbs.thumbnail(&model(tall.clone(), 128));
    let b = thumbs.thumbnail(&model(wide, 128));
    assert_drawn(&a, 128);
    assert_drawn(&b, 128);
    assert_ne!(a.rgba, b.rgba);
    // Orange box in the middle of the frame.
    let [r, _, blue, _] = pixel(&a, 64, 64);
    assert!(r > blue);
    std::fs::remove_dir_all(dir.join("library").join(THUMBS_DIR)).unwrap();
    assert_eq!(thumbs.thumbnail(&model(tall, 128)), a);
}

#[test]
fn every_fidelity_and_license_mark_shows_in_a_corner() {
    let dir = scratch("badges");
    let thumbs = thumbnails(&dir);
    let draw = |fidelity, license| {
        let mut request = proxy_request([90, 90, 90], 128);
        request.fidelity = fidelity;
        request.license = license;
        thumbs.thumbnail(&request)
    };
    use Fidelity::*;
    let fidelities = [Exact, Library, Generated, Proxy].map(|f| draw(f, None));
    for (i, a) in fidelities.iter().enumerate() {
        for b in &fidelities[i + 1..] {
            assert_ne!(pixel(a, 4, 4), pixel(b, 4, 4));
        }
    }
    let marks = [
        None,
        Some(LicenseMark::Unknown),
        Some(LicenseMark::Restricted),
    ]
    .map(|m| draw(Library, m));
    assert_ne!(pixel(&marks[0], 123, 4), pixel(&marks[1], 123, 4));
    assert_ne!(pixel(&marks[0], 123, 4), pixel(&marks[2], 123, 4));
    assert_ne!(pixel(&marks[1], 123, 4), pixel(&marks[2], 123, 4));
    assert_eq!(cached(&dir).len(), 6);
}

#[test]
fn a_missing_malformed_or_oversized_library_file_is_a_placeholder_with_a_reason() {
    let dir = scratch("bad");
    let thumbs = thumbnails(&dir);
    let absent = ContentHash::from_digest([7; 32]);
    let garbage = put(&dir, b"not a png at all", "png");
    let huge = put(&dir, &bomb(60_000, 60_000), "png");
    let wide = put(&dir, &bomb(8192, 8), "png");
    let cut = put(&dir, &png(64, 64, brick)[..60], "png");
    let bad_glb = put(&dir, b"glTF\x02\x00\x00\x00", "glb");
    // A file whose bytes are not the ones its name says.
    let changed = ContentHash::from_digest([9; 32]);
    let hex = changed.as_str().trim_start_matches("sha256:");
    std::fs::write(
        dir.join("library").join(format!("{hex}.png")),
        png(8, 8, brick),
    )
    .unwrap();

    let cases = [
        (textured(absent.clone(), 128), "not in the library"),
        (textured(garbage, 128), "not a PNG"),
        (textured(huge, 128), "pixels"),
        (textured(wide, 128), "larger than"),
        (textured(cut, 128), "cannot be decoded"),
        (textured(changed, 128), "changed"),
        (model(absent, 128), "not in the library"),
        (model(bad_glb, 128), "not a stored model"),
    ];
    for (request, why) in cases {
        let t = thumbs.thumbnail(&request);
        assert_shape(&t, 128);
        let reason = t.placeholder.unwrap_or_default();
        assert!(reason.contains(why), "{why:?} not in {reason:?}");
    }
    assert_eq!(cached(&dir), Vec::<String>::new(), "no placeholder is kept");
}

#[test]
fn a_download_preview_passes_the_texture_checks_before_it_is_drawn() {
    let dir = scratch("preview");
    let thumbs = thumbnails(&dir);
    let good = preview(png(96, 64, brick));
    let t = thumbs.thumbnail(&good);
    assert_drawn(&t, 128);
    assert_eq!(cached(&dir).len(), 1);
    assert_eq!(thumbs.thumbnail(&good), t);

    for (bytes, why) in [
        (b"<html>no</html>".to_vec(), "refused"),
        (bomb(60_000, 60_000), "refused"),
        (vec![0; MAX_PREVIEW_BYTES + 1], "too large"),
    ] {
        let t = thumbs.thumbnail(&preview(bytes));
        assert_shape(&t, 128);
        let reason = t.placeholder.unwrap_or_default();
        assert!(reason.contains(why), "{why:?} not in {reason:?}");
    }
    assert_eq!(cached(&dir).len(), 1);
}

#[test]
fn without_the_converter_a_preview_is_a_placeholder() {
    let dir = scratch("noworker");
    let mut config = TextureConfig::discover();
    config.worker = dir.join("absent.exe");
    let t = Thumbnails::new(&dir, config).thumbnail(&preview(png(8, 8, brick)));
    assert!(t.placeholder.unwrap_or_default().contains("not installed"));
}

#[test]
fn a_preview_is_fetched_only_from_an_approved_domain() {
    let (_, _, mut shared, script) = fresh("thumb-preview");
    let url = "https://lib.example/p/one.png";
    let body = png(32, 32, brick);
    script.page(url, "image/png", &body);
    assert!(fetch_preview(&mut shared, "lib.example", url).is_err());
    assert_eq!(script.asked(), Vec::<String>::new());
    approve(&mut shared, "lib.example");
    assert_eq!(
        fetch_preview(&mut shared, "lib.example", url).map_err(|e| e.message),
        Ok(body)
    );
    assert!(fetch_preview(&mut shared, "lib.example", "https://other.example/p.png").is_err());
    // A fetched preview is kept a day (T-574); another is asked for.
    let large = "https://lib.example/p/large.png";
    script.page(large, "image/png", &vec![0; MAX_PREVIEW_BYTES + 1]);
    assert!(fetch_preview(&mut shared, "lib.example", large).is_err());
}

fn texture_asset(maps_hash: ContentHash, license_class: LicenseClass) -> Asset {
    Asset {
        content_hash: ContentHash::from_digest([1; 32]),
        source_url: None,
        license: String::new(),
        fidelity: Fidelity::Library,
        converter_log: Vec::new(),
        license_class,
        license_override_note: None,
        may_package: None,
        provenance: AssetProvenance::default(),
        kind: AssetKind::TextureSet,
        maps: [(
            MapKind::BaseColor,
            TextureMap {
                content_hash: maps_hash,
                width_px: 64,
                height_px: 64,
                color_space: archviz_core::ColorSpace::Srgb,
            },
        )]
        .into(),
    }
}

#[test]
fn a_request_says_what_a_material_or_model_looks_like() {
    let map = ContentHash::from_digest([2; 32]);
    let asset = texture_asset(map.clone(), LicenseClass::Restricted);
    let tile: Option<TileSize> = None;
    let mut material = Material {
        name: "Oak".into(),
        asset: None,
        tile_size: tile,
        fidelity: Fidelity::Library,
        proxy: ProxyValues::default(),
        transparency: None,
        properties: Default::default(),
    };
    let r = material_request(&material, Some(&asset), 128);
    assert_eq!(
        r.subject,
        Subject::Textured {
            base_color: map,
            tile,
            proxy: material.proxy
        }
    );
    assert_eq!(r.license, Some(LicenseMark::Restricted));
    assert_eq!(r.fidelity, Fidelity::Library);

    // Downgraded or plain Proxy: the Proxy sphere.
    material.fidelity = Fidelity::Proxy;
    let r = material_request(&material, Some(&asset), 128);
    assert_eq!(r.subject, Subject::Proxy(material.proxy));
    let r = material_request(&material, None, 128);
    assert_eq!((r.license, r.fidelity), (None, Fidelity::Proxy));

    let mut stored = texture_asset(ContentHash::from_digest([3; 32]), LicenseClass::Unknown);
    stored.kind = AssetKind::Model;
    let r = model_request(&stored, 256);
    assert_eq!(r.subject, Subject::Model(stored.content_hash.clone()));
    assert_eq!(r.license, Some(LicenseMark::Unknown));
    assert_eq!(r.size, 256);
}

/// Done when 3: 500 thumbnails build in the background. The calling thread is
/// what draws frames, so what it spends in `submit` and `try_next` is what a
/// frame pays. Run with `--nocapture` for the numbers.
#[test]
fn five_hundred_thumbnails_build_without_holding_the_caller() {
    let dir = scratch("queue");
    let texture = put(&dir, &png(1024, 1024, brick), "png");
    let mesh = put(&dir, &glb([600, 400, 900]), "glb");
    let mut queue = ThumbnailQueue::new(thumbnails(&dir));
    let requests: Vec<ThumbnailRequest> = (0..500u32)
        .map(|i| {
            let [low, high] = [(i % 250) as u8, (i / 250) as u8];
            let mut r = match i % 50 {
                0 => textured(texture.clone(), 256),
                1 => model(mesh.clone(), 256),
                _ => proxy_request([low, high, 80], 128),
            };
            // Distinct cache entries, so every one is drawn.
            if i % 50 < 2 {
                r.size = 128 + i / 50 * 4 + i % 50;
            }
            r
        })
        .collect();

    let started = Instant::now();
    let mut longest = Duration::ZERO;
    let frame = Instant::now();
    for (ticket, request) in requests.into_iter().enumerate() {
        queue.submit(ticket as u64, request);
    }
    longest = longest.max(frame.elapsed());
    let submitted = frame.elapsed();

    let mut done = std::collections::BTreeSet::new();
    let mut frames = 0u32;
    while done.len() < 500 {
        let frame = Instant::now();
        // At most eight a frame, as a view would upload them.
        for _ in 0..8 {
            let Some((ticket, thumbnail)) = queue.try_next() else {
                break;
            };
            assert_eq!(thumbnail.placeholder, None, "ticket {ticket}");
            done.insert(ticket);
        }
        longest = longest.max(frame.elapsed());
        frames += 1;
        assert!(
            started.elapsed() < Duration::from_secs(300),
            "not finishing"
        );
        std::thread::sleep(Duration::from_millis(16));
    }
    assert_eq!(queue.pending(), 0);
    println!(
        "500 thumbnails: total {:?}, submit all {submitted:?}, longest frame {longest:?}, {frames} frames",
        started.elapsed()
    );
    // A generous bound: the machine that runs tests is busy.
    assert!(longest < Duration::from_millis(100), "{longest:?}");
    assert_eq!(cached(&dir).len(), 500);
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(48))]

    /// Whatever bytes a library file holds, the answer is an image, not a panic.
    #[test]
    fn no_file_content_panics(
        noise in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..400),
        at in 0usize..1500,
        value in proptest::prelude::any::<u8>(),
    ) {
        let dir = scratch("noise");
        let thumbs = thumbnails(&dir);
        let mut mesh = glb([100, 100, 100]);
        let at = at % mesh.len();
        mesh[at] = value;
        let mesh = put(&dir, &mesh, "glb");
        let image = put(&dir, &noise, "png");
        for request in [model(mesh, 64), textured(image, 64)] {
            let t = thumbs.thumbnail(&request);
            proptest::prop_assert_eq!(t.rgba.len(), 64 * 64 * 4);
        }
    }
}
