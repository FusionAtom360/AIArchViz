//! Using an item straight from the library (T-592; spec 11.1): "Place" on a
//! model starts the equipment tool with it chosen, and "Apply" on a material
//! assigns it to each wall face, floor or ceiling then clicked. Every
//! assignment and placement is a proposal, as from the right panel.

use std::path::PathBuf;

use archviz_core::{Direction, Document, Uuid, surface_material, surface_rooms};
use eframe::egui;

use crate::App;
use crate::materials_ui::{Target, assign};
use crate::model3d::strike::left_normal;
use crate::scene::{Scene, inside};
use crate::statechart::{ShellEvent, Tab, Tool};
use crate::type_popup::catalog;
use crate::viewport::World;

#[derive(Debug, Default)]
pub(crate) struct State {
    /// The material each click assigns, while Apply is on.
    applying: Option<Applying>,
    /// A click in a room of the plan sets the ceiling, not the floor.
    ceiling: bool,
    /// A downloaded model's type, proposed and to be placed once it is in
    /// the project.
    pub(crate) placing: Option<Uuid>,
}

#[derive(Debug)]
struct Applying {
    project: PathBuf,
    material: Uuid,
}

/// What a click hit that can take a material.
#[derive(Debug, Clone, Copy)]
enum Face {
    Wall {
        wall: Uuid,
        left: bool,
    },
    /// A slab's floor or a ceiling.
    Surface {
        surface: Uuid,
    },
}

const NOTHING: &str = "Apply: click a wall face, a floor or a ceiling.";

fn name_of(doc: &Document, material: Uuid) -> String {
    doc.materials
        .get(&material)
        .map_or_else(|| "?".to_string(), |m| m.name.clone())
}

/// The target of `face` and the material on it now. A wall's face is its
/// outer layer on that side; layers are listed left to right.
fn target(doc: &Document, face: Face) -> Option<(Target, Option<Uuid>, String)> {
    match face {
        Face::Wall { wall, left } => {
            let w = doc.walls.get(&wall)?;
            let layers = &doc.layer_sets.get(&w.layer_set)?.layers;
            let index = if left {
                0
            } else {
                layers.len().checked_sub(1)?
            };
            let now = layers.get(index)?.material;
            let side = if left { "left" } else { "right" };
            let words = format!("the {side} face of {}", w.label);
            Some((Target::Layer { wall, index }, Some(now), words))
        }
        Face::Surface { surface } => {
            let floor = doc.slabs.contains_key(&surface);
            let part = if floor { "floor" } else { "ceiling" };
            let rooms: Vec<String> = surface_rooms(doc, surface)
                .iter()
                .filter_map(|r| doc.spaces.get(r))
                .map(|s| format!("{:?}", s.name))
                .collect();
            let words = if rooms.is_empty() {
                format!("the drawn {part}")
            } else {
                format!("the {part} of {}", rooms.join(" and "))
            };
            let now = surface_material(doc, surface);
            Some((Target::Surface { surface }, now, words))
        }
    }
}

/// The slab or ceiling whose outline holds `at`.
fn surface_at(scene: &Scene, ceiling: bool, at: World) -> Option<Uuid> {
    let shapes = if ceiling {
        &scene.ceilings
    } else {
        &scene.slabs
    };
    shapes.iter().find(|s| inside(&s.outline, at)).map(|s| s.id)
}

impl App {
    /// Starts the equipment tool with `element_type` chosen, in the plan.
    pub(crate) fn start_place(&mut self, element_type: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        let Some(chosen) = catalog::lookup(&session.document(), element_type) else {
            self.message = "Place: that model is no longer in the project.".to_string();
            return;
        };
        self.library_use.applying = None;
        if self.view3d {
            self.toggle_3d();
        }
        if self.current_tool() != Tool::Equipment {
            self.pick_tool(Tool::Equipment);
        }
        self.equipment.draft = None;
        self.equipment.new_type = None;
        self.choose_equipment(&chosen);
        self.tab_event(ShellEvent::ClickTab(Tab::Inspect));
        self.message = format!("Place {}: click in the plan.", chosen.kind.name);
    }

    /// Turns Apply on for `material`, in whichever view is shown.
    pub(crate) fn start_apply(&mut self, material: Uuid) {
        let Some(session) = &self.session else {
            return;
        };
        let project = session.dir().to_path_buf();
        self.leave_plan_tools();
        self.viewer.leave_measure();
        self.plan.selected = None;
        self.plan.selected_dimension = None;
        self.viewer.selected = None;
        self.library_use.applying = Some(Applying { project, material });
        self.tab_event(ShellEvent::ClickTab(Tab::Inspect));
        self.message.clear();
    }

    pub(crate) fn applying(&self) -> bool {
        self.library_use.applying.is_some()
    }

