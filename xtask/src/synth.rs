//! `cargo xtask synth` (T-402, S-2): the synthetic 500-element Scene Package
//! the ingest spike loads, and a second one with only project data changed,
//! for reload without repackaging.

use std::path::Path;

use archviz_core::{
    Action, Authority, Boundary, Building, Clearance, Command, CreateCeiling, CreateDatum,
    CreateElementType, CreateNode, CreateOpening, CreateSlab, CreateSpace, CreateWall,
    DatumGeometry, DeclaredDimensions, Direction, Document, Function, Length, Light, LightKind,
    OpeningEdge, OpeningKind, PROJECT_NAMESPACE, PlaceOccurrence, Placement, Point, Project,
    ProjectUnit, Properties, QuarterTurns, Reference, SetStorey, Source, Sourced, Uuid, apply,
};
use archviz_export::scene::write_scene_package_dir;

/// Elements in each synthetic package (S-2).
pub const ELEMENTS: usize = 500;

const IN: i64 = 25_400_000;
const PARTITIONS: i64 = 20;
const WINDOWS: i64 = 20;
const LIGHT_COLUMNS: i64 = 12;
const LIGHT_ROWS: i64 = 4;
/// Walls, doors, windows, slab and ceiling; the rest are equipment.
const SHELL: usize = 4 + 20 + 20 + 20 + 2;
const BOXES: usize = ELEMENTS - SHELL - (LIGHT_COLUMNS * LIGHT_ROWS) as usize;

fn len(inches: i64) -> Length {
    Length::from_nanometers(inches * IN)
}

fn proposed<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::Proposed,
    }
}

fn at(inches: i64) -> Sourced<Length> {
    proposed(len(inches))
}

/// A document being built by commands with ids derived from their number.
struct Builder {
    document: Document,
    count: u32,
}

impl Builder {
    fn apply(&mut self, action: Action) -> Result<Uuid, String> {
        self.count += 1;
        let project = self.document.project.id;
        let n = self.count.to_string();
        let command = Command {
            id: Uuid::derive(project, "synth-command", &n),
            idempotency_key: Uuid::derive(project, "synth-key", &n),
            action,
        };
        self.document = apply(&self.document, &command).map_err(|e| format!("command {n}: {e}"))?;
        Ok(Uuid::derive(command.idempotency_key, "command", "0"))
    }

    fn node(&mut self, x: i64, y: i64) -> Result<Uuid, String> {
        self.apply(Action::CreateNode(CreateNode {
            x: len(x),
            y: len(y),
        }))
    }

    fn wall(
        &mut self,
        storey: Uuid,
        a: Uuid,
        b: Uuid,
        direction: Direction,
        function: Function,
    ) -> Result<Uuid, String> {
        self.apply(Action::CreateWall(CreateWall {
            storey,
            node_a: a,
            node_b: b,
            direction,
            function,
            layers: None,
            left_extent: None,
            base_offset: None,
            top: None,
            join_priority: None,
        }))
    }

    fn opening(
        &mut self,
        kind: OpeningKind,
        host: Uuid,
        node: Uuid,
        offset: i64,
    ) -> Result<Uuid, String> {
        self.apply(Action::CreateOpening(CreateOpening {
            kind,
            host,
            reference: Reference::Node { node },
            anchor: OpeningEdge::Start,
            offset: at(offset),
            width: None,
            height: None,
            sill: None,
            centered: false,
        }))
    }

    fn box_type(&mut self, name: &str, size: (i64, i64, i64)) -> Result<Uuid, String> {
        self.apply(Action::CreateElementType(CreateElementType {
            name: name.into(),
            declared_dimensions: DeclaredDimensions {
                width: len(size.0),
                depth: len(size.1),
                height: len(size.2),
                authority: Authority::ProposedDefault,
            },
            fidelity: None,
            properties: Properties::new(),
            source: "synthetic".into(),
            license: "n/a".into(),
        }))
    }

    fn place(
        &mut self,
        storey: Uuid,
        element_type: Uuid,
        placement: Placement,
        light: Option<Light>,
    ) -> Result<Uuid, String> {
        let none = at(0);
        self.apply(Action::PlaceOccurrence(PlaceOccurrence {
            storey,
            element_type,
            placement,
            clearance: Some(Clearance {
                front: none.clone(),
                back: none.clone(),
                left: none.clone(),
                right: none,
            }),
            fixed: false,
            overlap_allowed: false,
            light,
        }))
    }
}

