use super::*;

#[test]
fn the_section_reads_its_offset_on_the_grid() {
    let mut v = Viewer::new();
    assert_eq!(v.section(ProjectUnit::Inches), None);
    v.section_on = true;
    v.section_text = "-2'-6 1/2\"".to_string();
    v.section_axis = 1;
    v.keep_below = false;
    assert_eq!(
        v.section(ProjectUnit::Inches),
        Some(Ok(Section {
            axis: 1,
            at: -(30 * 25_400_000 + 12_700_000),
            keep_below: false,
        }))
    );
    v.section_text = "1/32\"".to_string();
    assert!(matches!(v.section(ProjectUnit::Inches), Some(Err(e)) if e.contains("1/16")));
}

/// The renderer runs on this machine's adapter without a validation
/// error, and draws the shop: the clear color is not everywhere, and the
/// pixel at the model's center is not background.
#[test]
fn the_shop_renders_on_the_gpu() {
    let Some(rs) = crate::gpu::tests::headless() else {
        eprintln!("no wgpu adapter here: skipped");
        return;
    };
    let (_, doc) = crate::scene::tests::shop("viewer-gpu");
    let mut v = Viewer::new();
    v.refresh(1, || doc);
    let model = v
        .shown(1, None)
        .cloned()
        .unwrap_or_else(|| panic!("no model"));
    let mut buffered = frame::Buffered::default();
    let lit = frame::Lit::default();
    let frame::Update::All(fills, lines) = buffered.update((1, None), &model, &v.decals, lit)
    else {
        panic!("the first frame writes everything")
    };
    assert!(!fills.is_empty() && !lines.is_empty());
    let origin = buffered.origin();
    let size = [640.0, 400.0];
    let scope = rs
        .device
        .push_error_scope(eframe::egui_wgpu::wgpu::ErrorFilter::Validation);
    let mut gpu = Gpu::new(&rs);
    gpu.render(
        &rs,
        [640, 400],
        frame::rows(&v.camera, size, origin),
        [0.0, 0.0, 1.0],
        &fills,
        &lines,
    );
    let (pixels, [w, h]) = gpu.read(&rs).unwrap_or_else(|| panic!("no readback"));
    let error = crate::gpu::tests::block_on(scope.pop());
    assert!(error.is_none(), "{error:?}");
    assert_eq!((w, h), (640, 400));
    let clear = pixels[0..4].to_vec();
    let drawn = pixels.chunks(4).filter(|p| *p != clear.as_slice()).count();
    assert!(
        drawn > (w * h / 10) as usize,
        "{drawn} of {} pixels drawn",
        w * h
    );
    let center = ((h / 2 * w + w / 2) * 4) as usize;
    assert_ne!(&pixels[center..center + 4], clear.as_slice());
    // Resizing reuses the egui texture id.
    let id = gpu.render(
        &rs,
        [320, 200],
        frame::rows(&v.camera, [320.0, 200.0], origin),
        [0.0, 0.0, 1.0],
        &fills,
        &lines,
    );
    let again = gpu.render(
        &rs,
        [300, 200],
        frame::rows(&v.camera, [300.0, 200.0], origin),
        [0.0, 0.0, 1.0],
        &fills,
        &lines,
    );
    assert_eq!(id, again);
}

/// T-333l: the slider's ends are core's padded box of the model on the axis,
/// counted in steps of 1/16 in.
#[test]
fn the_slider_range_comes_from_core_and_the_model_bounds() {
    let (_, doc) = crate::scene::tests::shop("viewer-slider-range");
    let mut v = Viewer::new();
    assert_eq!(v.section_steps(), None, "no model yet");
    v.refresh(1, || doc);
    let (lo, hi) = v
        .model()
        .and_then(Model::bounds)
        .unwrap_or_else(|| panic!("no bounds"));
    let step = archviz_core::SECTION_STEP.nanometers();
    for axis in 0..3 {
        v.section_axis = axis;
        let nm = |x: i128| archviz_core::Length::from_nanometers(x as i64);
        let (a, b) = archviz_core::section_range(nm(lo[axis]), nm(hi[axis]))
            .unwrap_or_else(|| panic!("no range"));
        assert_eq!(
            v.section_steps(),
            Some(a.nanometers() / step..=b.nanometers() / step),
            "axis {axis}"
        );
    }
}

/// T-333l done when: the slider and the typed value agree.
#[test]
fn the_slider_and_the_typed_value_agree() {
    let (_, doc) = crate::scene::tests::shop("viewer-slider-agree");
    let mut v = Viewer::new();
    v.refresh(1, || doc);
    v.section_on = true;
    let step = archviz_core::SECTION_STEP.nanometers();
    let at = |v: &Viewer| match v.section(ProjectUnit::Inches) {
        Some(Ok(s)) => s.at,
        other => panic!("{other:?}"),
    };
    // A slider move sets the typed text, which reads back to the same step.
    for index in [0, 1, 100, 768, -5, -193, 17] {
        v.set_section_position(index);
        assert_eq!(at(&v), index * step, "step {index}: {}", v.section_text);
        assert_eq!(v.section_position(ProjectUnit::Inches), index);
    }
    // A typed value moves the slider.
    v.section_text = "4'".to_string();
    assert_eq!(v.section_position(ProjectUnit::Inches), 768);
    v.section_text = "-1'-3 1/16\"".to_string();
    assert_eq!(v.section_position(ProjectUnit::Inches), -(15 * 16 + 1));
    // A typed value that does not read leaves the slider where it was; the
    // section is not drawn until it reads.
    v.section_text = "four".to_string();
    assert_eq!(v.section_position(ProjectUnit::Inches), -(15 * 16 + 1));
    assert!(matches!(v.section(ProjectUnit::Inches), Some(Err(_))));
    // A typed value past the ends keeps its text; the slider stops at its end.
    v.section_text = "1000'".to_string();
    let end = v.section_steps().map(|r| *r.end());
    assert_eq!(Some(v.section_position(ProjectUnit::Inches)), end);
    assert_eq!(at(&v), 1000 * 304_800_000);
}
