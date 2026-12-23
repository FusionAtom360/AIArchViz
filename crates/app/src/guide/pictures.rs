//! Draws the whole window into PNG files, with the app's own egui renderer on
//! a headless adapter. The project is a copy of the sample shop, opened by a
//! relative path, and `App::new` in a test reads no Recent list, so no
//! picture can hold a folder or a name of the machine it was drawn on.

use crate::App;
use crate::import_ui::LibraryTab;
use crate::scene::Entity;
use crate::session::Session;
use crate::statechart::Tab;
use crate::test_support::*;
use archviz_core::{Action, CreateMaterial, OpeningKind, SetOpeningStyle, StyleRequest, Uuid};
use eframe::egui;
use eframe::egui::{Pos2, Rect};
use eframe::egui_wgpu::{RenderState, Renderer, ScreenDescriptor, wgpu};
use std::path::{Path, PathBuf};

const W: u32 = 1400;
const H: u32 = 860;
/// Where the pointer rests between clicks: on the top bar, over nothing.
const IDLE: Pos2 = Pos2::new(700.0, 6.0);

struct Shots {
    ctx: egui::Context,
    rs: RenderState,
    dir: PathBuf,
}

impl Shots {
    fn new(dir: PathBuf) -> Self {
        let mut rs = crate::gpu::tests::headless().unwrap_or_else(|| panic!("no adapter"));
        rs.target_format = wgpu::TextureFormat::Rgba8Unorm;
        let renderer = Renderer::new(&rs.device, rs.target_format, Default::default());
        rs.renderer = std::sync::Arc::new(egui::mutex::RwLock::new(renderer));
        Shots {
            ctx: context(),
            rs,
            dir,
        }
    }

    /// One frame of the whole window, its textures handed to the renderer.
    fn frame(&self, app: &mut App, pointer: Pos2, events: Vec<egui::Event>) -> egui::FullOutput {
        let mut raw = input(pointer);
        raw.screen_rect = Some(Rect::from_min_size(
            Pos2::ZERO,
            egui::vec2(W as f32, H as f32),
        ));
        raw.events.extend(events);
        let mut out = self.ctx.run_ui(raw, |ui| app.layout(ui));
        let mut renderer = self.rs.renderer.write();
        for (id, deltas) in &out.textures_delta.set {
            for delta in deltas {
                renderer.update_texture(&self.rs.device, &self.rs.queue, *id, delta);
            }
        }
        out.textures_delta.clear();
        out
    }

    /// Frames until thumbnails and animations have had time to arrive.
    fn settle(&self, app: &mut App) -> egui::FullOutput {
        for _ in 0..40 {
            self.frame(app, IDLE, Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        self.frame(app, IDLE, Vec::new())
    }

    /// Clicks the first text `label` on screen.
    fn click(&self, app: &mut App, label: &str) {
        let out = self.settle(app);
        let mut texts = Vec::new();
        for clipped in &out.shapes {
            collect(&clipped.shape, &mut texts);
        }
        let at = texts
            .iter()
            .find(|(t, _)| t == label)
            .unwrap_or_else(|| panic!("{label} not drawn"))
            .1
            .center();
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        self.frame(app, at, vec![press(true)]);
        self.frame(app, at, vec![press(false)]);
    }

    fn save(&self, app: &mut App, name: &str) {
        let out = self.settle(app);
        let jobs = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        let screen = ScreenDescriptor {
            size_in_pixels: [W, H],
            pixels_per_point: 1.0,
        };
        let device = &self.rs.device;
        let size = wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        };
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let row = (W * 4).div_ceil(256) * 256;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * H),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        let extra = {
            let mut renderer = self.rs.renderer.write();
            let extra =
                renderer.update_buffers(device, &self.rs.queue, &mut encoder, &jobs, &screen);
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            renderer.render(&mut pass, &jobs, &screen);
            extra
        };
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            size,
        );
        self.rs
            .queue
            .submit(extra.into_iter().chain([encoder.finish()]));
        buffer.map_async(wgpu::MapMode::Read, .., |_| {});
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let mapped = buffer
            .get_mapped_range(..)
            .unwrap_or_else(|e| panic!("{e}"));
        let mut rgb = Vec::new();
        for y in 0..H as usize {
            let at = y * row as usize;
            for pixel in mapped[at..at + W as usize * 4].as_chunks::<4>().0 {
                rgb.extend_from_slice(&pixel[..3]);
            }
        }
        image::RgbImage::from_raw(W, H, rgb)
            .unwrap_or_else(|| panic!("size"))
            .save(self.dir.join(name))
            .unwrap_or_else(|e| panic!("{e}"));
    }
}

