//! T-508: the 500-element workload through export and load, in release.

use crate::tests::five_hundred_mixed;
use crate::{EXPORT_LIMIT_MICROS, LOAD_LIMIT_MICROS, PERF_PREFIX};
use archviz_core::{
    Document, Fidelity, HostEnd, LayerA, Length, Material, OpeningKind, OpeningStyle, ProxyValues,
    Solver, Source, Sourced, Storey, Uuid, WallSide, from_canonical_json, to_canonical_json,
};
use archviz_export::{write_dxf, write_glb, write_ifc, write_scene_package};
use std::time::Instant;

const RUNS: usize = 10;

fn export_all(doc: &Document) -> Result<usize, String> {
    let package = write_scene_package(doc).map_err(|e| e.to_string())?;
    let dxf = write_dxf(doc).map_err(|e| e.to_string())?;
    let glb = write_glb(doc).map_err(|e| e.to_string())?;
    let ifc = write_ifc(doc).map_err(|e| e.to_string())?;
    let bytes: usize = package.values().map(Vec::len).sum();
    Ok(bytes + dxf.len() + glb.len() + ifc.len())
}

/// The sorted times of `RUNS` calls of `f`, in microseconds.
fn measure<T>(mut f: impl FnMut() -> Result<T, String>) -> Result<Vec<u128>, String> {
    let mut times = Vec::new();
    for _ in 0..RUNS {
        let start = Instant::now();
        f()?;
        times.push(start.elapsed().as_micros());
    }
    times.sort_unstable();
    Ok(times)
}

fn report(phase: &str, times: &[u128], limit: u128) -> u128 {
    let (min, median, max) = (times[0], times[times.len() / 2], times[times.len() - 1]);
    println!(
        "{PERF_PREFIX} {phase}, {} runs: min {min} us, median {median} us, max {max} us (limit {limit} us)",
        times.len()
    );
    max
}

/// The workload exports to the Scene Package, DXF, glTF and IFC, and the
/// document loads back from its canonical JSON unchanged.
#[test]
fn workload_exports_and_loads_back() -> Result<(), String> {
    let doc = solved()?;
    assert!(export_all(&doc)? > 0);
    let text = to_canonical_json(&doc).map_err(|e| e.to_string())?;
    let loaded = from_canonical_json(&text).map_err(|e| e.to_string())?;
    assert_eq!(to_canonical_json(&loaded).map_err(|e| e.to_string())?, text);
    let again = write_scene_package(&doc).map_err(|e| e.to_string())?;
    assert_eq!(again, write_scene_package(&doc).map_err(|e| e.to_string())?);
    Ok(())
}

/// T-508: exporting the 500 elements to all four formats stays under the
/// budget in docs/DECISIONS.md. `cargo xtask check` runs it.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "timing is only meaningful in release builds; cargo xtask check runs it"
)]
fn export_500_mixed_elements_under_budget() -> Result<(), String> {
    let doc = solved()?;
    let times = measure(|| export_all(&doc))?;
    let max = report(
        "export (scene package, dxf, glb, ifc)",
        &times,
        EXPORT_LIMIT_MICROS,
    );
    assert!(max < EXPORT_LIMIT_MICROS, "max {max} us");
    Ok(())
}

/// The 500 elements with every opening styled: each of the four styles gets
/// its procedural model in the Scene Package and the GLB.
#[test]
fn styled_workload_exports_every_opening_model() -> Result<(), String> {
    let doc = styled()?;
    let styled = doc.openings.values().filter(|o| o.style.is_some()).count();
    assert_eq!(styled, doc.openings.len());
    let plain = write_glb(&solved()?).map_err(|e| e.to_string())?;
    let drawn = write_glb(&doc).map_err(|e| e.to_string())?;
    assert!(drawn.len() > plain.len(), "{} {}", drawn.len(), plain.len());
    assert!(export_all(&doc)? > export_all(&solved()?)?);
    Ok(())
}

