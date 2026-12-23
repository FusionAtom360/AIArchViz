//! The browser's toolbar, grid and list.

use archviz_core::{Fidelity, LicenseClass, format_length};
use eframe::egui;

use super::items::{Item, Key, Packaging, Section, Size};
use super::query::{Query, Sort};
use super::thumbs::Pictures;
use super::{Browse, Layout};
use crate::assets_ui::{CLASSES, class_name};
use crate::import_ui::Kind;
use crate::materials_ui::Target;

const FIDELITIES: [(Fidelity, &str); 4] = [
    (Fidelity::Exact, "Exact"),
    (Fidelity::Library, "Library"),
    (Fidelity::Generated, "Generated"),
    (Fidelity::Proxy, "Proxy"),
];

const PACKAGING: [(Packaging, &str); 3] = [
    (Packaging::Yes, "May be packaged"),
    (Packaging::No, "May not be packaged"),
    (Packaging::Unknown, "Packaging unknown"),
];

const SORTS: [(Sort, &str); 3] = [
    (Sort::Name, "Name"),
    (Sort::Recent, "Recently used"),
    (Sort::Size, "Size, largest first"),
];

const NO_LICENSE: &str = "No license (Proxy)";
pub(super) const UNCATEGORIZED: &str = "Uncategorized";

pub(crate) fn fidelity_name(fidelity: Fidelity) -> &'static str {
    FIDELITIES
        .iter()
        .find(|(f, _)| *f == fidelity)
        .map_or("", |(_, n)| n)
}

fn class_words(class: Option<LicenseClass>) -> &'static str {
    class.map_or(NO_LICENSE, class_name)
}

pub(crate) fn size_words(size: Option<&Size>) -> String {
    match size {
        None => "-".to_string(),
        Some(Size::Tile(t)) => {
            let proposed = if t.authority == archviz_core::Authority::ProposedDefault {
                " (Proposed)"
            } else {
                ""
            };
            let (w, h) = (format_length(t.width), format_length(t.height));
            format!("{w} by {h}{proposed}")
        }
        Some(Size::Declared(d)) => format!(
            "{} by {} by {}",
            format_length(d.width),
            format_length(d.depth),
            format_length(d.height)
        ),
    }
}

/// A drop-down reading "Label: value"; None is "Any".
fn filter<T: Clone + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<T>,
    all: &[(T, &str)],
) {
    let shown = value
        .as_ref()
        .and_then(|v| all.iter().find(|(a, _)| a == v))
        .map_or("Any", |(_, n)| n);
    egui::ComboBox::from_id_salt(("browser-filter", label))
        .selected_text(format!("{label}: {shown}"))
        .width(0.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, "Any");
            for (v, name) in all {
                ui.selectable_value(value, Some(v.clone()), *name);
            }
        });
}

/// The view switch, the Add to project button, the search box, the sort and
/// the filters.
pub(super) fn toolbar(
    ui: &mut egui::Ui,
    layout: &mut Layout,
    query: &mut Query,
    section: Section,
    all: &[Item],
    acts: &mut Vec<Browse>,
) {
    ui.horizontal(|ui| {
        for (this, label) in [
            (Layout::Small, "Small"),
            (Layout::Medium, "Medium"),
            (Layout::Large, "Large"),
            (Layout::List, "List"),
        ] {
            if ui
                .add(crate::widgets::choice(*layout == this, label))
                .clicked()
            {
                *layout = this;
            }
        }
        ui.add_space(24.0);
        let (label, kind) = match section {
            Section::Models => ("Import model file…", Kind::Model),
            Section::Materials | Section::Textures => {
                ("Import texture folder…", Kind::Folder(Target::Library))
            }
        };
        if ui.button(label).clicked() {
            acts.push(Browse::Import(kind));
        }
    });
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut query.search)
                .hint_text("Search")
                .desired_width(220.0),
        );
        let shown = SORTS
            .iter()
            .find(|(s, _)| *s == query.sort)
            .map_or("", |(_, n)| n);
        egui::ComboBox::from_id_salt("browser-sort")
            .selected_text(format!("Sort: {shown}"))
            .show_ui(ui, |ui| {
                for (sort, name) in SORTS {
                    ui.selectable_value(&mut query.sort, sort, name);
                }
            });
    });
    ui.horizontal_wrapped(|ui| {
        filter(ui, "Fidelity", &mut query.fidelity, &FIDELITIES);
        let classes: Vec<(Option<LicenseClass>, &str)> = std::iter::once((None, NO_LICENSE))
            .chain(
                CLASSES
                    .iter()
                    .map(|(c, _)| (Some(*c), class_words(Some(*c)))),
            )
            .collect();
        filter(ui, "License", &mut query.class, &classes);
        filter(ui, "Packaging", &mut query.packaging, &PACKAGING);
        filter(
            ui,
            "Use",
            &mut query.used,
            &[(true, "Used in this project"), (false, "Unused")],
        );
        if section != Section::Models {
            filter(
                ui,
                "Tile size",
                &mut query.tile_known,
                &[(true, "Known"), (false, "Proposed or not set")],
            );
            let mut categories: Vec<String> = all
                .iter()
                .filter(|i| i.section == section)
                .filter_map(|i| i.category.clone())
                .collect();
            categories.sort();
            categories.dedup();
            let choices: Vec<(String, &str)> = std::iter::once((String::new(), UNCATEGORIZED))
                .chain(categories.iter().map(|c| (c.clone(), c.as_str())))
                .collect();
            filter(ui, "Category", &mut query.category, &choices);
        }
    });
}

