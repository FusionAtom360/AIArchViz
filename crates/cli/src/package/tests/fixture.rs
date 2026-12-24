//! The shop with a textured library model and a textured material, on disk.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use archviz_core::{
    Asset, AssetKind, AssetProvenance, Authority, ColorSpace, ContentHash, DeclaredDimensions,
    Document, ElementType, Fidelity, Length, LicenseClass, MapKind, Material, ModelTextureSlot,
    OpeningKind, Template, TextureMap, Uuid, template_model, texture_set_hash,
};
use archviz_export::{sha256_hex, write_model_glb};
use serde_json::{Value, json};

use crate::acquire::LIBRARY;
use crate::{Host, store};

pub const IN: i64 = 25_400_000;

struct Clock(u128);

impl Host for Clock {
    fn now_ms(&mut self) -> i64 {
        0
    }
    fn new_uuid(&mut self) -> Uuid {
        self.0 += 1;
        Uuid::from_bytes(self.0.to_be_bytes())
    }
}

/// The project every fixture is a copy of.
struct Base {
    document: Document,
    library: BTreeMap<String, Vec<u8>>,
}

fn filed(library: &mut BTreeMap<String, Vec<u8>>, extension: &str, bytes: Vec<u8>) -> ContentHash {
    let hex = sha256_hex(&bytes);
    library.insert(format!("{hex}.{extension}"), bytes);
    ContentHash::parse(&format!("sha256:{hex}")).unwrap()
}

fn png(library: &mut BTreeMap<String, Vec<u8>>, pixels: &str) -> ContentHash {
    let bytes = [
        &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a],
        pixels.as_bytes(),
    ]
    .concat();
    filed(library, "png", bytes)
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

fn id(n: u128) -> Uuid {
    Uuid::from_bytes((0x665_0000 + n).to_be_bytes())
}

/// The library model's element type.
fn model_type() -> Uuid {
    id(1)
}

