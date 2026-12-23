//! The material generator adapter (spec 10.2, 10.6; T-515). Its output goes
//! through the real texture converter (T-511).
//!
//! Every image here is made by these tests (System-generated, 10.4).

#![cfg(windows)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::PathBuf;

use archviz_converters::{
    GeneratedMaterial, GeneratorId, HostedMaterialGenerator, LocalMaterialConfig,
    LocalMaterialGenerator, Locality, MaterialGenerateError, MaterialGenerator, MaterialInput,
    MaterialSource, TextureConfig, TextureImportError, generate_material, sha256_content_hash,
};
use archviz_core::{
    AssetKind, Authority, Fidelity, Length, LicenseClass, MapKind, PackageForm, TileSize,
    package_form, texture_set_problems,
};
use image::{DynamicImage, GrayImage, ImageFormat, Luma, Rgb, RgbImage};

/// A length that is on no 1/16 in step: it must survive unrounded.
const ODD_NM: i64 = 1_234_567_891;

fn config() -> TextureConfig {
    let mut c = TextureConfig::discover();
    c.worker = PathBuf::from(env!("CARGO_BIN_EXE_archviz-texture-worker"));
    c
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-matgen-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn encode(image: DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, format).unwrap();
    out.into_inner()
}

fn rgb(w: u32, h: u32, color: [u8; 3]) -> DynamicImage {
    DynamicImage::ImageRgb8(RgbImage::from_pixel(w, h, Rgb(color)))
}

fn gray(w: u32, h: u32, value: u8) -> DynamicImage {
    DynamicImage::ImageLuma8(GrayImage::from_pixel(w, h, Luma([value])))
}

fn maps(w: u32, h: u32) -> BTreeMap<MapKind, Vec<u8>> {
    [
        (MapKind::BaseColor, rgb(w, h, [120, 80, 40])),
        (MapKind::Normal, rgb(w, h, [128, 128, 255])),
        (MapKind::Height, gray(w, h, 100)),
        (MapKind::Roughness, gray(w, h, 200)),
        (MapKind::Metallic, gray(w, h, 0)),
    ]
    .into_iter()
    .map(|(kind, image)| (kind, encode(image, ImageFormat::Png)))
    .collect()
}

struct Fake {
    reply: BTreeMap<MapKind, Vec<u8>>,
    seen: RefCell<Vec<(MaterialSource, u64)>>,
}

impl Fake {
    fn new(reply: BTreeMap<MapKind, Vec<u8>>) -> Fake {
        Fake {
            reply,
            seen: RefCell::new(Vec::new()),
        }
    }

    fn ok() -> Fake {
        Fake::new(maps(64, 64))
    }
}

impl MaterialGenerator for Fake {
    fn id(&self) -> GeneratorId {
        GeneratorId {
            model: "Fake".into(),
            version: "1.0".into(),
        }
    }
    fn locality(&self) -> Locality {
        Locality::Local
    }
    fn generate(
        &self,
        source: &MaterialSource,
        seed: u64,
    ) -> Result<BTreeMap<MapKind, Vec<u8>>, MaterialGenerateError> {
        self.seen.borrow_mut().push((source.clone(), seed));
        Ok(self.reply.clone())
    }
}

fn photo(w: u32, h: u32) -> Vec<u8> {
    encode(rgb(w, h, [90, 60, 30]), ImageFormat::Jpeg)
}

fn input(source: MaterialSource) -> MaterialInput {
    MaterialInput {
        source,
        tile_size: Length::from_nanometers(ODD_NM),
        seed: 7,
        source_urls: vec!["https://example.com/sample".into()],
    }
}

fn prompt(text: &str) -> MaterialInput {
    input(MaterialSource::Prompt(text.into()))
}

fn run(
    generator: &Fake,
    input: &MaterialInput,
    name: &str,
) -> Result<GeneratedMaterial, MaterialGenerateError> {
    generate_material(generator, &config(), input, &scratch(name))
}

fn exact_tile() -> TileSize {
    TileSize::square(Length::from_nanometers(ODD_NM), Authority::UserStatedExact)
}

