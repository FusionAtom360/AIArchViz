//! T-557: packages of the L-room with styled openings, and the rendered
//! probe behind a window.
//!
//! `cargo test -p archviz-xtask -- --ignored ue_glass_probe --nocapture`
//! renders off screen (`-nullrhi` renders nothing). It builds the editor
//! target first. Pictures of the window go to `target/glass-shots`.
//!
//! `cargo test -p archviz-xtask -- --ignored g19_package --nocapture` writes
//! `target/g19`, the package the owner looks at for gate G-19.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use archviz_cli::store;
use archviz_core::{
    CameraBookmark, Direction, Document, Length, Millidegrees, Opening, OpeningEdge, OpeningKind,
    OpeningStyle, Point, Reference, Source, Sourced, Uuid, Wall, WallSide,
};
use archviz_export::write_scene_package;

use super::*;

pub(super) const IN: i64 = 25_400_000;
const FT: i64 = 12 * IN;

fn ft(v: i64) -> Length {
    Length::from_nanometers(v * FT)
}

pub(super) fn said<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

/// The committed L-room, its cased opening 2 ft further from the samples'
/// window: as built, the two meet and read as one overlapping hole (T-582).
pub(super) fn l_room(root: &Path, out: &Path) -> Result<Document, String> {
    let project = out.join("project");
    crate::slice::replay(&crate::slice::script(root, "l-room")?, &project)?;
    let open = store::open(&project).map_err(|e| e.message)?;
    let mut doc = open.history.document().clone();
    // It is on the west wall, which runs south from the reference node.
    for o in doc.openings.values_mut() {
        if o.kind == OpeningKind::Opening {
            o.offset.value = Length::from_nanometers(o.offset.value.nanometers() + 2 * FT);
            o.start = Length::from_nanometers(o.start.nanometers() - 2 * FT);
        }
    }
    Ok(doc)
}

/// The wall whose two ends are at `x` (when `along_y`) or at `y`, both in
/// feet.
fn wall_at(doc: &Document, along_y: bool, at: i64) -> Result<(Uuid, Wall), String> {
    doc.walls
        .iter()
        .find(|(_, w)| {
            [w.node_a, w.node_b].iter().all(|n| {
                doc.nodes
                    .get(n)
                    .is_some_and(|n| (if along_y { n.x } else { n.y }) == ft(at))
            })
        })
        .map(|(id, w)| (*id, w.clone()))
        .ok_or_else(|| format!("no wall at {at} ft"))
}

/// Adds an opening from `low` to `low + width` feet along a wall.
#[allow(clippy::too_many_arguments)]
fn open(
    doc: &mut Document,
    id: u8,
    (host, wall): (Uuid, Wall),
    kind: OpeningKind,
    style: OpeningStyle,
    (low, width): (i64, i64),
    (sill, height): (i64, i64),
) {
    // The start edge is the one nearer node_a.
    let start = match wall.direction {
        Direction::PosX | Direction::PosY => low,
        Direction::NegX | Direction::NegY => low + width,
    };
    doc.openings.insert(
        Uuid::from_bytes([id; 16]),
        Opening {
            kind,
            host,
            reference: Reference::Node { node: wall.node_a },
            anchor: OpeningEdge::Start,
            offset: said(ft(0)),
            start: ft(start),
            width: said(ft(width)),
            height: said(ft(height)),
            sill: said(ft(sill)),
            centered: false,
            style: Some(style),
            material: None,
        },
    );
}

/// A 4 by 3 ft slider in the west wall, which the sun of T-405b comes
/// through.
pub(super) fn with_window(mut doc: Document) -> Result<Document, String> {
    let west = wall_at(&doc, true, 0)?;
    open(
        &mut doc,
        200,
        west,
        OpeningKind::Window,
        OpeningStyle::Slider2,
        (10, 4),
        (3, 3),
    );
    Ok(doc)
}

pub(super) fn bookmark(doc: &mut Document, id: u8, name: &str, at: (i64, i64), degrees: u32) {
    let storey = doc.storeys.keys().next().copied();
    if let (Some(storey), Some(heading)) = (storey, Millidegrees::new(degrees * 1000)) {
        doc.camera_bookmarks.insert(
            Uuid::from_bytes([id; 16]),
            CameraBookmark {
                name: name.to_string(),
                storey,
                position: Point {
                    x: ft(at.0),
                    y: ft(at.1),
                },
                eye_height: said(Length::from_nanometers(66 * IN)),
                heading,
            },
        );
    }
}

