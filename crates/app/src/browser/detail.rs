//! The detail pane: the larger picture, what the item is and where it is
//! from, the actions on it and what uses it.

use archviz_core::{Authority, format_length};
use eframe::egui;

use super::items::{Item, Key, Size};
use super::thumbs::Pictures;
use super::view::{UNCATEGORIZED, fidelity_name, size_words};
use super::{Browse, CATEGORIES, Edit};
use crate::assets_ui::license_line;

/// The side of the larger preview.
const PREVIEW: u32 = 160;
/// The height kept for the row of buttons under the scrolled text.
const ACTION_ROW: f32 = 36.0;

/// Where a size came from (10.2, D-11).
fn authority_words(authority: Authority) -> &'static str {
    match authority {
        Authority::UserStatedExact => "stated by you",
        Authority::ManufacturerSpec => "published by the maker",
        Authority::CadDerived => "from CAD",
        Authority::MeasuredWithTolerance => "measured",
        Authority::ProposedDefault => "Proposed",
        Authority::MeshDerived => "taken from the mesh",
    }
}

fn facts(ui: &mut egui::Ui, item: &Item) {
    match &item.size {
        Some(Size::Tile(t)) => {
            ui.label(format!("Tile size {}", size_words(item.size.as_ref())));
            ui.label(format!("Size from: {}", authority_words(t.authority)));
        }
        Some(Size::Declared(d)) => {
            ui.label(format!(
                "Declared size {} wide, {} deep, {} high",
                format_length(d.width),
                format_length(d.depth),
                format_length(d.height)
            ));
            let from = authority_words(d.authority);
            ui.label(match &item.size_source {
                Some(source) => format!("Size from: {from}, {source}"),
                None => format!("Size from: {from}"),
            });
        }
        None => {
            ui.label("Tile size: not set");
        }
    }
    ui.label(format!("Fidelity: {}", fidelity_name(item.fidelity)));
    ui.label(match (&item.license, item.class) {
        (Some(license), Some(class)) => license_line(license, class),
        _ => "License: none (a Proxy material)".to_string(),
    });
    ui.label(format!(
        "In a delivered package: {}",
        item.packaging.words()
    ));
    ui.label(format!(
        "Source URL: {}",
        item.source_url.as_deref().unwrap_or("none recorded")
    ));
    if !item.provenance.is_empty() {
        ui.label("Provenance:");
        for line in &item.provenance {
            ui.weak(line);
        }
    }
}

/// The item's name: a box for a material or a model (T-618). A texture set
/// is named by its material (DEC-431), and a download is not in the project
/// yet.
fn name_row(ui: &mut egui::Ui, item: &Item, edit: &mut Edit, acts: &mut Vec<Browse>) {
    let (Key::Material(id) | Key::Model(id)) = item.key else {
        ui.strong(&item.name);
        return;
    };
    ui.horizontal(|ui| {
        crate::widgets::name_box(ui, &mut edit.name);
        if ui.button("Rename").clicked() {
            acts.push(Browse::Rename(id));
        }
    });
}

/// The boxes that change a material; each button makes a proposal.
fn editing(ui: &mut egui::Ui, item: &Item, edit: &mut Edit, acts: &mut Vec<Browse>) {
    let Key::Material(id) = item.key else {
        return;
    };
    ui.separator();
    ui.horizontal(|ui| {
        ui.label("Width");
        crate::widgets::value_box(ui, egui::TextEdit::singleline(&mut edit.width));
        ui.label("Height");
        crate::widgets::value_box(ui, egui::TextEdit::singleline(&mut edit.height));
    });
    if ui.button("Edit tile size").clicked() {
        acts.push(Browse::TileSize(id));
    }
    ui.horizontal(|ui| {
        ui.label("Category");
        ui.add(
            egui::TextEdit::singleline(&mut edit.category)
                .hint_text(UNCATEGORIZED)
                .desired_width(110.0),
        );
        egui::ComboBox::from_id_salt("browser-category-suggestions")
            .selected_text("…")
            .width(20.0)
            .show_ui(ui, |ui| {
                for c in CATEGORIES {
                    ui.selectable_value(&mut edit.category, c.to_string(), c);
                }
            });
        if ui.button("Set category").clicked() {
            acts.push(Browse::Category(id));
        }
    });
}

pub(super) fn show(
    ui: &mut egui::Ui,
    item: &Item,
    edit: &mut Edit,
    pictures: &mut Pictures,
    acts: &mut Vec<Browse>,
) {
    // The last row stays below the scrolled text, so it is always in view.
    egui::ScrollArea::vertical()
        .id_salt("browser-detail")
        .max_height(ui.available_height() - ACTION_ROW)
        .auto_shrink(false)
        .show(ui, |ui| {
            let picture = pictures.get(&item.key, PREVIEW, &item.thumb);
            let side = egui::vec2(PREVIEW as f32, PREVIEW as f32);
            // The same room before and after the picture arrives, so nothing
            // below it moves under the pointer.
            let (rect, _) = ui.allocate_exact_size(side, egui::Sense::hover());
            match &picture.texture {
                Some(texture) => {
                    egui::Image::new(egui::load::SizedTexture::new(texture.id(), side))
                        .paint_at(ui, rect);
                }
                None => {
                    ui.painter()
                        .rect_filled(rect, 2.0, ui.visuals().extreme_bg_color);
                }
            }
            // Painted, not a widget: a child Ui would give everything below
            // it a new id when the picture arrives, and lose a click.
            if let Some(why) = &picture.reason {
                let inner = rect.shrink(4.0);
                let color = ui.visuals().text_color();
                let galley = ui.painter().layout(
                    format!("No preview: {why}"),
                    egui::TextStyle::Body.resolve(ui.style()),
                    color,
                    inner.width(),
                );
                ui.painter()
                    .with_clip_rect(rect)
                    .galley(inner.min, galley, color);
            }
            name_row(ui, item, edit, acts);
            if item.section != super::Section::Models {
                ui.label(format!(
                    "Category: {}",
                    item.category.as_deref().unwrap_or(UNCATEGORIZED)
                ));
            }
            facts(ui, item);
            if let Some(note) = item.note {
                ui.weak(note);
            }
            editing(ui, item, edit, acts);
            ui.separator();
            ui.strong(format!("Used by ({})", item.users.len()));
            for user in &item.users {
                ui.horizontal(|ui| {
                    let button = egui::Button::new("Select").small();
                    if ui.add_enabled(user.entity.is_some(), button).clicked()
                        && let Some(entity) = user.entity
                    {
                        acts.push(Browse::Select(entity));
                    }
                    ui.label(&user.label);
                });
            }
        });
    ui.separator();
    ui.horizontal(|ui| actions(ui, item, acts));
}

/// The row of buttons: using the item first, then removing it.
fn actions(ui: &mut egui::Ui, item: &Item, acts: &mut Vec<Browse>) {
    match &item.key {
        Key::Material(id) => {
            if ui.button("Apply").clicked() {
                acts.push(Browse::Apply(*id));
            }
        }
        Key::Model(_) | Key::Download(_) => {
            if ui.button("Place").clicked() {
                acts.push(Browse::Place(item.key.clone()));
            }
        }
        Key::Texture(_) => {}
    }
    if let Some(asset) = item.reload
        && ui.button("Reload from file").clicked()
    {
        acts.push(Browse::Reload(asset));
    }
    match &item.remove {
        Some(ids) => {
            if ui.button("Remove from project").clicked() {
                acts.push(Browse::Remove(ids.clone()));
            }
        }
        None if item.used() => {
            ui.weak("In use: it cannot be removed.");
        }
        None => {}
    }
}
