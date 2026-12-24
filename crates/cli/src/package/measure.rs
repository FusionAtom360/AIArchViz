//! T-665: the times behind DEC-261. Not part of `cargo xtask check`; run by
//! hand in release:
//!
//! ```text
//! set ARCHVIZ_WORKLOAD=<file>
//! cargo test --release -p archviz-timing --lib write_the_workload -- --ignored
//! cargo test --release -p archviz-cli --lib package::measure -- --ignored --nocapture
//! ```

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use archviz_core::{
    Asset, AssetKind, AssetProvenance, ColorSpace, ContentHash, Document, Fidelity, Length,
    LicenseClass, MapKind, Material, Placement, StoredModel, Template, TextureMap, Uuid,
    from_canonical_json, template_model, texture_set_hash,
};
use archviz_export::{Checked, build_scene_package, sha256_hex, write_model_glb};

use super::PackageUpdater;
use crate::acquire::LIBRARY;
use crate::materials::library_file;

const MODELS: u8 = 10;
const TRIANGLES: usize = 100_000;
const MATERIALS: u8 = 5;
const TEXTURE_BYTES: usize = 20 * 1024 * 1024;
const RUNS: usize = 10;

fn id(kind: u8, n: u8) -> Uuid {
    let mut bytes = [0x65; 16];
    bytes[0] = kind;
    bytes[1] = n;
    Uuid::from_bytes(bytes)
}

fn filed(library: &Path, extension: &str, bytes: &[u8]) -> ContentHash {
    let hex = sha256_hex(bytes);
    std::fs::write(library.join(format!("{hex}.{extension}")), bytes).unwrap();
    ContentHash::parse(&format!("sha256:{hex}")).unwrap()
}

/// A file that passes as a PNG; the package only copies it.
fn png(library: &Path, seed: u32) -> ContentHash {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut state = seed | 1;
    bytes.extend((0..TEXTURE_BYTES).map(|_| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state.to_le_bytes()[0]
    }));
    filed(library, "png", &bytes)
}

fn asset(content_hash: ContentHash) -> Asset {
    Asset {
        content_hash,
        source_url: None,
        license: "CC0".into(),
        fidelity: Fidelity::Library,
        converter_log: vec![],
        license_class: LicenseClass::PublicDomainCc0,
        license_override_note: None,
        may_package: Some(true),
        provenance: AssetProvenance::default(),
        kind: Default::default(),
        maps: Default::default(),
    }
}

/// A box of the workload's size drawn over and over, to `TRIANGLES`.
fn heavy_model(size: [Length; 3], n: u8) -> StoredModel {
    let [width, depth, height] = size;
    let mesh = Template::MachineBox {
        width,
        depth,
        height,
        label: "heavy".into(),
    };
    let mut model = template_model(&mesh.mesh().unwrap());
    let part = &mut model.primitives[0];
    let one = part.clone();
    for _ in 1..TRIANGLES.div_ceil(one.indices.len() / 3) {
        let base = u32::try_from(part.positions.len()).unwrap();
        part.positions.extend(&one.positions);
        part.normals.extend(&one.normals);
        part.uvs.extend(&one.uvs);
        part.indices.extend(one.indices.iter().map(|i| i + base));
    }
    part.uvs[0][0] += i64::from(n);
    model
}