/// The L-room with every window and door style that has a model, and a
/// bookmark in front of each (keys 1 to 6). The hinged and garage doors are
/// seen from outside; the barn door is on the room side of the north arm's
/// wall, which the sun does not reach.
fn g19(doc: Document) -> Result<Document, String> {
    let mut doc = with_window(doc)?;
    // The cased opening of the west wall makes room for the garage door.
    doc.openings.retain(|_, o| o.kind != OpeningKind::Opening);
    let west = wall_at(&doc, true, 0)?;
    open(
        &mut doc,
        201,
        west,
        OpeningKind::Door,
        OpeningStyle::Garage {
            panel_count: said(4),
            open_to: said(WallSide::Left),
        },
        (1, 8),
        (0, 7),
    );
    let north = wall_at(&doc, false, 15)?;
    open(
        &mut doc,
        202,
        north,
        OpeningKind::Door,
        OpeningStyle::Hinged {
            hinge: said(archviz_core::HostEnd::NodeA),
            swing_to: said(WallSide::Left),
            swing_angle: said(90),
        },
        (2, 3),
        (0, 7),
    );
    let inner = wall_at(&doc, false, 8)?;
    open(
        &mut doc,
        203,
        inner,
        OpeningKind::Door,
        OpeningStyle::Barn {
            slide_toward: said(archviz_core::HostEnd::NodeA),
            mount_face: said(WallSide::Left),
            overlap: said(Length::from_nanometers(2 * IN)),
            standoff: said(Length::from_nanometers(2 * IN)),
            rail_height: said(Length::from_nanometers(4 * IN)),
            leaf_thickness: Some(said(Length::from_nanometers(7 * IN / 4))),
        },
        (10, 3),
        (0, 7),
    );
    bookmark(&mut doc, 1, "1 Window inside", (7, 12), 180);
    bookmark(&mut doc, 2, "2 Window outside", (-8, 12), 0);
    bookmark(&mut doc, 3, "3 Window glancing", (-3, 18), 295);
    bookmark(&mut doc, 4, "4 Hinged door outside", (4, 22), 270);
    bookmark(&mut doc, 5, "5 Garage door outside", (-11, 5), 0);
    bookmark(&mut doc, 6, "6 Barn door inside", (13, 1), 90);
    doc.default_walk_start = Some(Uuid::from_bytes([1; 16]));
    Ok(doc)
}

pub(super) fn write(doc: &Document, dir: &Path) -> Result<(), String> {
    let files: BTreeMap<String, Vec<u8>> = write_scene_package(doc).map_err(|e| e.to_string())?;
    for (path, bytes) in files {
        let target = path.split('/').fold(dir.to_path_buf(), |p, s| p.join(s));
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&target, bytes).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    Ok(())
}

pub(super) fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// The glass material is an asset of the plugin, whose folder the packaged
/// build always cooks, and the host traces reflections on it (DEC-67).
#[test]
fn the_glass_material_is_in_the_plugin_and_reflects() -> Result<(), String> {
    let ue = crate::workspace_root().join("ue");
    let asset = ue
        .join("ArchVizBridge")
        .join("Content")
        .join("M_ArchVizGlass.uasset");
    assert!(asset.is_file(), "no glass material asset");
    let config = ue
        .join("ArchVizHost")
        .join("Config")
        .join("DefaultEngine.ini");
    let text = std::fs::read_to_string(&config).map_err(|e| e.to_string())?;
    assert!(text.contains("r.Lumen.TranslucencyReflections.FrontLayer.EnableForProject=True"));
    Ok(())
}

/// The packages hold the models and their catalog materials; no UE needed.
#[test]
fn the_glass_rooms_and_the_gate_package_export() -> Result<(), String> {
    let root = crate::workspace_root();
    let out = scratch("glass-export");
    let base = l_room(&root, &out)?;
    write(&base, &out.join("wall"))?;
    write(&with_window(base.clone())?, &out.join("window"))?;
    write(&g19(base)?, &out.join("g19"))?;
    let scene =
        std::fs::read_to_string(out.join("g19").join("scene.json")).map_err(|e| e.to_string())?;
    assert_eq!(scene.matches("\"rotation\":").count(), 4, "four models");
    assert!(
        !scene.contains("drawn_without_rail"),
        "the barn door has its rail"
    );
    assert!(scene.contains("\"transparency\""));
    std::fs::remove_dir_all(&out).map_err(|e| e.to_string())
}

#[test]
#[ignore = "writes target/g19 for the owner's gate"]
fn g19_package() -> Result<(), String> {
    let root = crate::workspace_root();
    let out = root.join("target").join("g19");
    let _ = std::fs::remove_dir_all(&out);
    let work = scratch("g19");
    let doc = g19(l_room(&root, &work)?)?;
    write(&doc, &out)?;
    println!("{}", out.display());
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}

/// Builds the editor target and runs the rendered automation test `name`
/// (so not `-nullrhi`) with `-<key>="<dir>"` arguments, logging to `log`. With
/// `game` it runs in the game, whose main view the test reads.
#[cfg(windows)]
pub(super) fn run_rendered(
    root: &Path,
    name: &str,
    folders: &[(&str, &Path)],
    log: &Path,
    game: bool,
) -> Result<(), String> {
    run_rendered_at(root, name, folders, log, game, (1280, 720))
}

