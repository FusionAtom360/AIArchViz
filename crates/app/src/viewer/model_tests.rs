//! T-587: the 3D view draws fixtures' and imported models, the box standing
//! in only where there is none.

use archviz_core::*;
use eframe::egui_wgpu::RenderState;
use std::path::{Path, PathBuf};

use super::*;
use crate::model3d::Item;
use crate::model3d::meshes::NO_FILE;

const SIZE: [f64; 2] = [640.0, 480.0];
const IN: i64 = 25_400_000;
/// The background of the view as read back.
type Pixel = [u8; 4];

fn len(nm: i64) -> Length {
    Length::from_nanometers(nm)
}

fn id(kind: u8, n: u8) -> Uuid {
    let mut b = [0; 16];
    (b[0], b[15]) = (kind, n);
    Uuid::from_bytes(b)
}

fn said<T>(v: T) -> Sourced<T> {
    Sourced {
        value: v,
        source: Source::UserStated,
    }
}

/// Puts occurrence `n` of `element_type` at x = `n` times 100 in.
fn place(doc: &mut Document, n: u8, element_type: Uuid) -> Uuid {
    let storey = *doc.storeys.keys().next().expect("a storey");
    let x = i64::from(n) * 100 * IN;
    let occurrence = id(70, n);
    doc.occurrences.insert(
        occurrence,
        Occurrence {
            label: Label::try_from(format!("EQ-9{n:02}")).expect("a label"),
            name: None,
            storey,
            element_type,
            placement: Placement::Floor {
                x: said(len(x)),
                y: said(len(0)),
                rotation: QuarterTurns::default(),
                elevation: said(len(0)),
            },
            clearance: Clearance {
                front: said(len(0)),
                back: said(len(0)),
                left: said(len(0)),
                right: said(len(0)),
            },
            fixed: false,
            overlap_allowed: true,
            light: None,
            center: Point {
                x: len(x),
                y: len(0),
            },
        },
    );
    occurrence
}

fn add_fixture(doc: &mut Document, n: u8, fixture: Fixture) -> Uuid {
    let t = fixture
        .element_type("fixture", Authority::ProposedDefault)
        .expect("a type");
    doc.element_types.insert(id(71, n), t);
    id(71, n)
}

/// A model of flat triangles, in local nanometers, of one material.
fn glb(triangles: &[[[i64; 3]; 3]], base_color: [u32; 3], texture: Option<ContentHash>) -> Vec<u8> {
    let count = triangles.len() * 3;
    let model = StoredModel {
        primitives: vec![StoredPrimitive {
            material: ModelMaterial {
                base_color,
                metallic: 0,
                roughness: 500_000,
                textures: texture
                    .into_iter()
                    .map(|h| (ModelTextureSlot::BaseColor, h))
                    .collect(),
                emission: None,
                alpha: ModelAlpha::Opaque,
            },
            positions: triangles.iter().flatten().map(|p| p.map(len)).collect(),
            normals: vec![[0, 0, 1_000_000]; count],
            uvs: vec![[500_000, 500_000]; count],
            indices: (0..count as u32).collect(),
        }],
    };
    archviz_export::write_model_glb(&model).expect("a GLB")
}

fn keep(library: &Path, bytes: &[u8], extension: &str) -> ContentHash {
    let hex = archviz_export::sha256_hex(bytes);
    std::fs::write(library.join(format!("{hex}.{extension}")), bytes).expect("written");
    ContentHash::parse(&format!("sha256:{hex}")).expect("a hash")
}

/// An element type drawn from the model file `hash`, of the size given.
fn add_import(doc: &mut Document, n: u8, hash: ContentHash, size: [i64; 3]) -> Uuid {
    doc.assets.insert(
        id(72, n),
        Asset {
            content_hash: hash,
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
        },
    );
    let [w, d, h] = size.map(len);
    let mut t = proxy_box("imported", w, d, h, Authority::UserStatedExact);
    t.model = Some(id(72, n));
    doc.element_types.insert(id(73, n), t);
    id(73, n)
}

/// A wedge 40 in wide, 20 deep and 40 high: its right side slopes away, so
/// the upper right of its box is empty.
fn wedge() -> Vec<[[i64; 3]; 3]> {
    let (w, d, h) = (20 * IN, 10 * IN, 40 * IN);
    let [a, b, c] = [[-w, -d, 0], [w, -d, 0], [-w, -d, h]];
    let [e, f, g] = [[-w, d, 0], [w, d, 0], [-w, d, h]];
    vec![
        [a, b, c],
        [e, g, f],
        [a, e, f],
        [a, f, b],
        [a, c, g],
        [a, g, e],
        [b, f, g],
        [b, g, c],
    ]
}

