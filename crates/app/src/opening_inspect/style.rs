//! The style rows of a selected door or window (T-552): type, and what each
//! style holds, each proposing its own field.

use crate::App;
use crate::inspect_rows::{
    FIELD, LENGTH, derived_tag, length_field, source_tag, tag_cell, text_field,
};
use archviz_core::{
    Action, Document, HostEnd, Length, Opening, OpeningKind, OpeningMaterial, OpeningStyle,
    SWING_ANGLES, SetOpeningStyle, SetOpeningSwing, SetSurfaceMaterial, Sourced, StyleRequest,
    Uuid, WallSide, format_length, hinge_words, leaf_thickness, slide_side,
};
use eframe::egui;

const SIDES: [&str; 2] = ["Left", "Right"];
const FACES: [&str; 2] = ["Left face", "Right face"];
const DOOR_TYPES: [&str; 4] = ["Plain", "Hinged", "Garage", "Barn"];
const WINDOW_TYPES: [&str; 2] = ["Plain", "Slider"];

/// What a row asks to be proposed, and what the proposal is called.
type Change = Option<(&'static str, Action)>;

/// The entry of [`DOOR_TYPES`] or [`WINDOW_TYPES`] a style is.
fn type_of(o: &Opening) -> usize {
    match o.style {
        Some(OpeningStyle::Hinged { .. } | OpeningStyle::Slider2) => 1,
        Some(OpeningStyle::Garage { .. }) => 2,
        Some(OpeningStyle::Barn { .. }) => 3,
        _ => 0,
    }
}

/// A style of the type at `index`, every field left to its default.
fn request(kind: OpeningKind, index: usize) -> Option<StyleRequest> {
    match (kind, index) {
        (OpeningKind::Door, 1) => Some(StyleRequest::Hinged {
            hinge: None,
            swing_to: None,
            swing_angle: None,
        }),
        (OpeningKind::Door, 2) => Some(StyleRequest::Garage {
            panel_count: None,
            open_to: None,
        }),
        (OpeningKind::Door, 3) => Some(barn()),
        (OpeningKind::Window, 1) => Some(StyleRequest::Slider2),
        _ => None,
    }
}

/// A barn request that names nothing, so every field keeps its value.
fn barn() -> StyleRequest {
    StyleRequest::Barn {
        slide_toward: None,
        mount_face: None,
        overlap: None,
        standoff: None,
        rail_height: None,
        leaf_thickness: None,
    }
}

fn swing(opening: Uuid) -> SetOpeningSwing {
    SetOpeningSwing {
        opening,
        hinge: None,
        swing_to: None,
        swing_angle: None,
    }
}

fn set_style(opening: Uuid, style: Option<StyleRequest>) -> Action {
    Action::SetOpeningStyle(SetOpeningStyle { opening, style })
}

fn face_index(side: WallSide) -> usize {
    usize::from(side == WallSide::Right)
}

/// The face at an index into [`FACES`].
fn face_at(index: usize) -> WallSide {
    if index == 0 {
        WallSide::Left
    } else {
        WallSide::Right
    }
}

/// The edge of the opening on the `side` ("left" or "right", an index into
/// [`SIDES`]) as seen from `face`.
fn end_at(index: usize, face: WallSide) -> HostEnd {
    let wanted = SIDES.get(index).copied().unwrap_or_default();
    if slide_side(HostEnd::NodeA, face).eq_ignore_ascii_case(wanted) {
        HostEnd::NodeA
    } else {
        HostEnd::NodeB
    }
}

fn side_index(end: HostEnd, face: WallSide) -> usize {
    usize::from(slide_side(end, face) == "right")
}

/// A drop-down row: the label, the choice and its tag. The choice picked,
/// when it is not the one shown.
fn choice_row(
    ui: &mut egui::Ui,
    label: &str,
    names: &[&str],
    current: usize,
    tag: &str,
) -> Option<usize> {
    let mut picked = None;
    ui.label(label);
    egui::ComboBox::from_id_salt(label)
        .width(FIELD)
        .selected_text(names.get(current).copied().unwrap_or_default())
        .show_ui(ui, |ui| {
            for (i, name) in names.iter().enumerate() {
                if ui.selectable_label(i == current, *name).clicked() && i != current {
                    picked = Some(i);
                }
            }
        });
    tag_cell(ui, tag, None);
    ui.end_row();
    picked
}

/// A door's material (T-627): the style's own ("Default"), a built-in finish
/// or one of the project's materials.
fn material_row(ui: &mut egui::Ui, doc: &Document, id: Uuid, o: &Opening, change: &mut Change) {
    let finishes = OpeningMaterial::DOOR_FINISHES.map(|f| (Some(f.id()), f.name()));
    let own = doc.materials.iter();
    let (ids, names): (Vec<_>, Vec<_>) = std::iter::once((None, "Default"))
        .chain(finishes)
        .chain(own.map(|(id, m)| (Some(*id), m.name.as_str())))
        .unzip();
    let current = ids.iter().position(|m| *m == o.material).unwrap_or(0);
    let picked = choice_row(ui, "Material", &names, current, "");
    if let Some(&material) = picked.and_then(|i| ids.get(i)) {
        let set = SetSurfaceMaterial {
            surface: id,
            material,
        };
        *change = Some(("Change material", Action::SetSurfaceMaterial(set)));
    }
}

impl App {
    /// The "Door" or "Window" section: Type, and the fields of the style. A
    /// drop-down proposes on pick and a field on Enter, each its own field.
    pub(crate) fn opening_style_rows(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let Some(o) = doc.openings.get(&id) else {
            return;
        };
        let (title, types): (&str, &[&str]) = match o.kind {
            OpeningKind::Door => ("Door", &DOOR_TYPES),
            OpeningKind::Window => ("Window", &WINDOW_TYPES),
            OpeningKind::Opening => return,
        };
        let mut change = None;
        let mut sentence = None;
        crate::widgets::section(ui, title);
        egui::Grid::new("opening-style")
            .num_columns(3)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                if let Some(i) = choice_row(ui, "Type", types, type_of(o), "") {
                    change = Some(("Change type", set_style(id, request(o.kind, i))));
                }
                sentence = self.style_fields(ui, doc, id, o, &mut change);
                if o.kind == OpeningKind::Door && o.style.is_some() {
                    material_row(ui, doc, id, o, &mut change);
                }
            });
        if let Some(sentence) = sentence {
            ui.label(egui::RichText::new(sentence).small().weak());
        }
        if let Some((what, action)) = change {
            if self.refused_by_pending(what) {
                return;
            }
            let own = format!("{id}/style/");
            self.typed.retain(|key, _| !key.starts_with(&own));
            self.propose_actions(what, vec![action]);
        }
    }

    /// The rows of the opening's own style, into `change` what one asks; the
    /// sentence that goes under them.
    fn style_fields(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Document,
        id: Uuid,
        o: &Opening,
        change: &mut Change,
    ) -> Option<String> {
        match o.style.as_ref()? {
            OpeningStyle::Hinged {
                hinge,
                swing_to,
                swing_angle,
            } => {
                let face = swing_to.value;
                let side = side_index(hinge.value, face);
                if let Some(i) = choice_row(ui, "Hinge", &SIDES, side, derived_tag(hinge.source)) {
                    let mut set = swing(id);
                    set.hinge = Some(end_at(i, face));
                    *change = Some(("Change hinge", Action::SetOpeningSwing(set)));
                }
                if let Some(i) = choice_row(
                    ui,
                    "Swings toward",
                    &FACES,
                    face_index(face),
                    source_tag(swing_to.source),
                ) {
                    let mut set = swing(id);
                    set.swing_to = Some(face_at(i));
                    *change = Some(("Change swing side", Action::SetOpeningSwing(set)));
                }
                if let Some(angle) = self.angle_row(ui, id, swing_angle) {
                    let mut set = swing(id);
                    set.swing_angle = Some(angle);
                    *change = Some(("Change swing angle", Action::SetOpeningSwing(set)));
                }
                let words = hinge_words(hinge.value, face);
                Some(crate::inspect_rows::capitalized(words))
            }
            OpeningStyle::Barn {
                slide_toward,
                mount_face,
                overlap,
                standoff,
                rail_height,
                leaf_thickness: thick,
            } => {
                let face = mount_face.value;
                let thick = leaf_thickness(thick.as_ref());
                let side = side_index(slide_toward.value, face);
                if let Some(i) = choice_row(
                    ui,
                    "Slides toward",
                    &SIDES,
                    side,
                    source_tag(slide_toward.source),
                ) {
                    let mut set = barn();
                    if let StyleRequest::Barn { slide_toward, .. } = &mut set {
                        *slide_toward = Some(end_at(i, face));
                    }
                    *change = Some(("Change slide side", set_style(id, Some(set))));
                }
                if let Some(i) = choice_row(
                    ui,
                    "Mounted on",
                    &FACES,
                    face_index(face),
                    source_tag(mount_face.source),
                ) {
                    let mut set = barn();
                    if let StyleRequest::Barn { mount_face, .. } = &mut set {
                        *mount_face = Some(face_at(i));
                    }
                    *change = Some(("Change mounting face", set_style(id, Some(set))));
                }
                let unit = doc.project.default_unit;
                let fields = [
                    ("Overlap", "Change overlap", "overlap", overlap),
                    ("Standoff", "Change standoff", "standoff", standoff),
                    (
                        "Rail height",
                        "Change rail height",
                        "rail_height",
                        rail_height,
                    ),
                    (
                        "Thickness",
                        "Change leaf thickness",
                        "leaf_thickness",
                        &thick,
                    ),
                ];
                for (which, (label, what, name, value)) in fields.into_iter().enumerate() {
                    if let Some(length) = self.length_row(ui, id, label, name, value, unit) {
                        let mut set = barn();
                        if let StyleRequest::Barn {
                            overlap,
                            standoff,
                            rail_height,
                            leaf_thickness,
                            ..
                        } = &mut set
                        {
                            let field = match which {
                                0 => overlap,
                                1 => standoff,
                                2 => rail_height,
                                _ => leaf_thickness,
                            };
                            *field = Some(length);
                        }
                        *change = Some((what, set_style(id, Some(set))));
                    }
                }
                Some(format!(
                    "Slides toward the {} as seen from the mounted side",
                    slide_side(slide_toward.value, face)
                ))
            }
            OpeningStyle::Garage { .. } | OpeningStyle::Slider2 => None,
            _ => None,
        }
    }

    /// The swing angle in whole degrees; the value entered.
    fn angle_row(&mut self, ui: &mut egui::Ui, id: Uuid, angle: &Sourced<u32>) -> Option<u32> {
        let read = |text: &str| {
            text.trim()
                .parse::<u32>()
                .ok()
                .filter(|a| SWING_ANGLES.contains(a))
                .ok_or_else(|| "1 to 180 whole degrees".to_string())
        };
        ui.label("Swing angle");
        let shown = angle.value.to_string();
        let key = format!("{id}/style/swing_angle");
        let (entered, warning) = text_field(ui, &mut self.typed, &key, (&shown, ""), &|t| {
            read(t).map(|_| ())
        });
        tag_cell(ui, source_tag(angle.source), warning);
        ui.end_row();
        entered.and_then(|t| read(&t).ok())
    }

    /// One of a barn door's lengths; the value entered.
    fn length_row(
        &mut self,
        ui: &mut egui::Ui,
        id: Uuid,
        label: &str,
        name: &str,
        value: &Sourced<Length>,
        unit: archviz_core::ProjectUnit,
    ) -> Option<Length> {
        ui.label(label);
        let shown = format_length(value.value);
        let key = format!("{id}/style/{name}");
        let (entered, warning) = length_field(ui, &mut self.typed, &key, &shown, (LENGTH, unit));
        tag_cell(ui, source_tag(value.source), warning);
        ui.end_row();
        entered
    }
}

#[cfg(test)]
mod tests;
