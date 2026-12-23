use super::*;
use archviz_core::{Length, TRIANGLE_BUDGET};
use std::process::Command;
use std::time::Duration;

/// The tools, or a loud skip.
fn tools() -> Option<ToolConfig> {
    let config = ToolConfig::discover();
    if !config.freecadcmd.exists() || !config.blender.exists() {
        eprintln!(
            "SKIPPED: FreeCAD ({}) or Blender ({}) is not installed; set ARCHVIZ_FREECADCMD and ARCHVIZ_BLENDER",
            config.freecadcmd.display(),
            config.blender.display()
        );
        return None;
    }
    Some(config)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-convert-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Runs a FreeCAD script of ours outside the sandbox (test setup only).
fn freecad(config: &ToolConfig, dir: &Path, script: &str) {
    std::fs::write(dir.join("setup.py"), script).unwrap();
    let out = Command::new(&config.freecadcmd)
        .arg("setup.py")
        .current_dir(dir)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn mm(n: i64) -> Length {
    Length::from_millimeters(n).unwrap()
}

/// A 100 x 200 x 300 mm box STEP file made by FreeCAD (System-generated, 10.4).
fn box_step(config: &ToolConfig, dir: &Path) -> PathBuf {
    freecad(
        config,
        dir,
        "import Part\nPart.makeBox(100, 200, 300).exportStep('box.step')\n",
    );
    dir.join("box.step")
}

#[test]
fn the_step_script_uses_core_triangle_budget() {
    // CI checks files out with CRLF line endings; the script's text is the same.
    let script = STEP_SCRIPT.replace("\r\n", "\n");
    assert!(script.contains(&format!("MAX_TRIANGLES = {TRIANGLE_BUDGET}\n")));
}

#[test]
fn a_step_box_converts_to_exact_extents() {
    let Some(config) = tools() else { return };
    let dir = scratch("box");
    let r = step_to_mesh(&config, &box_step(&config, &dir)).unwrap();
    assert_eq!(r.mesh.extents().unwrap(), [mm(100), mm(200), mm(300)]);
    assert_eq!(r.mesh.triangles.len(), 12);
    assert_eq!(r.isolation, Isolation::AppContainer);
}

#[test]
fn a_garbage_step_file_is_a_failed_import() {
    let Some(config) = tools() else { return };
    let dir = scratch("garbage");
    let path = dir.join("bad.step");
    std::fs::write(&path, "ISO-10303-21;\nthis is not a model\n").unwrap();
    let e = step_to_mesh(&config, &path).unwrap_err();
    assert!(
        matches!(
            e,
            ImportError::ToolFailed { .. } | ImportError::NoOutput { .. }
        ),
        "{e:?}"
    );
}

#[test]
fn a_converter_that_runs_too_long_is_stopped_and_reported() {
    let Some(mut config) = tools() else { return };
    let dir = scratch("slow");
    let step = box_step(&config, &dir);
    config.limits.wall_time = Duration::from_millis(300);
    let start = std::time::Instant::now();
    assert_eq!(step_to_mesh(&config, &step), Err(ImportError::TimedOut));
    assert!(start.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_converter_that_runs_out_of_memory_is_a_failed_import() {
    let Some(mut config) = tools() else { return };
    let dir = scratch("memory");
    let step = box_step(&config, &dir);
    // FreeCAD converts a box in under 32 MiB of private memory, so go far below.
    config.limits.memory_bytes = 4 * 1024 * 1024;
    let e = step_to_mesh(&config, &step).unwrap_err();
    assert!(
        matches!(e, ImportError::ToolFailed { .. } | ImportError::Sandbox(_)),
        "{e:?}"
    );
}

#[test]
fn a_missing_tool_is_reported() {
    let Some(mut config) = tools() else { return };
    let dir = scratch("missing");
    let step = box_step(&config, &dir);
    config.freecadcmd = dir.join("no-such-freecadcmd.exe");
    assert!(matches!(
        step_to_mesh(&config, &step),
        Err(ImportError::ToolMissing(_))
    ));
}

#[test]
fn the_pinned_version_is_checked() {
    let Some(mut config) = tools() else { return };
    let dir = scratch("version");
    let step = box_step(&config, &dir);
    config.freecad_version = "FreeCAD 0.0".into();
    assert!(matches!(
        step_to_mesh(&config, &step),
        Err(ImportError::WrongVersion { .. })
    ));
}

#[test]
fn a_missing_input_is_an_io_error() {
    let Some(config) = tools() else { return };
    let dir = scratch("noinput");
    assert!(matches!(
        step_to_mesh(&config, &dir.join("absent.step")),
        Err(ImportError::Io(_))
    ));
}

#[test]
fn blender_cleanup_drops_loose_geometry_and_triangulates() {
    let Some(config) = tools() else { return };
    // A 10 x 20 x 30 mm box of quads, a vertex far away that no face uses,
    // and a repeated copy of the first corner.
    let obj = "v 0 0 0\nv 10 0 0\nv 10 20 0\nv 0 20 0\nv 0 0 30\nv 10 0 30\nv 10 20 30\nv 0 20 30\n\
        v 1000 1000 1000\nv 0 0 0\n\
        f 1 4 3 2\nf 5 6 7 8\nf 1 2 6 5\nf 2 3 7 6\nf 3 4 8 7\nf 4 1 5 8\n";
    let r = clean_mesh(&config, obj.as_bytes()).unwrap();
    assert_eq!(r.mesh.extents().unwrap(), [mm(10), mm(20), mm(30)]);
    assert_eq!(r.mesh.triangles.len(), 12);
    assert_eq!(r.isolation, Isolation::AppContainer);
}

#[test]
fn blender_rejects_an_input_that_is_not_a_mesh() {
    let Some(config) = tools() else { return };
    let e = clean_mesh(&config, b"v 0 0 0\nl 1 1\n").unwrap_err();
    assert!(matches!(e, ImportError::Mesh(_)), "{e:?}");
}

/// Gate G-9: the Tormach 1100M STEP. Set `ARCHVIZ_G9_STEP` to its path.
/// The file is a manufacturer file and stays out of the repository (10.4).
#[test]
fn the_real_manufacturer_step_keeps_its_own_dimensions() {
    let Some(config) = tools() else { return };
    let Ok(path) = std::env::var("ARCHVIZ_G9_STEP") else {
        eprintln!("SKIPPED: set ARCHVIZ_G9_STEP to the G-9 STEP file to run S-4");
        return;
    };
    let dir = scratch("g9");
    // The B-rep bounding box, measured by FreeCAD itself (not by the converter).
    let brep = dir.join("brep.txt");
    freecad(
        &config,
        &dir,
        &format!(
            "import Part\ns = Part.read(r'{path}')\nb = s.BoundBox\nopen('brep.txt', 'w').write('%.9f %.9f %.9f' % (b.XLength, b.YLength, b.ZLength))\n"
        ),
    );
    let brep: Vec<f64> = std::fs::read_to_string(brep)
        .unwrap()
        .split_whitespace()
        .map(|t| t.parse().unwrap())
        .collect();
    let started = std::time::Instant::now();
    let r = step_to_mesh(&config, Path::new(&path)).unwrap();
    let extents = r.mesh.extents().unwrap();
    println!("G-9 B-rep box (mm): {brep:?}");
    println!(
        "G-9 mesh box (mm): {:?}",
        extents.map(|l| l.nanometers() as f64 / 1e6)
    );
    println!(
        "G-9 triangles {}, points {}, {:?}, {:.1}s",
        r.mesh.triangles.len(),
        r.mesh.points.len(),
        r.isolation,
        started.elapsed().as_secs_f32()
    );
    for (axis, (mesh, truth)) in extents.iter().zip(&brep).enumerate() {
        let mesh_mm = mesh.nanometers() as f64 / 1e6;
        let off = (mesh_mm - truth).abs() / truth * 100.0;
        println!("G-9 axis {axis}: mesh {mesh_mm:.6} mm, B-rep {truth:.6} mm, off {off:.4}%");
        assert!(off <= 0.5, "axis {axis} is {off}% off");
    }
}