fn folder(tag: &str) -> (Document, PathBuf) {
    let (dir, doc) = crate::scene::tests::shop(tag);
    let library = dir.join("library");
    std::fs::create_dir_all(&library).expect("a folder");
    (doc, library)
}

fn viewer(doc: &Document, library: &Path) -> Viewer {
    let mut v = Viewer::new();
    v.set_library(library);
    v.refresh(1, || doc.clone());
    v.settle(1, doc);
    v
}

fn item(v: &Viewer, id: Uuid) -> Item {
    let model = v.model().expect("a model");
    model
        .items
        .iter()
        .find(|i| i.id == id)
        .expect("the item")
        .clone()
}

/// Leaves only item `id` and frames it, turned by the drag (dx, dy) from a
/// level view toward +X.
fn alone(v: &mut Viewer, id: Uuid, [dx, dy]: [f64; 2]) {
    let only = item(v, id);
    let (lo, hi) = only.span.expect("a box");
    v.built = Some((1, Ok(Model { items: vec![only] })));
    v.camera = Camera::default();
    v.camera.frame(lo, hi, SIZE[0] / SIZE[1]);
    v.camera.drag(dx, dy);
}

/// A level view toward +Y, and one straight up.
const FRONT: [f64; 2] = [-std::f64::consts::FRAC_PI_2 / 0.005, 0.0];
const BELOW: [f64; 2] = [0.0, -1000.0];

struct Picture {
    pixels: Vec<u8>,
    width: usize,
    camera: Camera,
}

impl Picture {
    fn of(v: &mut Viewer, rs: &RenderState) -> Picture {
        v.buffered.clear();
        v.draw_gpu(rs, [640, 480], SIZE, 1, None).expect("drawn");
        let gpu = v.gpu.as_ref().expect("a renderer");
        let (pixels, [w, _]) = gpu.read(rs).expect("read back");
        Picture {
            pixels,
            width: w as usize,
            camera: v.camera.clone(),
        }
    }

    fn clear(&self) -> Pixel {
        self.pixels[0..4].try_into().expect("a pixel")
    }

    /// The pixel where the world point (nanometers) lands.
    fn at(&self, p: [i64; 3]) -> Pixel {
        let [x, y] = self
            .camera
            .project(p.map(i128::from), SIZE)
            .expect("in front");
        let k = (y as usize * self.width + x as usize) * 4;
        self.pixels[k..k + 4].try_into().expect("a pixel")
    }
}

fn gpu() -> Option<RenderState> {
    let rs = crate::gpu::tests::headless();
    if rs.is_none() {
        eprintln!("no wgpu adapter here: pixels not checked");
    }
    rs
}

fn light(p: Pixel) -> u32 {
    p[..3].iter().map(|c| u32::from(*c)).sum()
}

#[test]
fn a_can_light_is_drawn_as_its_model() {
    let (mut doc, library) = folder("viewer-can");
    let fixture = Fixture::can_light(len(6 * IN)).expect("a can light");
    let t = add_fixture(&mut doc, 1, fixture);
    let lamp = place(&mut doc, 1, t);
    let mut v = viewer(&doc, &library);
    let drawn = item(&v, lamp);
    let model = fixture.model().expect("a model").stored();
    let triangles: usize = model.primitives.iter().map(|p| p.indices.len() / 3).sum();
    assert_eq!(drawn.triangles.len(), triangles);
    assert_eq!(drawn.note, None);
    let [w, d, h] = fixture.dimensions().map(|l| i128::from(l.nanometers()));
    let (lo, hi) = drawn.span.expect("a box");
    assert_eq!([hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]], [w, d, h]);
    let Some(rs) = gpu() else { return };
    alone(&mut v, lamp, BELOW);
    let seen = Picture::of(&mut v, &rs);
    let x = 100 * IN;
    // Seen from below: a lens, a baffle as light as the trim (T-612), a trim,
    // and nothing in the corner its box would fill.
    let lens = seen.at([x, 0, 3 * IN / 16]);
    let baffle = seen.at([x + 23 * IN / 8, 0, IN / 16]);
    let trim = seen.at([x + 53 * IN / 16, 0, 0]);
    for p in [lens, baffle, trim] {
        assert_ne!(p, seen.clear());
    }
    assert!(light(baffle) * 3 > light(trim) * 2, "{baffle:?} {trim:?}");
    assert_eq!(seen.at([x + 16 * IN / 5, 16 * IN / 5, 0]), seen.clear());
}