/// The synthetic project; `changed` moves its equipment 6 in east.
///
/// A 100 ft by 80 ft room with 20 windows, 48 ceiling lights and rows of
/// 18 in equipment boxes, and 20 partitions with a door each south of it.
pub fn document(changed: bool) -> Result<Document, String> {
    let project = Uuid::derive(PROJECT_NAMESPACE, "synth", "s2");
    let mut b = Builder {
        document: Document::new(
            Project {
                id: project,
                name: "S-2 synthetic".into(),
                default_unit: ProjectUnit::Inches,
            },
            Building {
                id: Uuid::derive(project, "synth", "building"),
                name: "Main".into(),
            },
        ),
        count: 0,
    };
    let storey = b.apply(Action::SetStorey(SetStorey {
        storey: None,
        name: "Ground".into(),
        elevation: at(0),
        floor_to_floor: at(120),
        default_ceiling_height: at(108),
    }))?;
    for (name, x, y) in [("F-A", 0, 0), ("F-C", 1200, 960)] {
        b.apply(Action::CreateDatum(CreateDatum {
            name: name.into(),
            geometry: DatumGeometry::Point {
                x: len(x),
                y: len(y),
            },
        }))?;
    }

    let corners = [
        b.node(0, 0)?,
        b.node(1200, 0)?,
        b.node(1200, 960)?,
        b.node(0, 960)?,
    ];
    let sides = [
        Direction::PosX,
        Direction::PosY,
        Direction::NegX,
        Direction::NegY,
    ];
    let mut exterior = Vec::new();
    for (i, direction) in sides.into_iter().enumerate() {
        let (from, to) = (corners[i], corners[(i + 1) % 4]);
        exterior.push((b.wall(storey, from, to, direction, Function::New)?, from));
    }
    // Ten windows each on the south and north walls.
    for i in 0..WINDOWS {
        let (wall, node) = exterior[if i < WINDOWS / 2 { 0 } else { 2 }];
        b.opening(OpeningKind::Window, wall, node, 60 + (i % 10) * 110)?;
    }
    // Two rows of ten free-standing partitions, each with a door. They stand
    // outside the room, since a space cannot contain a free-standing wall.
    for i in 0..PARTITIONS {
        let (x, y) = (90 + (i % 10) * 114, if i < 10 { -200 } else { -400 });
        let (from, to) = (b.node(x, y)?, b.node(x, y + 100)?);
        let wall = b.wall(storey, from, to, Direction::PosY, Function::New)?;
        b.opening(OpeningKind::Door, wall, from, 30)?;
    }

    let space = b.apply(Action::CreateSpace(CreateSpace {
        storey,
        name: "Shop".into(),
        seed: Point {
            x: len(40),
            y: len(40),
        },
        finishes: None,
    }))?;
    b.apply(Action::CreateSlab(CreateSlab {
        storey,
        boundary: Boundary::FromSpace { space },
        thickness: None,
        elevation: None,
    }))?;
    b.apply(Action::CreateCeiling(CreateCeiling {
        storey,
        boundary: Boundary::FromSpace { space },
        thickness: None,
        elevation: None,
    }))?;
    // Finish materials give the slab and ceiling their slots.
    let finishes = ["Sealed concrete", "Ceiling paint"].map(|name| {
        b.apply(Action::CreateMaterial(archviz_core::CreateMaterial {
            name: name.into(),
            tile_size: None,
            proxy: None,
            properties: Properties::new(),
        }))
    });
    let [floor, ceiling] = finishes;
    let (floor, ceiling) = (floor?, ceiling?);
    if let Some(s) = b.document.spaces.get_mut(&space) {
        s.finishes.floor = Some(floor);
        s.finishes.ceiling = Some(ceiling);
    }

    let fixture = b.box_type("Fixture", (6, 6, 4))?;
    let kinds = [LightKind::Point, LightKind::Spot, LightKind::Rect];
    for i in 0..LIGHT_COLUMNS * LIGHT_ROWS {
        let (x, y) = (
            60 + (i % LIGHT_COLUMNS) * 96,
            110 + (i / LIGHT_COLUMNS) * 250,
        );
        let light = Light {
            kind: kinds[(i % 3) as usize],
            lumens: proposed(800),
            kelvin: proposed(3500),
            cone: None,
            ies: None,
        };
        let placement = Placement::CeilingMounted {
            x: at(x),
            y: at(y),
            rotation: Default::default(),
        };
        b.place(storey, fixture, placement, Some(light))?;
    }

    let equipment = b.box_type("Equipment", (18, 18, 36))?;
    let shift = if changed { 6 } else { 0 };
    // 39 per row, in five rows between the partitions' rows and five above.
    for i in 0..BOXES as i64 {
        let (column, row) = (i % 39, i / 39);
        let y = if row < 5 {
            330 + row * 30
        } else {
            640 + (row - 5) * 30
        };
        let placement = Placement::Floor {
            x: at(30 + column * 30 + shift),
            y: at(y),
            rotation: QuarterTurns::new(0).ok_or("quarter turns")?,
            elevation: at(0),
        };
        b.place(storey, equipment, placement, None)?;
    }
    Ok(b.document)
}

