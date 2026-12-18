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
    let (fills, lines) = v.vertices(&model);
    assert!(!fills.is_empty() && !lines.is_empty());
    let size = [640.0, 400.0];
    let scope = rs
        .device
        .push_error_scope(eframe::egui_wgpu::wgpu::ErrorFilter::Validation);
    let mut gpu = Gpu::new(&rs);
    gpu.render(
        &rs,
        [640, 400],
        v.camera.rows(size),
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
        v.camera.rows([320.0, 200.0]),
        [0.0, 0.0, 1.0],
        &fills,
        &lines,
    );
    let again = gpu.render(
        &rs,
        [300, 200],
        v.camera.rows([300.0, 200.0]),
        [0.0, 0.0, 1.0],
        &fills,
        &lines,
    );
    assert_eq!(id, again);
}
