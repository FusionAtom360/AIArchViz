use super::*;

const FT: i128 = 304_800_000;
const MILE: i128 = 5280 * FT;
const SIZE: [f64; 2] = [1280.0, 720.0];

fn building() -> (P3, P3) {
    ([MILE, MILE, 0], [MILE + 60 * FT, MILE + 40 * FT, 12 * FT])
}

fn fitted() -> Camera {
    let mut c = Camera::default();
    let (a, b) = building();
    c.fit(a, b);
    c
}

/// The world point the pose says the eye is at, plus `metres` along
/// the direction its heading and pitch give.
fn along_pose(pose: &CameraPose, nm: f64) -> P3 {
    let h = f64::from(pose.heading.value()).to_radians() / 1000.0;
    let p = f64::from(pose.pitch.value()).to_radians() / 1000.0;
    let d = [p.cos() * h.cos(), p.cos() * h.sin(), p.sin()];
    let e = [pose.x, pose.y, pose.z].map(|l| i128::from(l.nanometers()));
    [0, 1, 2].map(|k| e[k] + (d[k] * nm).round() as i128)
}

fn assert_context_matches(c: &Camera) {
    let pose = c.pose();
    // The eye: the anchor plus the offset, to the nanometer.
    for (k, l) in [pose.x, pose.y, pose.z].iter().enumerate() {
        let want = i128::from(c.anchor[k]) + c.eye[k].round() as i128;
        assert_eq!(i128::from(l.nanometers()), want);
    }
    // A point 30 ft ahead along the pose's heading and pitch lies on
    // the screen center, within a millidegree of rounding (0.0055 mm
    // at 30 ft, well under a pixel).
    let ahead = along_pose(&pose, 30.0 * FT as f64);
    let px = c.project(ahead, SIZE).unwrap_or_else(|| panic!("behind"));
    assert!((px[0] - SIZE[0] / 2.0).abs() < 0.05, "{px:?}");
    assert!((px[1] - SIZE[1] / 2.0).abs() < 0.05, "{px:?}");
    // The right vector is the heading less a quarter turn (9.3).
    let h = f64::from(pose.heading.value()).to_radians() / 1000.0;
    let r = c.right();
    assert!((r[0] - h.sin()).abs() < 1e-4 && (r[1] + h.cos()).abs() < 1e-4);
    assert_eq!(r[2], 0.0);
}

#[test]
fn view_context_matches_the_camera() {
    let mut c = fitted();
    assert_context_matches(&c);
    c.drag(123.4, -40.25);
    assert_context_matches(&c);
    c.pan(17.5, 3.25, SIZE[1]);
    c.zoom(0.37);
    assert_context_matches(&c);
    c.mode = Mode::Walk;
    c.walk(3.0 * FT as f64, -1.5 * FT as f64, 0.25 * FT as f64);
    c.drag(-700.0, 400.0);
    assert_context_matches(&c);
    let (a, b) = (Uuid::from_bytes([2; 16]), Uuid::from_bytes([1; 16]));
    let ctx = c.context(&[a, b, a], Some(b));
    assert_eq!(ctx.selection, vec![b, a]);
    assert_eq!(ctx.hovered, Some(b));
    assert_eq!(ctx.frame, ViewFrame::ThreeD(c.pose()));
}

#[test]
fn known_headings_read_exactly() {
    let mut c = fitted();
    assert_eq!(c.pose().heading.value(), 45_000);
    assert_eq!(c.pose().pitch.value(), -30_000);
    // Turn left a quarter turn: the heading grows (counterclockwise).
    c.drag(-std::f64::consts::FRAC_PI_2 / TURN_PER_PX, 0.0);
    assert_eq!(c.pose().heading.value(), 135_000);
    c.drag(-std::f64::consts::PI / TURN_PER_PX, 0.0);
    assert_eq!(c.pose().heading.value(), 315_000);
    c.drag(0.0, 1e6);
    assert_eq!(c.pose().pitch.value(), -89_000);
}

#[test]
fn fit_shows_the_whole_box_a_mile_from_the_origin() {
    let c = fitted();
    let (a, b) = building();
    for i in 0..8 {
        let p = [0, 1, 2].map(|k| if i >> k & 1 == 0 { a[k] } else { b[k] });
        let px = c.project(p, SIZE).unwrap_or_else(|| panic!("behind"));
        assert!((0.0..=SIZE[0]).contains(&px[0]) && (0.0..=SIZE[1]).contains(&px[1]));
    }
}

