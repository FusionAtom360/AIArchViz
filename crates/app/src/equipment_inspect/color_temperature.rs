//! "Color temperature" on the Inspect tab of a light fixture (T-562; spec
//! 12.3; DEC-85). The tick and the values act on every fixture that changes
//! together with the selected one.

use crate::App;
use archviz_core::Action;
use archviz_core::COLOR_TEMPERATURES;
use archviz_core::Document;
use archviz_core::SetVariantSlot;
use archviz_core::Uuid;
use archviz_core::VariantKind;
use archviz_core::VariantSlot;
use archviz_core::color_temperature_group;
use archviz_core::color_temperature_id;
use archviz_core::color_temperature_kelvin;
use eframe::egui;

/// What a tick asks for.
enum Asked {
    Offer,
    Stop,
    /// The values to offer from now on, ascending.
    Values(Vec<u32>),
}

/// The fixture's color temperature slot.
fn slot_of(doc: &Document, fixture: Uuid) -> Option<(Uuid, &VariantSlot)> {
    doc.variant_slots
        .iter()
        .find(|(_, s)| s.owner == fixture && s.kind == VariantKind::ColorTemperature)
        .map(|(id, s)| (*id, s))
}

/// `wanted` when it is offered, else the nearest value offered, the lower on
/// a tie.
fn nearest(offered: &[u32], wanted: u32) -> Option<u32> {
    offered
        .iter()
        .copied()
        .min_by_key(|k| (k.abs_diff(wanted), *k))
}

fn slot_action(slot: Option<Uuid>, owner: Uuid, offered: &[u32], wanted: u32) -> Action {
    Action::SetVariantSlot(SetVariantSlot {
        slot,
        kind: VariantKind::ColorTemperature,
        face: None,
        owner,
        options: offered.iter().map(|k| color_temperature_id(*k)).collect(),
        selected: nearest(offered, wanted).map(color_temperature_id),
    })
}

/// The commands for `asked` over the fixtures of `group`.
fn actions(doc: &Document, group: &[Uuid], asked: &Asked) -> Vec<Action> {
    group
        .iter()
        .filter_map(|fixture| {
            let own = doc.occurrences.get(fixture)?.light.as_ref()?.kelvin.value;
            let slot = slot_of(doc, *fixture);
            match (asked, slot) {
                (Asked::Offer, None) => Some(slot_action(None, *fixture, &COLOR_TEMPERATURES, own)),
                (Asked::Stop, Some((id, _))) => Some(slot_action(Some(id), *fixture, &[], own)),
                (Asked::Values(values), Some((id, slot))) => {
                    let shown = color_temperature_kelvin(slot.selected).unwrap_or(own);
                    Some(slot_action(Some(id), *fixture, values, shown))
                }
                (Asked::Offer, Some(_)) | (_, None) => None,
            }
        })
        .collect()
}

fn lights(count: usize) -> String {
    if count == 1 {
        "1 light".to_string()
    } else {
        format!("{count} lights")
    }
}

impl App {
    /// The section, for an item with a light.
    pub(super) fn color_temperature_rows(&mut self, ui: &mut egui::Ui, doc: &Document, id: Uuid) {
        let group = color_temperature_group(doc, id);
        if group.is_empty() {
            return;
        }
        crate::widgets::section(ui, "Color temperature");
        let slot = slot_of(doc, id);
        let mut asked = None;
        let mut offered = slot.is_some();
        if ui
            .checkbox(&mut offered, "Offer color temperatures")
            .on_hover_text("Let E in the viewer step these lights through color temperatures")
            .changed()
        {
            asked = Some(if offered { Asked::Offer } else { Asked::Stop });
        }
        ui.label(format!("Changes together: {}", lights(group.len())));
        if let Some((_, slot)) = slot {
            let now: Vec<u32> = slot
                .options
                .iter()
                .filter_map(|o| color_temperature_kelvin(*o))
                .collect();
            ui.horizontal_wrapped(|ui| {
                for kelvin in COLOR_TEMPERATURES {
                    let mut ticked = now.contains(&kelvin);
                    // Two values stay: one is nothing to step through.
                    let free = !ticked || now.len() > 2;
                    let tick = egui::Checkbox::new(&mut ticked, format!("{kelvin} K"));
                    if ui.add_enabled(free, tick).changed() {
                        let values = COLOR_TEMPERATURES
                            .into_iter()
                            .filter(|k| {
                                if *k == kelvin {
                                    ticked
                                } else {
                                    now.contains(k)
                                }
                            })
                            .collect();
                        asked = Some(Asked::Values(values));
                    }
                }
            });
        }
        let Some(asked) = asked else {
            return;
        };
        let actions = actions(doc, &group, &asked);
        let count = lights(actions.len());
        let what = match asked {
            Asked::Offer => format!("Offer color temperatures on {count}"),
            Asked::Stop => format!("Stop offering color temperatures on {count}"),
            Asked::Values(_) => format!("Color temperature values of {count}"),
        };
        if actions.is_empty() || self.refused_by_pending(&what) {
            return;
        }
        self.propose_actions(&what, actions);
    }
}