/// `run_rendered` in a game window of `size` pixels.
#[cfg(windows)]
pub(super) fn run_rendered_at(
    root: &Path,
    name: &str,
    folders: &[(&str, &Path)],
    log: &Path,
    game: bool,
    size: (u32, u32),
) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    let engine = engine_dir(std::env::var_os(ENGINE_ENV));
    let binaries = engine.join("Engine");
    let project = root
        .join("ue")
        .join("ArchVizHost")
        .join("ArchVizHost.uproject");
    link_plugin(root)?;
    super::tests::finish_within(
        Command::new(binaries.join("Build").join("BatchFiles").join("Build.bat"))
            .args(["ArchVizHostEditor", "Win64", "Development"])
            .arg(format!("-project={}", project.display()))
            .arg("-waitmutex"),
        Duration::from_secs(2400),
    )
    .map_err(|e| format!("editor build {e}"))?;

    let mut editor = Command::new(
        binaries
            .join("Binaries")
            .join("Win64")
            .join("UnrealEditor-Cmd.exe"),
    );
    editor.arg(&project);
    if game {
        // The test runs over several frames, so the game exits when it is done.
        editor
            .raw_arg(format!(r#"-ExecCmds="Automation RunTests ArchViz.{name}""#))
            .raw_arg(r#"-testexit="Automation Test Queue Empty""#)
            .args(["-game", "-windowed", "-ForceRes"])
            .arg(format!("-ResX={}", size.0))
            .arg(format!("-ResY={}", size.1));
    } else {
        editor.raw_arg(format!(
            r#"-ExecCmds="Automation RunTests ArchViz.{name};Quit""#
        ));
    }
    // The menu's quality to probe at, 1 (Medium) to 4 (T-602).
    if let Some(level) = std::env::var_os("ARCHVIZ_UE_QUALITY") {
        let level = level.to_string_lossy();
        editor.raw_arg(format!("-ArchVizQuality={level}"));
    }
    for (key, dir) in folders {
        editor.raw_arg(format!(r#"-{key}="{}""#, dir.display()));
    }
    editor
        .raw_arg(format!(r#"-abslog="{}""#, log.display()))
        .args(["-unattended", "-RenderOffscreen", "-nosound", "-nop4"]);
    let ran = super::tests::finish_within(&mut editor, Duration::from_secs(2400));
    let text = std::fs::read_to_string(log)
        .map_err(|e| format!("{}: {e} (editor: {ran:?})", log.display()))?;
    let found: Vec<&str> = text
        .lines()
        .filter(|l| l.contains(name) || l.contains("LogAutomation"))
        .collect();
    println!("{}", found.join("\n"));
    assert!(
        found
            .iter()
            .any(|l| l.contains("Test Completed. Result={Success}") && l.contains(name)),
        "the probe did not pass"
    );
    ran
}

/// The floor behind a window under the T-405b sun reads brighter with the
/// window than with the wall closed.
#[cfg(windows)]
#[test]
#[ignore = "needs UE 5.8 and a GPU"]
fn ue_glass_probe() -> Result<(), String> {
    let root = crate::workspace_root();
    let out = scratch("glass");
    let base = l_room(&root, &out)?;
    let rooms = out.join("rooms");
    write(&base, &rooms.join("wall"))?;
    write(&with_window(base)?, &rooms.join("window"))?;
    let shots = root.join("target").join("glass-shots");
    std::fs::create_dir_all(&shots).map_err(|e| e.to_string())?;
    run_rendered(
        &root,
        "GlassProbe",
        &[("ArchVizGlassRooms", &rooms), ("ArchVizGlassShots", &shots)],
        &shots.join("editor.log"),
        false,
    )?;
    std::fs::remove_dir_all(&out).map_err(|e| e.to_string())
}

/// Walls the T-405b sun does not reach are clearly above black, and the sunlit
/// ones do not wash out (T-580). The room stays in `target/indirect-shots`.
#[cfg(windows)]
#[test]
#[ignore = "needs UE 5.8 and a GPU"]
fn ue_indirect_probe() -> Result<(), String> {
    let root = crate::workspace_root();
    let shots = root.join("target").join("indirect-shots");
    let out = scratch("indirect");
    let room = shots.join("room");
    let _ = std::fs::remove_dir_all(&shots);
    write(&with_window(l_room(&root, &out)?)?, &room)?;
    run_rendered(
        &root,
        "IndirectProbe",
        &[("ArchVizPackage", &room), ("ArchVizIndirectShots", &shots)],
        &shots.join("editor.log"),
        true,
    )?;
    std::fs::remove_dir_all(&out).map_err(|e| e.to_string())
}

/// The host lights what a Lumen ray hits from the hit itself: meshes built at
/// run time have no surface cache, which reads black (T-580).
#[test]
fn the_host_lights_ray_hits_without_a_surface_cache() -> Result<(), String> {
    let config = crate::workspace_root()
        .join("ue")
        .join("ArchVizHost")
        .join("Config")
        .join("DefaultEngine.ini");
    let text = std::fs::read_to_string(&config).map_err(|e| e.to_string())?;
    assert!(text.contains("r.Lumen.HardwareRayTracing=True"));
    assert!(text.contains("r.Lumen.HardwareRayTracing.LightingMode=1"));
    Ok(())
}
