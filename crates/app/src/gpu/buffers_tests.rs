//! A scene larger than one GPU buffer is split over several, and draws the
//! same picture.

use eframe::egui_wgpu::{RenderState, wgpu};

use super::tests::{block_on, headless};
use super::{Gpu, Vertex};

/// A renderer whose device takes no buffer over `max` bytes.
fn limited(max: u64) -> Option<RenderState> {
    let mut rs = headless()?;
    let (device, queue) = block_on(rs.adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits {
            max_buffer_size: max,
            ..wgpu::Limits::default()
        },
        ..wgpu::DeviceDescriptor::default()
    }))
    .map_err(|e| eprintln!("SKIPPED: no wgpu device with a {max} byte buffer limit: {e}"))
    .ok()?;
    let renderer = eframe::egui_wgpu::Renderer::new(&device, rs.target_format, Default::default());
    rs.renderer = std::sync::Arc::new(eframe::egui::mutex::RwLock::new(renderer));
    rs.device = device;
    rs.queue = queue;
    Some(rs)
}

/// `n` small triangles in a grid over the view, colored by position, so a
/// missing or misplaced run of vertices changes the picture.
fn grid(n: usize) -> Vec<Vertex> {
    let side = (n as f64).sqrt().ceil() as usize;
    let step = 2.0 / side as f32;
    (0..n)
        .flat_map(|i| {
            let (col, row) = (i % side, i / side);
            let (x, y) = (-1.0 + col as f32 * step, -1.0 + row as f32 * step);
            let color = [col as f32 / side as f32, row as f32 / side as f32, 0.5, 1.0];
            [[x, y], [x + step, y], [x, y + step]].map(|p| Vertex {
                pos: [p[0], p[1], 0.5],
                normal: [0.0, 0.0, 1.0],
                color,
            })
        })
        .collect()
}

/// Passes x, y, z straight through to the clip position.
const ROWS: [[f32; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];
const LIGHT: [f32; 3] = [0.0, 0.0, 1.0];
const SIZE: [u32; 2] = [256, 256];

fn picture(rs: &RenderState, fills: &[Vertex], lines: &[Vertex]) -> Vec<u8> {
    let mut gpu = Gpu::new(rs);
    gpu.render(rs, SIZE, ROWS, LIGHT, fills, lines);
    gpu.read(rs).expect("read back").0
}

#[test]
fn a_scene_over_one_buffer_draws_like_one_within_it() {
    // 40,000 triangles are 4.8 MB, against a 1 MiB limit.
    let (Some(small), Some(whole)) = (limited(1 << 20), headless()) else {
        return;
    };
    let fills = grid(40_000);
    let lines: Vec<Vertex> = grid(10_001)[..30_002]
        .iter()
        .map(|v| Vertex {
            normal: [0.0; 3],
            color: [0.0, 0.0, 0.0, 1.0],
            ..*v
        })
        .collect();
    let scope = small.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let split = picture(&small, &fills, &lines);
    assert!(block_on(scope.pop()).is_none());
    assert!(split == picture(&whole, &fills, &lines), "pictures differ");
}

#[test]
fn a_patch_across_a_buffer_boundary_and_into_the_lines_is_drawn() {
    let (Some(small), Some(whole)) = (limited(1 << 20), headless()) else {
        return;
    };
    let mut fills = grid(20_000);
    let lines = grid(2)[..4].to_vec();
    let mut gpu = Gpu::new(&small);
    gpu.render(&small, SIZE, ROWS, LIGHT, &fills, &lines);
    // Repaint everything from the middle of the first buffer onwards.
    let first = 9_000;
    for v in &mut fills[first..] {
        v.color = [1.0, 0.0, 0.0, 1.0];
    }
    let mut patch = fills[first..].to_vec();
    patch.extend_from_slice(&lines);
    gpu.patch(&small, first, &patch);
    gpu.draw(&small, SIZE, ROWS, LIGHT);
    let patched = gpu.read(&small).expect("read back").0;
    assert!(
        patched == picture(&whole, &fills, &lines),
        "pictures differ"
    );
}

#[test]
fn an_upload_after_a_larger_one_leaves_nothing_behind() {
    let (Some(small), Some(whole)) = (limited(1 << 20), headless()) else {
        return;
    };
    let mut gpu = Gpu::new(&small);
    gpu.render(&small, SIZE, ROWS, LIGHT, &grid(40_000), &[]);
    gpu.render(&small, SIZE, ROWS, LIGHT, &grid(4), &[]);
    let after = gpu.read(&small).expect("read back").0;
    assert!(after == picture(&whole, &grid(4), &[]), "pictures differ");
}
