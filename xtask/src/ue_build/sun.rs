//! T-565: the L-room with a window east and west and lit fixtures, for moving
//! the sun.
//!
//! `cargo test -p archviz-xtask -- --ignored ue_sun_probe --nocapture` holds T
//! in the running game, off screen, and leaves pictures of day, dusk and night
//! in `target/g22-shots`.
//!
//! `cargo test -p archviz-xtask -- --ignored g22_package --nocapture` writes
//! `target/g22`, the room the owner looks at for gate G-22.

use std::path::Path;

use archviz_core::{
    DaylightSaving, Document, Fixture, Length, Microdegrees, MonthDay, OpeningKind, Site, Source,
    Sourced, UtcOffset, Uuid, VariantKind, VariantSlot,
};

use super::color_temperature::{add, preset};
use super::glass::{
    IN, bookmark, l_room, run_rendered, run_rendered_at, scratch, with_window, write,
};

fn inches(v: i64) -> Length {
    Length::from_nanometers(v * IN)
}

/// The L-room with its own window in the east, a slider in the west, two cans
/// and a fluorescent strip, so no room is ever pitch black. E on the floor or
/// ceiling switches the lamps off and on: beside them the sun hardly shows
/// indoors (Q-165).
fn room(doc: Document) -> Result<Document, String> {
    let mut doc = with_window(doc)?;
    let can = Fixture::can_light(inches(6)).map_err(|e| e.to_string())?;
    let strip = Fixture::fluorescent(2, inches(48), inches(0)).map_err(|e| e.to_string())?;
    add(&mut doc, can, 101, &[(60, 48), (180, 48)])?;
    add(&mut doc, strip, 109, &[(48, 140)])?;
    let space = *doc.spaces.keys().next().ok_or("the L-room has no room")?;
    let presets = [
        (
            Uuid::from_bytes([210; 16]),
            preset(&doc, "Lamps on", 100, None),
        ),
        (
            Uuid::from_bytes([211; 16]),
            preset(&doc, "Lamps off", 0, None),
        ),
    ];
    let options = presets.iter().map(|(id, _)| *id).collect();
    doc.lighting_presets.extend(presets);
    doc.variant_slots.insert(
        Uuid::from_bytes([212; 16]),
        VariantSlot {
            owner: space,
            kind: VariantKind::Lighting,
            face: None,
            options,
            selected: Uuid::from_bytes([210; 16]),
        },
    );
    doc.camera_bookmarks.clear();
    bookmark(&mut doc, 1, "1 Facing the west window", (12, 4), 180);
    bookmark(&mut doc, 2, "2 Facing the east window", (7, 4), 0);
    bookmark(&mut doc, 3, "3 Outside, southwest", (-16, 2), 25);
    bookmark(&mut doc, 4, "4 North arm", (4, 13), 270);
    doc.default_walk_start = Some(Uuid::from_bytes([1; 16]));
    Ok(doc)
}

pub(super) fn package(root: &Path, work: &Path, dir: &Path) -> Result<(), String> {
    write(&room(l_room(root, work)?)?, dir)
}

/// Two windows for the sun to come through and three lit fixtures.
#[test]
fn the_sun_room_exports() -> Result<(), String> {
    let root = crate::workspace_root();
    let out = scratch("sun-export");
    package(&root, &out.join("work"), &out.join("g22"))?;
    let text =
        std::fs::read_to_string(out.join("g22").join("scene.json")).map_err(|e| e.to_string())?;
    let scene: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let elements = scene["elements"].as_array().cloned().unwrap_or_default();
    let count = |kind: &str| elements.iter().filter(|e| e["kind"] == kind).count();
    assert_eq!(count("window"), 2);
    let doc = room(l_room(&root, &out.join("work2"))?)?;
    assert_eq!(
        doc.occurrences
            .values()
            .filter(|o| o.light.is_some())
            .count(),
        3
    );
    assert_eq!(
        doc.openings
            .values()
            .filter(|o| o.kind == OpeningKind::Window)
            .count(),
        2
    );
    std::fs::remove_dir_all(&out).map_err(|e| e.to_string())
}

#[test]
#[ignore = "writes target/g22 for the owner's gate"]
fn g22_package() -> Result<(), String> {
    let root = crate::workspace_root();
    let out = root.join("target").join("g22");
    let _ = std::fs::remove_dir_all(&out);
    let work = scratch("g22");
    package(&root, &work, &out)?;
    println!("{}", out.display());
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}

/// T, the mouse, the wheel and Backspace pressed in the game move the sun,
/// and the pictures stay in `target/g22-shots`.
#[cfg(windows)]
#[test]
#[ignore = "needs UE 5.8 and a GPU"]
fn ue_sun_probe() -> Result<(), String> {
    let root = crate::workspace_root();
    let shots = root.join("target").join("g22-shots");
    let work = scratch("sun-probe");
    let _ = std::fs::remove_dir_all(&shots);
    let dir = shots.join("room");
    package(&root, &work, &dir)?;
    run_rendered(
        &root,
        "SunProbe",
        &[("ArchVizPackage", &dir), ("ArchVizSunShots", &shots)],
        &shots.join("editor.log"),
        true,
    )?;
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}

/// Chicago, north at the top of the plan, June 21.
fn site() -> Site {
    fn stated<T>(value: T) -> Sourced<T> {
        Sourced {
            value,
            source: Source::UserStated,
        }
    }
    Site {
        latitude: stated(Microdegrees(41_880_000)),
        longitude: stated(Microdegrees(-87_630_000)),
        utc_offset: stated(UtcOffset(-360)),
        daylight_saving: stated(DaylightSaving::UsCanada),
        north_bearing: stated(Microdegrees(0)),
        default_date: stated(MonthDay { month: 6, day: 21 }),
    }
}

/// The sun by date and time in the running game at 1280x720 and 1920x1080
/// (T-603): T tapped and held, the HUD's line and the Light tab, with and
/// without a site, pictured in `target/T-603`.
#[cfg(windows)]
#[test]
#[ignore = "needs UE 5.8 and a GPU"]
fn ue_clock_probe() -> Result<(), String> {
    let root = crate::workspace_root();
    let shots = root.join("target").join("T-603");
    std::fs::create_dir_all(&shots).map_err(|e| e.to_string())?;
    let work = scratch("clock-probe");
    let (plain, sited) = (work.join("plain"), work.join("sited"));
    let mut doc = room(l_room(&root, &work.join("work"))?)?;
    write(&doc, &plain)?;
    doc.site = Some(site());
    write(&doc, &sited)?;
    for size in [(1280, 720), (1920, 1080)] {
        run_rendered_at(
            &root,
            "ClockProbe",
            &[
                ("ArchVizPackage", &sited),
                ("ArchVizNoSitePackage", &plain),
                ("ArchVizClockShots", &shots),
            ],
            &shots.join(format!("clock-{}.log", size.1)),
            true,
            size,
        )?;
    }
    std::fs::remove_dir_all(&work).map_err(|e| e.to_string())
}