/// Frame selected (T-223): the box fills the view, from where the eye
/// was looking, in a wide window or a tall one.
#[test]
fn frame_keeps_the_heading_and_shows_the_whole_box() {
    let mut c = fitted();
    c.drag(31.0, 12.0);
    let before = c.pose();
    let a = [MILE + 10 * FT, MILE + 5 * FT, 0];
    let b = [MILE + 14 * FT, MILE + 6 * FT, 8 * FT];
    for size in [SIZE, [360.0, 720.0]] {
        let mut framed = c.clone();
        framed.frame(a, b, size[0] / size[1]);
        let pose = framed.pose();
        assert_eq!((pose.heading, pose.pitch), (before.heading, before.pitch));
        let mut widest: f64 = 0.0;
        for i in 0..8 {
            let p = [0, 1, 2].map(|k| if i >> k & 1 == 0 { a[k] } else { b[k] });
            let px = framed.project(p, size).unwrap_or_else(|| panic!("behind"));
            assert!(
                (0.0..=size[0]).contains(&px[0]) && (0.0..=size[1]).contains(&px[1]),
                "{px:?} off {size:?}"
            );
            widest = widest
                .max((px[0] - size[0] / 2.0).abs() / size[0])
                .max((px[1] - size[1] / 2.0).abs() / size[1]);
        }
        // It fills the view: some corner is well out from the middle (the
        // box is framed by its bounding sphere, so a thin one has slack).
        assert!(widest > 0.15, "{widest} of {size:?}");
    }
}

#[test]
fn a_ray_through_a_projected_point_hits_it() {
    let mut c = fitted();
    c.drag(31.0, 12.0);
    let (a, _) = building();
    let px = c.project(a, SIZE).unwrap_or_else(|| panic!("behind"));
    let d = c.ray(px, SIZE);
    let v = c.relative(a);
    let along = dot(v, d);
    let miss = add(v, d, -along);
    // Within a micrometer at about 100 ft.
    assert!(dot(miss, miss).sqrt() < 1_000.0, "{miss:?}");
}

#[test]
fn orbit_keeps_the_target_and_pan_moves_it_with_the_pointer() {
    let mut c = fitted();
    let target = c.target();
    c.drag(250.0, 80.0);
    let t2 = c.target();
    assert!((0..3).all(|k| (t2[k] - target[k]).abs() < 1.0));
    // A pan of 10 px moves a point at the target 10 px on screen.
    let tp = |c: &Camera| {
        let t = c.target();
        [0, 1, 2].map(|k| i128::from(c.anchor[k]) + t[k].round() as i128)
    };
    let p = tp(&c);
    let before = c.project(p, SIZE).unwrap_or_else(|| panic!());
    c.pan(10.0, -4.0, SIZE[1]);
    let after = c.project(p, SIZE).unwrap_or_else(|| panic!());
    assert!((after[0] - before[0] - 10.0).abs() < 1e-3);
    assert!((after[1] - before[1] + 4.0).abs() < 1e-3);
}

#[test]
fn look_at_centers_the_point_a_mile_from_the_origin() {
    let mut c = fitted();
    c.drag(77.0, -21.0);
    let p = [MILE + 7, MILE - 3, 5 * FT + 1];
    c.look_at(p, 8.0 * FT as f64);
    let px = c.project(p, SIZE).unwrap_or_else(|| panic!("behind"));
    assert!((px[0] - SIZE[0] / 2.0).abs() < 1e-6 && (px[1] - SIZE[1] / 2.0).abs() < 1e-6);
    // A micrometer off the point still moves it on screen at 8 ft
    // (about 3e-4 px): nothing is lost to the mile from the origin.
    let q = [p[0] + 1_000, p[1], p[2]];
    let qx = c.project(q, SIZE).unwrap_or_else(|| panic!("behind"));
    assert!((qx[0] - px[0]).hypot(qx[1] - px[1]) > 1e-4);
}

#[test]
fn zoom_stops_at_one_sixteenth_inch() {
    let mut c = fitted();
    for _ in 0..1000 {
        c.zoom(0.5);
    }
    assert_eq!(c.distance, MIN_DISTANCE);
    assert!(c.near() < MIN_DISTANCE);
}