/// Proposes `actions` and confirms them.
fn commit(app: &mut App, what: &str, actions: Vec<Action>) {
    app.propose_actions(what, actions);
    confirm_offscreen(app);
    app.message.clear();
}

fn opening_of(app: &App, kind: OpeningKind, n: usize) -> Uuid {
    *document(app)
        .openings
        .iter()
        .filter(|(_, o)| o.kind == kind)
        .nth(n)
        .unwrap_or_else(|| panic!("no {kind:?} {n}"))
        .0
}

/// A copy of the sample shop in `work`, and the current folder moved there.
fn sample(work: &Path) {
    let (folder, _) = crate::scene::tests::shop("guide");
    let shop = work.join("Shop");
    let _ = std::fs::remove_dir_all(&shop);
    std::fs::create_dir_all(&shop).unwrap_or_else(|e| panic!("{e}"));
    for entry in std::fs::read_dir(folder).unwrap_or_else(|e| panic!("{e}")) {
        let entry = entry.unwrap_or_else(|e| panic!("{e}"));
        if entry.file_name() != "project.lock" {
            std::fs::copy(entry.path(), shop.join(entry.file_name()))
                .unwrap_or_else(|e| panic!("{e}"));
        }
    }
    std::env::set_current_dir(work).unwrap_or_else(|e| panic!("{e}"));
}

/// Run it alone: it moves the process to another folder.
#[test]
#[ignore = "draws the user guide's pictures; run it by hand, alone"]
fn guide_pictures() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap_or_else(|| panic!("no workspace"))
        .join("target/screenshots-T-508");
    std::fs::create_dir_all(dir.join("work")).unwrap_or_else(|e| panic!("{e}"));
    let s = Shots::new(dir.clone());
    let mut app = App::new();
    app.render = Some(s.rs.clone());
    s.save(&mut app, "01-start.png");

    sample(&dir.join("work"));
    app.opened(Session::open(Path::new("Shop"), Box::new(|| {})));
    app.message.clear();
    s.save(&mut app, "02-plan.png");

    app.panel.tab = Tab::Constraints;
    s.save(&mut app, "05-required.jpg");
    app.panel.tab = Tab::Inspect;

    let window = opening_of(&app, OpeningKind::Window, 0);
    let door = opening_of(&app, OpeningKind::Door, 0);
    commit(
        &mut app,
        "Door style",
        vec![Action::SetOpeningStyle(SetOpeningStyle {
            opening: door,
            style: Some(StyleRequest::Hinged {
                hinge: None,
                swing_to: None,
                swing_angle: None,
            }),
        })],
    );
    app.plan.selected = Some(Entity::Opening(door));
    s.save(&mut app, "03-door.png");

    // A change waiting for Confirm.
    app.plan.selected = None;
    app.propose_actions(
        "Delete the window",
        vec![Action::DeleteEntity(archviz_core::DeleteEntity {
            entities: archviz_core::EntitySet::new([window]).unwrap_or_else(|| panic!("set")),
        })],
    );
    s.save(&mut app, "04-confirm.png");
    app.pending = None;
    app.release();
    app.message.clear();

    app.toggle_3d();
    s.save(&mut app, "06-3d.jpg");
    app.toggle_3d();

    let materials = ["Oak boards", "Red brick", "White paint", "Gray concrete"];
    let colors = [
        [168, 124, 80],
        [150, 72, 58],
        [236, 236, 230],
        [138, 138, 140],
    ];
    for (name, color) in materials.into_iter().zip(colors) {
        commit(
            &mut app,
            "New material",
            vec![Action::CreateMaterial(CreateMaterial {
                name: name.into(),
                tile_size: None,
                proxy: archviz_core::ProxyValues::new(color, 600, 0),
                properties: Default::default(),
            })],
        );
    }
    app.import_ui.library.open = true;
    app.import_ui.library.tab = LibraryTab::Materials;
    s.click(&mut app, "Oak boards");
    s.save(&mut app, "07-library.png");
    app.import_ui.library.tab = LibraryTab::Online;
    s.click(&mut app, "Sources");
    s.save(&mut app, "08-online.png");
    app.import_ui.library.open = false;

    s.click(&mut app, "Export…");
    s.save(&mut app, "09-export.png");
}