/// Gives the workload large models, five occurrences each, and large textures.
fn weigh(doc: &mut Document, library: &Path) {
    let plain = doc.element_types.values().next().unwrap().clone();
    let d = &plain.declared_dimensions;
    for n in 0..MODELS {
        let glb = write_model_glb(&heavy_model([d.width, d.depth, d.height], n)).unwrap();
        doc.assets
            .insert(id(1, n), asset(filed(library, "glb", &glb)));
        let mut t = plain.clone();
        t.fidelity = Fidelity::Library;
        t.model = Some(id(1, n));
        doc.element_types.insert(id(2, n), t);
    }
    for (i, o) in doc.occurrences.values_mut().take(50).enumerate() {
        o.element_type = id(2, u8::try_from(i).unwrap() % MODELS);
    }
    for n in 0..MATERIALS {
        let maps: BTreeMap<MapKind, TextureMap> = [
            (MapKind::BaseColor, ColorSpace::Srgb),
            (MapKind::Normal, ColorSpace::Linear),
            (MapKind::Roughness, ColorSpace::Linear),
        ]
        .into_iter()
        .zip(0..)
        .map(|((kind, color_space), k)| {
            let map = TextureMap {
                content_hash: png(library, u32::from(n) * 8 + k),
                width_px: 4096,
                height_px: 4096,
                color_space,
            };
            (kind, map)
        })
        .collect();
        let mut set = asset(texture_set_hash(&maps));
        set.kind = AssetKind::TextureSet;
        set.maps = maps;
        doc.assets.insert(id(3, n), set);
        doc.materials.insert(
            id(4, n),
            Material {
                name: format!("Heavy {n}"),
                asset: Some(id(3, n)),
                tile_size: None,
                fidelity: Fidelity::Library,
                proxy: Default::default(),
                transparency: None,
                properties: Default::default(),
            },
        );
    }
}

/// Moves one item an inch, as a solved document would hold it.
fn nudge(doc: &mut Document) {
    let inch = Length::from_nanometers(25_400_000);
    let o = doc.occurrences.values_mut().next().unwrap();
    let x = o.center.x.nanometers() + inch.nanometers();
    o.center.x = Length::from_nanometers(x);
    if let Placement::Floor { x: placed, .. } = &mut o.placement {
        placed.value = o.center.x;
    }
}

fn ms(start: Instant) -> u128 {
    start.elapsed().as_millis()
}

fn report(what: &str, mut times: Vec<u128>) {
    times.sort_unstable();
    println!(
        "package timing: {what}, {} runs: min {} ms, median {} ms, max {} ms",
        times.len(),
        times[0],
        times[times.len() / 2],
        times[times.len() - 1]
    );
}

fn measure(name: &str, project: &Path, mut doc: Document) {
    let source = |hash: &ContentHash| library_file(project, hash);
    let cold = (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            build_scene_package(&doc, &source, &mut Checked::default()).unwrap();
            ms(start)
        })
        .collect();
    report(&format!("{name}: build, library not yet checked"), cold);
    let mut checked = Checked::default();
    build_scene_package(&doc, &source, &mut checked).unwrap();
    let warm = (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            build_scene_package(&doc, &source, &mut checked).unwrap();
            ms(start)
        })
        .collect();
    report(&format!("{name}: build, library checked"), warm);

    let folder = project.join("scene-package");
    let mut updater = PackageUpdater::default();
    let start = Instant::now();
    let first = updater.update(project, &doc, &folder).unwrap();
    println!(
        "package timing: {name}: first update, {} files: {} ms",
        first.written.len(),
        ms(start)
    );
    let small = (0..RUNS)
        .map(|_| {
            nudge(&mut doc);
            let start = Instant::now();
            let done = updater.update(project, &doc, &folder).unwrap();
            let took = ms(start);
            assert!(
                !done.written.is_empty() && done.written.len() < 6,
                "{done:?}"
            );
            took
        })
        .collect();
    report(&format!("{name}: update after a small edit"), small);
    let again = (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            let done = PackageUpdater::default()
                .update(project, &doc, &folder)
                .unwrap();
            assert!(done.written.is_empty());
            ms(start)
        })
        .collect();
    report(&format!("{name}: up to date, new session"), again);
}

#[test]
#[ignore = "measurement; see the module"]
fn update_times() {
    let workload = std::env::var("ARCHVIZ_WORKLOAD").expect("ARCHVIZ_WORKLOAD");
    let text = std::fs::read_to_string(workload).unwrap();
    let doc = from_canonical_json(&text).unwrap();
    let base = std::env::temp_dir().join(format!("archviz-measure-{}", std::process::id()));
    for (name, heavy) in [("500 elements", false), ("large assets", true)] {
        let project = base.join(if heavy { "heavy" } else { "plain" });
        std::fs::create_dir_all(project.join(LIBRARY)).unwrap();
        let mut doc = doc.clone();
        if heavy {
            weigh(&mut doc, &project.join(LIBRARY));
        }
        measure(name, &project, doc);
    }
    std::fs::remove_dir_all(&base).unwrap();
}