fn base() -> Base {
    let dir = std::env::temp_dir().join(format!("archviz-package-base-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/shop/commands.txt");
    let mut clock = Clock(0);
    for line in std::fs::read_to_string(script).unwrap().lines() {
        let (sub, request) = line.split_once(' ').unwrap_or((line, ""));
        let args = [sub.to_string(), dir.display().to_string()];
        let (out, status) = crate::run(&args, request, &mut clock);
        assert_eq!(status, 0, "{out}");
    }
    let mut document = store::open(&dir).unwrap().history.document().clone();
    let _ = std::fs::remove_dir_all(&dir);

    let mut library = BTreeMap::new();
    let ft = |n: i64| Length::from_nanometers(n * 12 * IN);
    let mesh = Template::MachineBox {
        width: ft(4),
        depth: ft(2),
        height: ft(3),
        label: "mill".to_string(),
    };
    let mut model = template_model(&mesh.mesh().unwrap());
    let on_model = png(&mut library, "model pixels");
    model.primitives[0]
        .material
        .textures
        .insert(ModelTextureSlot::BaseColor, on_model);
    let hash = filed(&mut library, "glb", write_model_glb(&model).unwrap());
    document.assets.insert(id(2), asset(hash));
    document.element_types.insert(
        model_type(),
        ElementType {
            name: "Mill".into(),
            declared_dimensions: DeclaredDimensions {
                width: ft(4),
                depth: ft(2),
                height: ft(3),
                authority: Authority::UserStatedExact,
            },
            fidelity: Fidelity::Library,
            model: Some(id(2)),
            properties: Default::default(),
            source: "test".into(),
            license: "CC0".into(),
        },
    );

    let maps: BTreeMap<MapKind, TextureMap> = [
        (MapKind::BaseColor, "oak color", ColorSpace::Srgb),
        (MapKind::Roughness, "oak roughness", ColorSpace::Linear),
    ]
    .into_iter()
    .map(|(kind, pixels, color_space)| {
        let map = TextureMap {
            content_hash: png(&mut library, pixels),
            width_px: 8,
            height_px: 8,
            color_space,
        };
        (kind, map)
    })
    .collect();
    let mut set = asset(texture_set_hash(&maps));
    set.kind = AssetKind::TextureSet;
    set.maps = maps;
    document.assets.insert(id(3), set);
    document.materials.insert(
        id(4),
        Material {
            name: "Oak".into(),
            asset: Some(id(3)),
            tile_size: None,
            fidelity: Fidelity::Library,
            proxy: Default::default(),
            transparency: None,
            properties: Default::default(),
        },
    );
    Base { document, library }
}

/// A project folder of its own, with two placed models; removed when dropped.
pub struct Fixture {
    pub base: PathBuf,
    project: store::Project,
    clock: Clock,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

impl Fixture {
    pub fn new(tag: &str) -> Self {
        static BASE: OnceLock<Base> = OnceLock::new();
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let from = BASE.get_or_init(base);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let base =
            std::env::temp_dir().join(format!("archviz-package-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("project");
        store::create(&dir, &from.document).unwrap();
        std::fs::create_dir_all(dir.join(LIBRARY)).unwrap();
        for (name, bytes) in &from.library {
            std::fs::write(dir.join(LIBRARY).join(name), bytes).unwrap();
        }
        let mut f = Fixture {
            base,
            project: store::open(&dir).unwrap(),
            clock: Clock(1_000_000),
        };
        for n in [0, 1] {
            f.place(n);
        }
        assert_eq!(f.items(), from.document.occurrences.len() + 2);
        f
    }

    pub fn dir(&self) -> PathBuf {
        self.project.dir().to_path_buf()
    }

    pub fn document(&self) -> &Document {
        self.project.history.document()
    }

    pub fn library(&self) -> PathBuf {
        self.dir().join(LIBRARY)
    }

    /// The package path of the library model.
    pub fn model_path(&self) -> String {
        let hash = &self.document().assets[&id(2)].content_hash;
        format!("assets/{}.glb", &hash.as_str()["sha256:".len()..])
    }

    /// Sends one request to the project; an edit it refuses changes nothing.
    pub fn send(&mut self, sub: &str, request: Value) -> bool {
        let args = [sub.to_string(), String::new()];
        let request = request.to_string();
        crate::run_on(&mut self.project, &args, &request, &mut self.clock).1 == 0
    }

    fn command(&mut self, kind: &str, args: Value) -> bool {
        let command = json!({
            "id": self.clock.new_uuid(),
            "idempotency_key": self.clock.new_uuid(),
            "kind": kind,
            "args": args,
        });
        self.send(
            "apply",
            json!({"action": {"kind": "commands", "commands": [command]}}),
        )
    }

    /// Places a model at the `n`th spot of a row.
    pub fn place(&mut self, n: i64) -> bool {
        let storey = *self.document().storeys.keys().next().unwrap();
        self.command(
            "place_occurrence",
            json!({"storey": storey, "element_type": model_type(), "clearance": null,
                "fixed": false, "overlap_allowed": true, "light": null,
                "placement": {"kind": "floor", "rotation": 0,
                    "x": {"value": (10 + 6 * n) * 12 * IN, "source": "user_stated"},
                    "y": {"value": 20 * 12 * IN, "source": "user_stated"},
                    "elevation": {"value": 0, "source": "user_stated"}}}),
        )
    }

    pub fn items(&self) -> usize {
        self.document().occurrences.len()
    }

    /// The `n`th item, the placed models first.
    pub fn item(&self, n: usize) -> Uuid {
        let mut ids: Vec<_> = self.document().occurrences.iter().collect();
        ids.sort_by_key(|(id, o)| (o.element_type != model_type(), **id));
        *ids[n].0
    }

    /// Moves the `n`th item east.
    pub fn move_item(&mut self, n: usize, by: i64) -> bool {
        let occurrence = self.item(n);
        self.command(
            "move_occurrence",
            json!({"occurrence": occurrence, "axis": "x",
                "motion": {"kind": "delta", "delta": by}, "edit": null, "absorb": []}),
        )
    }

    pub fn find_opening(&self, kind: OpeningKind) -> Option<Uuid> {
        self.document()
            .openings
            .iter()
            .find(|(_, o)| o.kind == kind)
            .map(|(id, _)| *id)
    }

    pub fn opening(&self, kind: OpeningKind) -> Uuid {
        self.find_opening(kind).unwrap()
    }

    pub fn delete(&mut self, entity: Uuid) -> bool {
        self.command("delete_entity", json!({"entities": [entity]}))
    }

    /// Lowers the head of the first window by an inch.
    pub fn resize_window(&mut self) -> bool {
        let Some(window) = self.find_opening(OpeningKind::Window) else {
            return false;
        };
        let height = self.document().openings[&window].height.value;
        self.command(
            "set_opening_size",
            json!({"opening": window, "width": null,
                "height": height.nanometers() - IN, "sill": null}),
        )
    }
}