#[test]
fn a_photo_and_its_dimension_give_a_material_of_exactly_that_tile_size() {
    let original = photo(300, 300);
    let fake = Fake::ok();
    let m = run(
        &fake,
        &input(MaterialSource::Photo(original.clone())),
        "photo",
    )
    .unwrap();

    assert_eq!(m.tile_size, exact_tile());
    assert_eq!(m.asset.fidelity, Fidelity::Generated);
    assert_eq!(m.asset.kind, AssetKind::TextureSet);
    assert_eq!(m.asset.maps.len(), 5);
    assert_eq!(texture_set_problems(&m.asset), Vec::new());
    assert_eq!(m.stored.len(), 5);
    assert!(m.stored.iter().all(|p| p.exists()));
    assert_eq!(m.base_color, [120, 80, 40]);

    let p = &m.asset.provenance;
    assert_eq!(p.generator.as_deref(), Some("Fake 1.0"));
    assert_eq!(p.seed, Some(7));
    // The hash is of the user's own file, not of what the generator was given.
    assert_eq!(p.input_hash, Some(sha256_content_hash(&original)));
    assert_eq!(
        p.source_urls,
        vec!["https://example.com/sample".to_string()]
    );

    // The generator gets the photo re-encoded by the sandboxed converter.
    let seen = fake.seen.borrow();
    let (MaterialSource::Photo(given), 7) = &seen[0] else {
        panic!("{seen:?}");
    };
    assert!(given.starts_with(b"\x89PNG"));
}

#[test]
fn a_generated_material_is_marked_and_stays_out_of_a_package() {
    let m = run(&Fake::ok(), &prompt("oak veneer"), "mark").unwrap();
    assert_eq!(m.asset.license_class, LicenseClass::Unknown);
    assert_eq!(m.asset.may_package, None);
    assert!(matches!(
        package_form(Some(&m.asset)),
        PackageForm::Proxy(Some(_))
    ));
    let log = m.asset.converter_log.join("\n");
    assert!(log.contains("generated by Fake 1.0 (seed 7)"), "{log}");
    assert!(
        log.contains("features inside the tile is not verified"),
        "{log}"
    );
}

#[test]
fn a_text_prompt_and_a_stated_tile_size_give_a_material() {
    let fake = Fake::ok();
    let m = run(&fake, &prompt("  red brick wall "), "prompt").unwrap();
    assert_eq!(m.tile_size, exact_tile());
    assert_eq!(
        m.asset.provenance.input_hash,
        Some(sha256_content_hash(b"red brick wall"))
    );
    assert!(m.asset.converter_log.join("\n").contains("a text prompt"));
    assert_eq!(
        fake.seen.borrow()[0].0,
        MaterialSource::Prompt("red brick wall".into())
    );
}

#[test]
fn the_same_input_gives_the_same_material() {
    let a = run(&Fake::ok(), &prompt("brick"), "same-a").unwrap();
    let b = run(&Fake::ok(), &prompt("brick"), "same-b").unwrap();
    assert_eq!(a.asset, b.asset);
}

#[test]
fn a_photo_more_than_2_percent_from_square_is_refused() {
    let fake = Fake::ok();
    let wide = input(MaterialSource::Photo(photo(300, 280)));
    assert_eq!(
        run(&fake, &wide, "wide").unwrap_err(),
        MaterialGenerateError::PhotoNotSquare {
            width_px: 300,
            height_px: 280
        }
    );
    assert!(fake.seen.borrow().is_empty());
    let near = input(MaterialSource::Photo(photo(303, 300)));
    assert!(run(&fake, &near, "near").is_ok());
}

#[test]
fn a_bad_input_is_refused_before_the_generator_runs() {
    let fake = Fake::ok();
    let mut zero = prompt("brick");
    zero.tile_size = Length::from_nanometers(0);
    let mut negative = prompt("brick");
    negative.tile_size = Length::from_nanometers(-1);
    let long = "a".repeat(201);
    for bad in [
        zero,
        negative,
        prompt("   "),
        prompt(&long),
        prompt("brick\u{0}"),
        input(MaterialSource::Photo(Vec::new())),
        input(MaterialSource::Photo(b"GIF89a....".to_vec())),
    ] {
        let e = run(&fake, &bad, "bad").unwrap_err();
        assert!(
            matches!(e, MaterialGenerateError::InvalidInput(_)),
            "{bad:?}: {e:?}"
        );
    }
    // A file that says it is a PNG and is not one fails in the sandbox.
    let broken = input(MaterialSource::Photo(b"\x89PNG\r\n\x1a\nnonsense".to_vec()));
    assert!(matches!(
        run(&fake, &broken, "broken"),
        Err(MaterialGenerateError::Import(_))
    ));
    assert!(fake.seen.borrow().is_empty());
}

#[test]
fn output_the_converter_rejects_is_a_failed_generation_and_stores_nothing() {
    let mut no_base = maps(64, 64);
    no_base.remove(&MapKind::BaseColor);
    let mut garbage = maps(64, 64);
    garbage.insert(MapKind::Normal, b"not a png".to_vec());
    for (name, reply) in [("nobase", no_base), ("garbage", garbage)] {
        let store = scratch(name);
        let e =
            generate_material(&Fake::new(reply), &config(), &prompt("brick"), &store).unwrap_err();
        assert!(
            matches!(e, MaterialGenerateError::Import(_)),
            "{name}: {e:?}"
        );
        assert_eq!(std::fs::read_dir(&store).unwrap().count(), 0, "{name}");
    }
    assert_eq!(
        run(&Fake::new(BTreeMap::new()), &prompt("brick"), "none").unwrap_err(),
        MaterialGenerateError::Import(TextureImportError::NoBaseColor)
    );
    // Maps that are not square cannot span a square tile.
    assert_eq!(
        run(&Fake::new(maps(64, 32)), &prompt("brick"), "flat").unwrap_err(),
        MaterialGenerateError::OutputNotSquare
    );
}