#[test]
fn a_hung_fluorescent_strip_is_drawn_as_its_model() {
    let (mut doc, library) = folder("viewer-strip");
    let strip = Fixture::fluorescent(2, len(48 * IN), len(12 * IN)).expect("a strip");
    let t = add_fixture(&mut doc, 1, strip);
    let lamp = place(&mut doc, 1, t);
    let mut v = viewer(&doc, &library);
    let model = strip.model().expect("a model").stored();
    let triangles: usize = model.primitives.iter().map(|p| p.indices.len() / 3).sum();
    assert_eq!(item(&v, lamp).triangles.len(), triangles);
    let Some(rs) = gpu() else { return };
    alone(&mut v, lamp, FRONT);
    let seen = Picture::of(&mut v, &rs);
    let x = 100 * IN;
    // The tube, the housing over it and the stem; beside the stem, the open
    // air a box would fill.
    for p in [
        [x + 12 * IN, -IN, IN / 4],
        [x + 12 * IN, -IN, 7 * IN / 4],
        [x, 0, 8 * IN],
    ] {
        assert_ne!(seen.at(p), seen.clear(), "{p:?}");
    }
    assert_eq!(seen.at([x + 12 * IN, 0, 8 * IN]), seen.clear());
}

#[test]
fn an_imported_model_is_drawn_from_the_library_in_its_textures_color() {
    let (mut doc, library) = folder("viewer-import");
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(4, 4, image::Rgb([30, 200, 40]))
        .write_to(&mut png, image::ImageFormat::Png)
        .expect("a PNG");
    let texture = keep(&library, &png.into_inner(), "png");
    let hash = keep(
        &library,
        &glb(&wedge(), [1_000_000; 3], Some(texture)),
        "glb",
    );
    let t = add_import(&mut doc, 1, hash, [40 * IN, 20 * IN, 40 * IN]);
    let machine = place(&mut doc, 1, t);
    let mut v = viewer(&doc, &library);
    let drawn = item(&v, machine);
    assert_eq!(drawn.triangles.len(), wedge().len());
    assert_eq!(drawn.colors[0], Some([30, 200, 40]), "the texture's color");
    let Some(rs) = gpu() else { return };
    alone(&mut v, machine, FRONT);
    let seen = Picture::of(&mut v, &rs);
    let x = 100 * IN;
    let face = seen.at([x - 10 * IN, -10 * IN, 12 * IN]);
    assert!(
        face[1] > face[0] && face[1] > face[2] && face != seen.clear(),
        "{face:?}"
    );
    assert_eq!(seen.at([x + 12 * IN, -10 * IN, 32 * IN]), seen.clear());
}

/// A quarter turn moves the model's vertices to whole nanometers.
#[test]
fn a_turned_item_turns_its_model() {
    let (mut doc, library) = folder("viewer-turned");
    let hash = keep(&library, &glb(&wedge(), [500_000; 3], None), "glb");
    let t = add_import(&mut doc, 1, hash, [40 * IN, 20 * IN, 40 * IN]);
    let machine = place(&mut doc, 1, t);
    if let Some(Placement::Floor { rotation, .. }) =
        doc.occurrences.get_mut(&machine).map(|o| &mut o.placement)
    {
        *rotation = QuarterTurns::new(1).expect("a turn");
    }
    let v = viewer(&doc, &library);
    let (lo, hi) = item(&v, machine).span.expect("a box");
    // The file holds 32-bit meters, so each corner is within 0.1 um.
    let near = |a: i128, b: i64| (a - i128::from(b)).abs() < 100;
    assert!(
        near(lo[0], 90 * IN) && near(hi[0], 110 * IN),
        "{lo:?} {hi:?}"
    );
    assert!(
        near(lo[1], -20 * IN) && near(hi[1], 20 * IN),
        "{lo:?} {hi:?}"
    );
    // The wedge's tall side was at its left (-X): a turn counterclockwise
    // puts it at -Y, where a box would be as high at +Y too.
    let top: Vec<i128> = item(&v, machine)
        .triangles
        .iter()
        .flatten()
        .filter(|p| near(p[2], 40 * IN))
        .map(|p| p[1])
        .collect();
    assert!(
        !top.is_empty() && top.iter().all(|y| near(*y, -20 * IN)),
        "{top:?}"
    );
}

/// Done when: the chosen model variant shows; an item whose own type is a
/// plain box keeps it while that type is the choice.
#[test]
fn the_chosen_model_variant_shows() {
    let (mut doc, library) = folder("viewer-variant");
    let own = id(73, 9);
    let across = len(29 * IN / 4);
    doc.element_types.insert(
        own,
        proxy_box(
            "plain",
            across,
            across,
            len(IN / 4),
            Authority::UserStatedExact,
        ),
    );
    let fixture = Fixture::can_light(len(6 * IN)).expect("a can light");
    let other = add_fixture(&mut doc, 1, fixture);
    let spot = place(&mut doc, 1, own);
    let triangles = |doc: &Document| item(&viewer(doc, &library), spot).triangles.len();
    assert_eq!(triangles(&doc), 12, "the box");
    let slot = id(74, 1);
    doc.variant_slots.insert(
        slot,
        VariantSlot {
            owner: spot,
            kind: VariantKind::Model,
            face: None,
            options: vec![own, other],
            selected: other,
        },
    );
    let model = fixture.model().expect("a model").stored();
    let can: usize = model.primitives.iter().map(|p| p.indices.len() / 3).sum();
    assert_eq!(triangles(&doc), can);
    if let Some(s) = doc.variant_slots.get_mut(&slot) {
        s.selected = own;
    }
    assert_eq!(triangles(&doc), 12);
}