/// DEC-230: the same export budget holds when the 125 openings are styled
/// doors and windows.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "timing is only meaningful in release builds; cargo xtask check runs it"
)]
fn export_500_styled_elements_under_budget() -> Result<(), String> {
    let doc = styled()?;
    let times = measure(|| export_all(&doc))?;
    let max = report("export, styled openings", &times, EXPORT_LIMIT_MICROS);
    assert!(max < EXPORT_LIMIT_MICROS, "max {max} us");
    Ok(())
}

/// Writes the solved workload to the file `ARCHVIZ_WORKLOAD` names, for the
/// package update times of T-665 (`archviz_cli::package`).
#[test]
#[ignore = "writes a file for a measurement in archviz-cli"]
fn write_the_workload() -> Result<(), String> {
    let path = std::env::var("ARCHVIZ_WORKLOAD").map_err(|e| e.to_string())?;
    let text = to_canonical_json(&solved()?).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

/// [`solved`] with the openings cycled through the four styles. A style does
/// not enter the solve, so the positions are the same.
fn styled() -> Result<Document, String> {
    fn chosen<T>(value: T) -> Sourced<T> {
        Sourced {
            value,
            source: Source::UserStated,
        }
    }
    let inches = |n: i64| chosen(Length::from_nanometers(n * 25_400_000));
    let mut doc = solved()?;
    for (i, opening) in doc.openings.values_mut().enumerate() {
        let (kind, style) = match i % 4 {
            0 => (
                OpeningKind::Door,
                OpeningStyle::Hinged {
                    hinge: chosen(HostEnd::NodeA),
                    swing_to: chosen(WallSide::Left),
                    swing_angle: chosen(90),
                },
            ),
            1 => (
                OpeningKind::Door,
                OpeningStyle::Barn {
                    slide_toward: chosen(HostEnd::NodeB),
                    mount_face: chosen(WallSide::Left),
                    overlap: inches(2),
                    standoff: inches(1),
                    rail_height: inches(4),
                    leaf_thickness: None,
                },
            ),
            2 => (
                OpeningKind::Door,
                OpeningStyle::Garage {
                    panel_count: chosen(4),
                    open_to: chosen(WallSide::Left),
                },
            ),
            _ => (OpeningKind::Window, OpeningStyle::Slider2),
        };
        if kind == OpeningKind::Door {
            opening.height = inches(80);
            opening.sill = inches(0);
        }
        opening.kind = kind;
        opening.style = Some(style);
    }
    Ok(doc)
}

/// T-508: loading the 500 elements from canonical JSON stays under the budget.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "timing is only meaningful in release builds; cargo xtask check runs it"
)]
fn load_500_mixed_elements_under_budget() -> Result<(), String> {
    let text = to_canonical_json(&solved()?).map_err(|e| e.to_string())?;
    let times = measure(|| from_canonical_json(&text).map_err(|e| e.to_string()))?;
    let max = report("load (canonical json)", &times, LOAD_LIMIT_MICROS);
    assert!(max < LOAD_LIMIT_MICROS, "max {max} us");
    Ok(())
}

/// The workload as a saved project holds it: its storey and material on
/// record (the solver workload leaves them out), solved, with the solution
/// written back.
fn solved() -> Result<Document, String> {
    let mut doc = five_hundred_mixed()?;
    let ft = |n: i64| Sourced {
        value: Length::from_nanometers(n * 304_800_000),
        source: Source::UserStated,
    };
    doc.storeys.insert(
        Uuid::derive(Uuid::from_bytes([7; 16]), "storey", "0"),
        Storey {
            name: "Level 1".into(),
            elevation: ft(0),
            floor_to_floor: ft(10),
            default_ceiling_height: ft(9),
        },
    );
    doc.materials.insert(
        Uuid::derive(Uuid::from_bytes([7; 16]), "material", "0"),
        Material {
            name: "Stud".into(),
            asset: None,
            tile_size: None,
            fidelity: Fidelity::Proxy,
            proxy: ProxyValues::default(),
            transparency: None,
            properties: Default::default(),
        },
    );
    let solution = LayerA::default().solve(&doc).map_err(|e| e.to_string())?;
    solution.apply_to(&mut doc);
    Ok(doc)
}