/// The grid at its size, or the list. Only what is on screen asks for its
/// picture.
pub(super) fn items(
    ui: &mut egui::Ui,
    layout: Layout,
    section: Section,
    shown: &[&Item],
    selected: &mut Option<Key>,
    pictures: &mut Pictures,
) {
    let side = match layout {
        Layout::Small => 64,
        Layout::Medium => 96,
        Layout::Large => 160,
        Layout::List => return list(ui, section, shown, selected, pictures),
    };
    egui::ScrollArea::vertical()
        .id_salt(("browser-grid", side))
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for item in shown {
                    cell(ui, item, side, selected, pictures);
                }
            });
        });
}

fn image(ui: &egui::Ui, rect: egui::Rect, item: &Item, size: u32, pictures: &mut Pictures) {
    let picture = pictures.get(&item.key, size, &item.thumb);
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

/// One grid cell: the picture and the name under it.
fn cell(
    ui: &mut egui::Ui,
    item: &Item,
    side: u32,
    selected: &mut Option<Key>,
    pictures: &mut Pictures,
) {
    let px = side as f32;
    let size = egui::vec2(px + 12.0, px + 30.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.clicked() {
        *selected = Some(item.key.clone());
    }
    if !ui.is_rect_visible(rect) {
        return;
    }
    let visuals = ui.visuals();
    if selected.as_ref() == Some(&item.key) {
        ui.painter().rect_stroke(
            rect,
            2.0,
            egui::Stroke::new(2.0, visuals.selection.bg_fill),
            egui::StrokeKind::Inside,
        );
    }
    let color = visuals.text_color();
    let picture = egui::Rect::from_min_size(rect.min + egui::vec2(6.0, 6.0), egui::vec2(px, px));
    image(ui, picture, item, side, pictures);
    let mut job = egui::text::LayoutJob::simple_singleline(
        item.name.clone(),
        egui::FontId::proportional(12.0),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(px);
    let galley = ui.painter().layout_job(job);
    let at = egui::pos2(rect.center().x - galley.size().x / 2.0, picture.max.y + 4.0);
    ui.painter().galley(at, galley, color);
    response.on_hover_text(&item.name);
}

/// The items as rows.
fn list(
    ui: &mut egui::Ui,
    section: Section,
    shown: &[&Item],
    selected: &mut Option<Key>,
    pictures: &mut Pictures,
) {
    let size = if section == Section::Models {
        "Declared size"
    } else {
        "Tile size"
    };
    egui::ScrollArea::both()
        .id_salt("browser-list")
        .auto_shrink(false)
        .show(ui, |ui| {
            egui::Grid::new("browser-rows")
                .num_columns(8)
                .spacing([14.0, 4.0])
                .striped(true)
                .show(ui, |ui| {
                    for head in [
                        "",
                        "Name",
                        "Category",
                        "Fidelity",
                        "License",
                        "In a delivered package",
                        size,
                        "Used",
                    ] {
                        ui.strong(head);
                    }
                    ui.end_row();
                    for item in shown {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover());
                        if ui.is_rect_visible(rect) {
                            image(ui, rect, item, 48, pictures);
                        }
                        let on = selected.as_ref() == Some(&item.key);
                        if ui.selectable_label(on, &item.name).clicked() {
                            *selected = Some(item.key.clone());
                        }
                        ui.label(match &item.category {
                            Some(c) => c,
                            None if section == Section::Models => "-",
                            None => UNCATEGORIZED,
                        });
                        ui.label(fidelity_name(item.fidelity));
                        ui.label(class_words(item.class));
                        ui.label(item.packaging.words());
                        ui.label(size_words(item.size.as_ref()));
                        ui.label(if item.used() {
                            item.users.len().to_string()
                        } else {
                            "no".to_string()
                        });
                        ui.end_row();
                    }
                });
        });
}