#[test]
fn a_model_that_cannot_be_read_leaves_the_box_and_says_so() {
    let (mut doc, library) = folder("viewer-missing");
    let hash = ContentHash::parse(&format!("sha256:{}", "d".repeat(64))).expect("a hash");
    let t = add_import(&mut doc, 1, hash, [40 * IN, 20 * IN, 40 * IN]);
    let machine = place(&mut doc, 1, t);
    let mut v = viewer(&doc, &library);
    let drawn = item(&v, machine);
    assert_eq!((drawn.triangles.len(), drawn.note), (12, Some(NO_FILE)));
    v.hovered = Some(machine);
    assert!(v.readout().ends_with(NO_FILE), "{}", v.readout());
}

/// The app's 3D view reads the open project's library.
#[test]
fn the_view_reads_the_open_projects_library() {
    use crate::test_support::*;
    let ctx = context();
    let mut app = crate::App::new();
    let (dir, _) = crate::scene::tests::shop("viewer-library");
    app.opened(crate::session::Session::open(&dir, Box::new(|| {})));
    app.toggle_3d();
    texts(&ctx, &mut app);
    let library = app.viewer.meshes.library().map(Path::to_path_buf);
    let expected = app.session.as_ref().map(|s| s.dir().join("library"));
    assert_eq!(library, expected);
}

/// T-623: a window's frame and sash are drawn in their catalog white, not in
/// the blue of its glass.
#[test]
fn a_window_frame_is_white_and_its_glass_blue() {
    use crate::test_support::document;
    use crate::test_support::doors::{add_opening, door_room};
    let (_, mut app) = door_room("viewer-window");
    let window = add_opening(&mut app, Direction::NegX, 5, 4, StyleRequest::Slider2);
    let doc = document(&app);
    let mut v = Viewer::new();
    v.refresh(1, || doc);
    alone(&mut v, window, FRONT);
    let Some(rs) = gpu() else { return };
    let picture = Picture::of(&mut v, &rs);
    let (lo, hi) = item(&v, window).span.expect("a box");
    let [lo, hi] = [lo, hi].map(|p| p.map(|v| v as i64));
    let white = |p: Pixel| p[0] > 150 && p[0].abs_diff(p[2]) < 15;
    let at = |x: i64, z: i64| picture.at([x, lo[1], z]);
    let middle = (lo[2] + hi[2]) / 2;
    // The 1 1/2 in jamb, the 2 in sill member and the sash stile inside the
    // jamb.
    let jamb = at(lo[0] + 3 * IN / 4, middle);
    let sill = at((lo[0] + hi[0]) / 2 - 10 * IN, lo[2] + IN);
    let sash = at(lo[0] + 9 * IN / 4, middle);
    for (name, p) in [("jamb", jamb), ("sill", sill), ("sash", sash)] {
        assert!(white(p), "{name} {p:?}");
    }
    let glass = at(lo[0] + (hi[0] - lo[0]) / 4, middle);
    assert!(glass[2] > glass[0].saturating_add(30), "glass {glass:?}");
}

/// T-627: a door given a material is drawn in its color where it takes it,
/// the leaf, and the frame as before.
#[test]
fn a_doors_set_material_is_its_leafs_color() {
    use crate::test_support::doors::{add_opening, door_room, hinged};
    use crate::test_support::{confirm_offscreen, document};
    let (_, mut app) = door_room("viewer-door-material");
    let door = add_opening(&mut app, Direction::NegX, 5, 3, hinged());
    let colors = |app: &crate::App| {
        let doc = document(app);
        let mut v = Viewer::new();
        v.refresh(1, || doc);
        item(&v, door).colors
    };
    assert!(colors(&app).iter().all(Option::is_none));
    let veneer = OpeningMaterial::WoodVeneerDoor;
    let set = SetSurfaceMaterial {
        surface: door,
        material: Some(veneer.id()),
    };
    app.propose_actions("Change material", vec![Action::SetSurfaceMaterial(set)]);
    confirm_offscreen(&mut app);
    let drawn = colors(&app);
    assert!(
        drawn.contains(&Some(veneer.material().proxy.base_color)),
        "{drawn:?}"
    );
    assert!(drawn.contains(&None));
}

mod budget;
mod finish;
mod loading;
