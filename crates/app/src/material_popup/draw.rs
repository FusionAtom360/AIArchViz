//! The pieces the material popup draws: the closed field, a swatch and the
//! larger picture (T-572).

use eframe::egui;

use super::entries::Entry;
use super::{CELL, DETAIL, HEIGHT, LARGE, SWATCH};
use crate::assets_ui::class_name;
use crate::browser::items::Size;
use crate::browser::thumbs::Pictures;
use crate::browser::view::{fidelity_name, size_words};

/// The closed field: the name, cut to fit, and a small triangle.
pub(super) fn button(ui: &mut egui::Ui, name: &str) -> egui::Response {
    // Never narrower than "(not chosen)", which a grid cell would cut.
    let width = ui.available_width().clamp(130.0, 220.0);
    let response = ui
        .scope(|ui| {
            ui.set_max_width(width);
            let button = egui::Button::new(name)
                .truncate()
                .right_text("    ")
                .min_size(egui::vec2(100.0_f32.min(width), 0.0));
            ui.add(button)
        })
        .inner;
    let at = egui::pos2(response.rect.right() - 10.0, response.rect.center().y);
    let color = ui.visuals().text_color();
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            at + egui::vec2(-4.0, -2.0),
            at + egui::vec2(4.0, -2.0),
            at + egui::vec2(0.0, 3.0),
        ],
        color,
        egui::Stroke::NONE,
    ));
    response
}

pub(super) fn paint(
    ui: &egui::Ui,
    rect: egui::Rect,
    entry: &Entry,
    size: u32,
    pictures: &mut Pictures,
) {
    let picture = pictures.get(&entry.item.key, size, &entry.item.thumb);
    match picture.texture {
        Some(texture) => {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter()
                .image(texture.id(), rect, uv, egui::Color32::WHITE);
        }
        None => {
            ui.painter()
                .rect_filled(rect, 2.0, ui.visuals().extreme_bg_color);
        }
    }
}

/// One cell: the picture, when there is a material, and the words under it.
pub(super) fn swatch(
    ui: &mut egui::Ui,
    words: &str,
    entry: Option<&Entry>,
    on: bool,
    pictures: &mut Pictures,
) -> egui::Response {
    let size = match entry {
        Some(_) => CELL,
        None => egui::vec2(CELL.x, 22.0),
    };
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let visuals = ui.visuals();
    let color = visuals.text_color();
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, 2.0, visuals.widgets.hovered.weak_bg_fill);
    }
    if on {
        let stroke = egui::Stroke::new(2.0, visuals.selection.bg_fill);
        ui.painter()
            .rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Inside);
    }
    if let Some(entry) = entry {
        let side = egui::Vec2::splat(SWATCH as f32);
        let at = egui::pos2(rect.center().x - side.x / 2.0, rect.min.y + 5.0);
        paint(
            ui,
            egui::Rect::from_min_size(at, side),
            entry,
            SWATCH,
            pictures,
        );
        if entry.refused.is_some() {
            ui.painter().text(
                egui::pos2(at.x + side.x, at.y),
                egui::Align2::CENTER_TOP,
                "!",
                egui::FontId::proportional(18.0),
                crate::WARN,
            );
        }
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        words.to_string(),
        egui::FontId::proportional(12.0),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(CELL.x - 6.0);
    let galley = ui.painter().layout_job(job);
    let at = egui::pos2(
        rect.center().x - galley.size().x / 2.0,
        rect.max.y - galley.size().y - 3.0,
    );
    ui.painter().galley(at, galley, color);
    response
}

/// The larger picture of the pointed material, with its name, tile size and
/// license.
pub(super) fn detail(ui: &mut egui::Ui, entry: Option<&Entry>, pictures: &mut Pictures) {
    ui.allocate_ui_with_layout(
        egui::vec2(DETAIL, HEIGHT),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_min_size(egui::vec2(DETAIL, HEIGHT));
            ui.set_max_width(DETAIL);
            let Some(entry) = entry else {
                return;
            };
            let side = egui::Vec2::splat(LARGE as f32);
            let (rect, _) = ui.allocate_exact_size(side, egui::Sense::hover());
            paint(ui, rect, entry, LARGE, pictures);
            let item = &entry.item;
            ui.add(egui::Label::new(egui::RichText::new(&item.name).strong()).wrap());
            let declared = matches!(item.size, Some(Size::Declared(_)));
            let size = match &item.size {
                None => "Tile size: not set".to_string(),
                size if declared => format!("Size: {}", size_words(size.as_ref())),
                size => format!("Tile size: {}", size_words(size.as_ref())),
            };
            ui.add(egui::Label::new(size).wrap());
            if declared {
                let fidelity = format!("Fidelity: {}", fidelity_name(item.fidelity));
                ui.add(egui::Label::new(fidelity).wrap());
            }
            let license = match (&item.license, item.class) {
                (Some(license), Some(class)) => {
                    format!("License: {license} ({})", class_name(class))
                }
                (Some(license), None) => format!("License: {license}"),
                _ => "License: none (a Proxy material)".to_string(),
            };
            ui.add(egui::Label::new(license).wrap());
            if let Some(why) = &entry.refused {
                ui.add(egui::Label::new(
                    egui::RichText::new("Not a variant").color(crate::WARN),
                ))
                .on_hover_text(why);
            }
        },
    );
}