/// Writes both packages to `out/base` and `out/changed`, replacing them.
pub fn write(out: &Path) -> Result<(), String> {
    for (name, changed) in [("base", false), ("changed", true)] {
        let dir = out.join(name);
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        }
        write_scene_package_dir(&document(changed)?, &dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use archviz_export::scene::{ElementKind, sha256_hex, write_scene_package};
    use serde_json::Value;

    use super::*;

    fn package(changed: bool) -> Result<BTreeMap<String, Vec<u8>>, String> {
        write_scene_package(&document(changed)?).map_err(|e| e.to_string())
    }

    fn scene(files: &BTreeMap<String, Vec<u8>>) -> Result<Value, String> {
        let bytes = files.get("scene.json").ok_or("no scene.json")?;
        serde_json::from_slice(bytes).map_err(|e| e.to_string())
    }

    fn count(scene: &Value, kind: &str) -> usize {
        scene["elements"]
            .as_array()
            .map_or(0, |a| a.iter().filter(|e| e["kind"] == kind).count())
    }

    #[test]
    fn the_package_has_500_elements_with_what_the_spike_measures() -> Result<(), String> {
        let _ = ElementKind::Wall;
        let files = package(false)?;
        let scene = scene(&files)?;
        let elements = scene["elements"].as_array().ok_or("no elements")?;
        assert_eq!(elements.len(), ELEMENTS);
        assert_eq!(count(&scene, "wall"), 24);
        assert_eq!(count(&scene, "door"), 20);
        assert_eq!(count(&scene, "window"), 20);
        assert_eq!(count(&scene, "slab"), 1);
        assert_eq!(count(&scene, "ceiling"), 1);
        assert_eq!(count(&scene, "occurrence"), 434);
        // Every element draws something.
        assert!(elements.iter().all(|e| e["mesh"].is_string()));

        let lights = scene["lights"].as_array().ok_or("no lights")?;
        assert_eq!(lights.len(), 48);
        for kind in ["point", "spot", "rect"] {
            assert_eq!(lights.iter().filter(|l| l["kind"] == kind).count(), 16);
        }
        // Material slots for the swap, on walls, slab and ceiling.
        for kind in ["wall", "slab", "ceiling"] {
            assert!(
                elements
                    .iter()
                    .filter(|e| e["kind"] == kind)
                    .all(|e| e["material_slots"]
                        .as_object()
                        .is_some_and(|m| !m.is_empty())),
                "{kind} without a material slot"
            );
        }
        assert_eq!(scene["fiducials"].as_array().map_or(0, Vec::len), 2);
        Ok(())
    }

    #[test]
    fn the_same_input_gives_the_same_bytes() -> Result<(), String> {
        assert_eq!(package(false)?, package(false)?);
        assert_eq!(package(true)?, package(true)?);
        Ok(())
    }

    /// The reload measurement needs a visible change in project data only.
    #[test]
    fn the_changed_package_moves_the_equipment_6_in_east() -> Result<(), String> {
        let (a, b) = (scene(&package(false)?)?, scene(&package(true)?)?);
        let at = |scene: &Value| -> BTreeMap<String, i64> {
            scene["elements"]
                .as_array()
                .map_or_else(BTreeMap::new, |list| {
                    list.iter()
                        .filter(|e| e["kind"] == "occurrence")
                        .filter_map(|e| {
                            Some((e["id"].as_str()?.to_string(), e["translation"][0].as_i64()?))
                        })
                        .collect()
                })
        };
        let (a, b) = (at(&a), at(&b));
        assert_eq!(a.len(), b.len());
        let moved = a
            .iter()
            .filter(|(id, x)| b.get(*id) == Some(&(**x + 6 * 25_400_000)))
            .count();
        // The 386 boxes move; the 48 light fixtures stay.
        assert_eq!(moved, 386);
        Ok(())
    }

    #[test]
    fn both_packages_are_written_with_manifests_that_verify() -> Result<(), String> {
        let out = std::env::temp_dir().join(format!("archviz-synth-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        write(&out)?;
        // A second run replaces what the first wrote.
        write(&out)?;
        for name in ["base", "changed"] {
            let dir = out.join(name);
            let manifest =
                std::fs::read_to_string(dir.join("manifest.sha256")).map_err(|e| e.to_string())?;
            assert!(manifest.lines().count() > ELEMENTS);
            for line in manifest.lines() {
                let (hash, path) = line.split_once("  ").ok_or("bad manifest line")?;
                let bytes = std::fs::read(dir.join(path)).map_err(|e| format!("{path}: {e}"))?;
                assert_eq!(sha256_hex(&bytes), hash, "{path}");
            }
        }
        std::fs::remove_dir_all(&out).map_err(|e| e.to_string())
    }
}
