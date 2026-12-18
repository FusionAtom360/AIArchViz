use super::*;

const IN: i64 = 25_400_000;
const FT: i64 = 12 * IN;
const UNIT: ProjectUnit = ProjectUnit::Inches;

fn px(x: i64, y: i64) -> PixelPoint {
    PixelPoint { x, y }
}

/// A PNG of `w` x `h` pixels, encoded by the image crate.
pub(crate) fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_fn(w, h, |x, y| {
        image::Rgba([(x % 256) as u8, (y % 256) as u8, 128, 255])
    });
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .unwrap_or_else(|e| panic!("{e}"));
    out.into_inner()
}

fn jpeg(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_fn(w, h, |x, _| image::Rgb([(x % 256) as u8, 90, 200]));
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Jpeg)
        .unwrap_or_else(|e| panic!("{e}"));
    out.into_inner()
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for b in bytes {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// A PNG whose header claims `w` x `h` pixels and whose data is one
/// small compressed stream: a decompression bomb if decoded.
fn claimed_png(w: u32, h: u32) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let chunk = |out: &mut Vec<u8>, kind: &[u8], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend(data);
        out.extend(&body);
        out.extend(crc32(&body).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend(w.to_be_bytes());
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(
        &mut out,
        b"IDAT",
        &[0x78, 0x9C, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
    );
    chunk(&mut out, b"IEND", &[]);
    out
}

pub(crate) fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-underlay-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    dir
}

#[test]
fn png_and_jpeg_decode_and_anything_else_is_refused() {
    let image = decode(&png(5, 3)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(image.size(), (5, 3));
    assert_eq!(image.rgba.len(), 5 * 3 * 4);
    assert_eq!(image.rgba.get(4..8), Some(&[1, 0, 128, 255][..]));
    let image = decode(&jpeg(16, 8)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(image.size(), (16, 8));
    assert_eq!(
        decode(b"GIF89a....").err().as_deref(),
        Some("not a PNG or JPEG image")
    );
    let mut truncated = png(40, 40);
    truncated.truncate(60);
    let e = decode(&truncated).err().unwrap_or_default();
    assert!(e.starts_with("cannot read the image"), "{e}");
}

#[test]
fn oversized_images_are_refused_before_decoding() {
    let e = decode(&png(MAX_SIDE + 1, 1)).err().unwrap_or_default();
    assert!(e.contains("16,384 px on a side"), "{e}");
    let e = decode(&claimed_png(10_000, 10_000))
        .err()
        .unwrap_or_default();
    assert!(e.contains("64 megapixels"), "{e}");
    let e = decode(&claimed_png(16_000, 4_001))
        .err()
        .unwrap_or_default();
    assert!(e.contains("64 megapixels"), "{e}");
    // The largest accepted header passes the size check; this one then
    // fails on its tiny data stream instead of allocating 256 MB first.
    let e = decode(&claimed_png(8_000, 8_000)).err().unwrap_or_default();
    assert!(e.starts_with("cannot read the image"), "{e}");
}

#[test]
fn an_import_is_kept_under_its_hash_and_loads_back() {
    let dir = folder("import");
    let source = dir.join("Paper plan.png");
    let bytes = png(30, 20);
    std::fs::write(&source, &bytes).unwrap_or_else(|e| panic!("{e}"));
    let imported = import(&dir, &source).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(imported.stem, "Paper plan");
    assert_eq!(imported.image.size(), (30, 20));
    assert_eq!(imported.hash, content_hash(&bytes));
    let file = asset_file(&dir, &imported.hash, Format::Png);
    assert_eq!(
        file.file_name().map(|n| n.to_string_lossy().len()),
        Some(64 + 4)
    );
    assert_eq!(std::fs::read(&file).ok(), Some(bytes.clone()));
    assert_eq!(load(&dir, &imported.hash), Ok(imported.image.clone()));
    // Again: the same file, nothing else written.
    import(&dir, &source).unwrap_or_else(|e| panic!("{e}"));
    let files = std::fs::read_dir(dir.join("assets"))
        .map(Iterator::count)
        .ok();
    assert_eq!(files, Some(1));
    // A changed file is refused.
    std::fs::write(&file, png(31, 20)).unwrap_or_else(|e| panic!("{e}"));
    let e = load(&dir, &imported.hash).err().unwrap_or_default();
    assert!(e.contains("has changed since it was imported"), "{e}");
    let missing = content_hash(b"other");
    assert!(load(&dir, &missing).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// SHA-256 of "abc" (FIPS 180-2).
#[test]
fn the_content_hash_is_sha256() {
    assert_eq!(
        content_hash(b"abc").as_str(),
        "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

fn known(a: PixelPoint, b: PixelPoint, nm: i64) -> KnownDistance {
    KnownDistance {
        pixel_a: a,
        pixel_b: b,
        distance: measured(Length::from_nanometers(nm)),
    }
}

fn point(x: i64, y: i64) -> Point {
    Point {
        x: Length::from_nanometers(x),
        y: Length::from_nanometers(y),
    }
}

fn close(a: World, b: World) -> bool {
    (a.0 - b.0).abs() <= 2 && (a.1 - b.1).abs() <= 2
}

#[test]
fn a_calibrated_placement_puts_the_points_where_the_calibration_says() {
    let origin = (10 * FT, -4 * FT);
    for (a, b) in [
        (px(120, 88), px(2520, 88)),
        (px(2520, 88), px(120, 88)),
        (px(120, 1528), px(120, 88)),
        (px(10, 10), px(310, 410)),
    ] {
        for heading in [
            Direction::PosX,
            Direction::NegX,
            Direction::PosY,
            Direction::NegY,
        ] {
            let c = known(a, b, 20 * FT);
            let p = Placement::calibrated(&c, point(origin.0, origin.1), heading)
                .unwrap_or_else(|| panic!("placement"));
            let at = |q: PixelPoint| p.to_world((q.x as f64, q.y as f64));
            assert!(close(at(a), origin), "{:?}", at(a));
            let (ux, uy) = unit(heading);
            let far = (
                origin.0 + (ux * (20 * FT) as f64) as i64,
                origin.1 + (uy * (20 * FT) as f64) as i64,
            );
            assert!(close(at(b), far), "{heading:?}: {:?} vs {far:?}", at(b));
            // A pixel reads back from its world position.
            for q in [a, b, px(700, 300)] {
                let w = at(q);
                assert_eq!(p.pixel_at((4000, 4000), w), Some(q));
            }
            // Not a mirror image: image right-of-line stays right of it.
            let [m0, m1, m2, m3] = p.m;
            assert!(m0 * m3 - m1 * m2 < 0.0, "image Y down flips once");
        }
    }
    let none = known(px(3, 3), px(3, 3), FT);
    assert_eq!(
        Placement::calibrated(&none, point(0, 0), Direction::PosX),
        None
    );
}

#[test]
fn the_image_is_upright_with_a_horizontal_line_to_plus_x() {
    let c = known(px(0, 0), px(100, 0), 100 * IN);
    let p = Placement::calibrated(&c, point(0, 0), Direction::PosX)
        .unwrap_or_else(|| panic!("placement"));
    // Down the image is down the plan (-Y).
    assert!(close(p.to_world((0.0, 50.0)), (0, -50 * IN)));
    assert_eq!(
        p.corners((100, 50)),
        [
            (-IN / 2, IN / 2),
            (99 * IN + IN / 2, IN / 2),
            (99 * IN + IN / 2, -49 * IN - IN / 2),
            (-IN / 2, -49 * IN - IN / 2)
        ]
    );
    assert_eq!(nearest_direction(px(0, 0), px(100, 3)), Direction::PosX);
    assert_eq!(nearest_direction(px(0, 0), px(-100, 3)), Direction::NegX);
    assert_eq!(nearest_direction(px(0, 100), px(3, 0)), Direction::PosY);
    assert_eq!(nearest_direction(px(0, 0), px(3, 100)), Direction::NegY);
}

#[test]
fn a_fitted_image_lies_inside_the_view() {
    let p = Placement::fit((400, 200), (0, 0), (40 * FT, 40 * FT));
    let [tl, tr, br, bl] = p.corners((400, 200));
    assert_eq!(tl, (0, 40 * FT));
    assert_eq!(tr, (40 * FT, 40 * FT));
    assert_eq!(br, (40 * FT, 20 * FT));
    assert_eq!(bl, (0, 20 * FT));
    assert_eq!(p.pixel_at((400, 200), (0, 0)), None, "below the image");
    assert_eq!(
        p.pixel_at((400, 200), (FT / 20, 40 * FT - FT / 20)),
        Some(px(0, 0))
    );
}

/// Picks the calibration through world clicks, as the plan reports them.
pub(crate) fn calibrate(tool: &mut Calibration, clicks: &[PixelPoint], origin: World) {
    let world =
        |tool: &Calibration, q: PixelPoint| tool.placement(UNIT).to_world((q.x as f64, q.y as f64));
    let mut clicks = clicks.iter();
    for step in [Step::First, Step::Second] {
        assert_eq!(tool.step(), step);
        let q = *clicks.next().unwrap_or_else(|| panic!("click"));
        let w = world(tool, q);
        assert_eq!(tool.click(UNIT, w, (0, 0)), Ok(()));
    }
    assert_eq!(tool.step(), Step::Origin);
    assert_eq!(tool.click(UNIT, (1, 1), origin), Ok(()));
    for q in clicks {
        let w = world(tool, *q);
        assert_eq!(tool.click(UNIT, w, (0, 0)), Ok(()));
    }
}

#[test]
fn a_calibration_proposes_create_underlay_with_its_residual() {
    let start = Placement::fit((3000, 2000), (0, 0), (60 * FT, 40 * FT));
    let hash = content_hash(b"scan");
    let mut tool = Calibration::new(
        Target::New {
            name: "Paper plan".into(),
            image: hash.clone(),
        },
        (3000, 2000),
        start,
    );
    assert_eq!(
        tool.click(UNIT, (-FT, -FT), (0, 0)),
        Err("click on the image")
    );
    let first = tool.start.to_world((120.0, 88.0));
    tool.click(UNIT, first, (0, 0))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        tool.click(UNIT, first, (0, 0)),
        Err("pick a second, different point")
    );
    tool.a = None;
    tool.distance = "20'".into();
    tool.check_distance = "12' 1/4\"".into();
    calibrate(
        &mut tool,
        &[px(120, 88), px(2520, 88), px(120, 88), px(120, 1528)],
        (2 * FT, 0),
    );
    assert_eq!(tool.step(), Step::Ready);
    assert_eq!(
        tool.residual(UNIT),
        Some(Ok(Length::from_nanometers(IN / 4)))
    );
    let storey = Uuid::from_bytes([1; 16]);
    assert_eq!(
        tool.action(storey, UNIT),
        Ok(Action::CreateUnderlay(CreateUnderlay {
            name: "Paper plan".into(),
            storey,
            image: hash,
            calibration: known(px(120, 88), px(2520, 88), 20 * FT),
            origin: point(2 * FT, 0),
            heading: Direction::PosX,
            check: Some(known(px(120, 88), px(120, 1528), 12 * FT + IN / 4)),
        }))
    );
    // Calibrated, the check's ends lie 12 ft apart on the plan.
    let p = tool.placement(UNIT);
    assert!(close(p.to_world((120.0, 88.0)), (2 * FT, 0)));
    assert!(close(p.to_world((120.0, 1528.0)), (2 * FT, -12 * FT)));
}

#[test]
fn a_recalibration_proposes_set_underlay_calibration() {
    let id = Uuid::from_bytes([7; 16]);
    let start = Placement::fit((500, 500), (0, 0), (10 * FT, 10 * FT));
    let mut tool = Calibration::new(Target::Existing(id), (500, 500), start);
    tool.distance = "10'".into();
    calibrate(&mut tool, &[px(10, 400), px(10, 100)], (0, FT));
    tool.direction = Some(Direction::NegY);
    assert_eq!(tool.residual(UNIT), None, "no check");
    assert_eq!(
        tool.action(Uuid::from_bytes([1; 16]), UNIT),
        Ok(Action::SetUnderlayCalibration(SetUnderlayCalibration {
            underlay: id,
            calibration: known(px(10, 400), px(10, 100), 10 * FT),
            origin: point(0, FT),
            heading: Direction::NegY,
            check: None,
        }))
    );
    // Unfinished or untyped values are named, not proposed.
    tool.distance = "1/32\"".into();
    let e = tool.action(id, UNIT).err().unwrap_or_default();
    assert!(e.starts_with("known distance:"), "{e}");
    tool.distance = "10'".into();
    tool.check_a = Some(px(1, 1));
    let e = tool.action(id, UNIT).err().unwrap_or_default();
    assert!(e.contains("check distance"), "{e}");
    tool.clear_check();
    assert!(tool.action(id, UNIT).is_ok());
}

#[test]
fn the_summary_shows_the_residual() {
    let u = Underlay {
        name: "Paper plan".into(),
        storey: Uuid::from_bytes([1; 16]),
        image: Uuid::from_bytes([2; 16]),
        calibration: known(px(120, 88), px(2520, 88), 20 * FT),
        origin: point(0, 0),
        heading: archviz_core::Millidegrees::of_direction(Direction::PosX),
        check: Some(archviz_core::CalibrationCheck {
            known: known(px(120, 88), px(120, 1528), 12 * FT + IN / 4),
            residual: Length::from_nanometers(IN / 4),
        }),
    };
    assert_eq!(
        summary(&u),
        [
            "Underlay \"Paper plan\"",
            "Known distance 20'-0\" between pixels (120, 88) and (2520, 88), toward +X from (0'-0\", 0'-0\")",
            "Residual 0'-0 1/4\" (0.2%): check 12'-0 1/4\" reads 12'-0\"",
        ]
    );
    let none = Underlay { check: None, ..u };
    assert_eq!(
        summary(&none).last().map(String::as_str),
        Some("No check distance: Recalibrate and add one to see the residual")
    );
}