    pub(crate) fn stop_apply(&mut self) {
        self.library_use.applying = None;
        self.plan.applying = false;
    }

    /// Once a frame: ends Apply when a tool is started, its project is left
    /// or its material is gone, and places a downloaded model once its
    /// proposal is committed.
    pub(crate) fn follow_library_use(&mut self) {
        if let Some(applying) = &self.library_use.applying {
            let here = self.session.as_ref().is_some_and(|s| {
                s.dir() == applying.project
                    && s.document().materials.contains_key(&applying.material)
            });
            if !here || self.current_tool() != Tool::Select || self.viewer.measuring {
                self.library_use.applying = None;
            }
        }
        self.plan.applying = self.applying();
        if self.pending.is_none()
            && let Some(id) = self.library_use.placing.take()
            && self
                .session
                .as_ref()
                .is_some_and(|s| s.document().element_types.contains_key(&id))
        {
            self.start_place(id);
        }
    }

    /// The status line's instruction while Apply is on.
    pub(crate) fn apply_instruction(&self) -> Option<String> {
        let applying = self.library_use.applying.as_ref()?;
        let name = name_of(&self.session.as_ref()?.document(), applying.material);
        Some(format!(
            "Apply {name}: click a wall face, floor or ceiling; Esc to cancel"
        ))
    }

    /// The right panel while Apply is on.
    pub(crate) fn apply_panel(&mut self, ui: &mut egui::Ui) {
        let (Some(applying), Some(session)) = (&self.library_use.applying, &self.session) else {
            return;
        };
        let (material, doc) = (applying.material, session.document());
        ui.separator();
        ui.strong("Apply material");
        ui.horizontal(|ui| {
            self.swatches.thumbnail(ui, &doc, material);
            ui.label(name_of(&doc, material));
        });
        ui.label("Click a wall face, floor or ceiling.");
        if !self.view3d {
            ui.horizontal(|ui| {
                ui.label("A click in a room sets its");
                for (ceiling, words) in [(false, "Floor"), (true, "Ceiling")] {
                    let on = self.library_use.ceiling == ceiling;
                    if ui.add(crate::widgets::choice(on, words)).clicked() {
                        self.library_use.ceiling = ceiling;
                    }
                }
            });
        }
        if ui.button("Cancel").clicked() {
            self.stop_apply();
            self.message = "Apply material: cancelled.".to_string();
        }
    }

    /// A click on the plan while Apply is on: a wall's nearer face, else the
    /// floor or ceiling there.
    pub(crate) fn apply_in_plan(&mut self, at: World, tolerance: i64) {
        let Some((_, Ok(scene))) = &self.scene else {
            return;
        };
        let face = if let Some(w) = scene.wall_at(at, tolerance) {
            let across = match w.across {
                archviz_core::Axis::X => at.0,
                archviz_core::Axis::Y => at.1,
            };
            let left = across.abs_diff(w.left) <= across.abs_diff(w.right);
            Some(Face::Wall { wall: w.id, left })
        } else {
            surface_at(scene, self.library_use.ceiling, at).map(|surface| Face::Surface { surface })
        };
        self.apply_to(face);
    }

    /// A click in the 3D view while Apply is on, at the pointer.
    pub(crate) fn apply_in_3d(&mut self, ctx: &egui::Context) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let unit = doc.project.default_unit;
        let struck = ctx
            .input(|i| i.pointer.interact_pos())
            .and_then(|at| self.viewer.strike(unit, at));
        let face = struck.and_then(|s| {
            match s.kind {
                "wall" => {
                    let direction: Direction = doc.walls.get(&s.id)?.direction;
                    let (x, y) = left_normal(direction);
                    // The top and ends of a wall are neither face.
                    let side = s.normal[0] * x + s.normal[1] * y;
                    (side != 0).then_some(Face::Wall {
                        wall: s.id,
                        left: side > 0,
                    })
                }
                "slab" | "ceiling" => Some(Face::Surface { surface: s.id }),
                _ => None,
            }
        });
        self.apply_to(face);
    }

    fn apply_to(&mut self, face: Option<Face>) {
        let (Some(applying), Some(session)) = (&self.library_use.applying, &self.session) else {
            return;
        };
        let (material, doc) = (applying.material, session.document());
        let Some((target, now, words)) = face.and_then(|f| target(&doc, f)) else {
            self.message = NOTHING.to_string();
            return;
        };
        let name = name_of(&doc, material);
        if now == Some(material) {
            self.message = format!("Apply: {words} already has {name}.");
            return;
        }
        if let Some(action) = assign(&doc, target, Some(material)) {
            self.message.clear();
            self.propose_actions(&format!("Apply {name} to {words}"), vec![action]);
        }
    }
}

#[cfg(test)]
mod tests;