#[test]
fn the_hosted_stub_sends_nothing_and_makes_nothing() {
    let hosted = HostedMaterialGenerator::new("example-provider");
    assert_eq!(hosted.locality(), Locality::Hosted);
    let e =
        generate_material(&hosted, &config(), &prompt("brick"), &scratch("hosted")).unwrap_err();
    assert_eq!(e, MaterialGenerateError::HostedNotConfigured);
}

/// The real model on the GPU. Set `ARCHVIZ_MATERIAL_PYTHON` and
/// `ARCHVIZ_MATERIAL_MODEL_DIR`. Without them it says so and passes.
#[test]
fn the_real_model_makes_a_material_from_a_prompt_and_from_an_image() {
    let Some(local) = LocalMaterialConfig::from_env() else {
        eprintln!("SKIPPED: set ARCHVIZ_MATERIAL_PYTHON and ARCHVIZ_MATERIAL_MODEL_DIR");
        return;
    };
    let generator = LocalMaterialGenerator::new(local);
    let store = scratch("real");
    let tile = Length::from_nanometers(1_219_200_000); // 48 in
    let mut request = prompt("red brick wall");
    request.tile_size = tile;
    request.seed = 42;
    let started = std::time::Instant::now();
    let first = generate_material(&generator, &config(), &request, &store).unwrap();
    println!("prompt: {:.1}s", started.elapsed().as_secs_f32());

    let base = first.asset.maps[&MapKind::BaseColor].content_hash.as_str();
    let file = store.join(format!("{}.png", base.trim_start_matches("sha256:")));
    request.source = MaterialSource::Photo(std::fs::read(file).unwrap());
    let started = std::time::Instant::now();
    let second = generate_material(&generator, &config(), &request, &store).unwrap();
    println!("image: {:.1}s", started.elapsed().as_secs_f32());

    for m in [first, second] {
        assert_eq!(m.tile_size.width, tile);
        assert_eq!(m.tile_size.height, tile);
        assert_eq!(m.asset.fidelity, Fidelity::Generated);
        assert_eq!(m.asset.maps.len(), 5);
        assert_eq!(m.seam_warnings, Vec::new());
        println!("stored: {:?}", m.stored);
    }
}

/// Gate G-14 (S-8): the owner's photo of a wood surface, 2 ft square, through
/// the real model. Set `ARCHVIZ_G14_PHOTO` and the `ARCHVIZ_MATERIAL_*`
/// variables; the photo is of unknown license and stays out of the repository
/// (10.4).
#[test]
fn the_g14_photo_gives_a_material_of_its_declared_tile_size() {
    let (Some(local), Ok(path)) = (
        LocalMaterialConfig::from_env(),
        std::env::var("ARCHVIZ_G14_PHOTO"),
    ) else {
        eprintln!(
            "SKIPPED: set ARCHVIZ_G14_PHOTO and ARCHVIZ_MATERIAL_PYTHON and _MODEL_DIR to run G-14"
        );
        return;
    };
    let two_feet = Length::from_nanometers(609_600_000);
    let mut request = input(MaterialSource::Photo(std::fs::read(path).unwrap()));
    request.tile_size = two_feet;
    request.seed = 42;
    request.source_urls = Vec::new();
    let store = std::env::var_os("ARCHVIZ_G14_STORE").map_or_else(|| scratch("g14"), PathBuf::from);
    let started = std::time::Instant::now();
    let generator = LocalMaterialGenerator::new(local);
    let m = generate_material(&generator, &config(), &request, &store).unwrap();
    println!("G-14 {:.1}s", started.elapsed().as_secs_f32());
    println!(
        "G-14 tile (nm): {} x {}",
        m.tile_size.width.nanometers(),
        m.tile_size.height.nanometers()
    );
    println!("G-14 seam warnings: {:?}", m.seam_warnings);
    for (kind, map) in &m.asset.maps {
        println!("G-14 map {} {}", kind.name(), map.content_hash.as_str());
    }
    for line in &m.asset.converter_log {
        println!("G-14 log: {line}");
    }
    assert_eq!(
        m.tile_size,
        TileSize::square(two_feet, Authority::UserStatedExact)
    );
}
