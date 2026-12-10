//! The Room tool and the selected room (T-217, T-217b).

use crate::App;
use crate::WARN;
use crate::draw;
use crate::info_ui::entity_id;
use crate::room;
use crate::scene::Entity;
use crate::scene::inside;
use crate::viewport;
use crate::widgets::length_text;
use crate::widgets::length_text_signed;
use archviz_core::Action;
use archviz_core::Length;
use archviz_core::Uuid;
use archviz_core::format_length;
use eframe::egui;

impl App {
    /// Turns room mode on or off (T-217).
    pub(crate) fn toggle_room(&mut self) {
        if self.plan.room {
            self.leave_room();
            return;
        }
        self.plan.walls = None;
        self.plan.dimensions = None;
        self.dimension = None;
        self.leave_opening();
        self.leave_split();
        self.leave_equipment();
        self.plan.measure = None;
        self.plan.room = true;
    }

    /// Leaves room mode, dropping a room being proposed (T-217). Every tool
    /// that is turned on calls this, so it also ends Measure (T-288).
    pub(crate) fn leave_room(&mut self) {
        self.plan.room = false;
        self.room.draft = None;
        self.plan.measure = None;
    }

    /// A click on the plan in room mode. Inside an existing space it offers
    /// that space's missing parts (T-247). Elsewhere core says whether the
    /// walls enclose it; if not the click is refused with the reason, else
    /// it seeds a room to name (T-217).
    pub(crate) fn room_click(&mut self, seed: viewport::World) {
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let Some(storey) = draw::storey_for(&doc) else {
            self.message = "Room: the project has no storey.".to_string();
            return;
        };
        let space = doc.spaces.iter().find_map(|(id, space)| {
            let outline: Vec<viewport::World> = space
                .boundary
                .iter()
                .map(|p| (p.x.nanometers(), p.y.nanometers()))
                .collect();
            (space.storey == storey && inside(&outline, seed)).then_some(*id)
        });
        if space.is_none()
            && let Err(why) = room::check(&doc, storey, seed)
        {
            self.message = format!("Room not made: {why}.");
            return;
        }
        match &mut self.room.draft {
            Some(draft) if draft.space == space => draft.seed = seed,
            draft => {
                *draft = Some(room::Draft {
                    space,
                    ..room::Draft::new(seed)
                });
            }
        }
    }

    /// The Room panel (T-217): the room being proposed, and the project's
    /// spaces, slabs and ceilings with their fields. Core has no command to
    /// edit those fields yet, so they are text (Q-89).
    pub(crate) fn room_panel(&mut self, ui: &mut egui::Ui) {
        if !self.plan.room {
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        let doc = session.document();
        let unit = doc.project.default_unit;
        ui.separator();
        ui.strong("Room");
        let mut propose = None;
        let mut cancel = false;
        // A draft for a space that is gone (deleted, or undone) is dropped.
        let gone = |space: &Uuid| !doc.spaces.contains_key(space);
        if self
            .room
            .draft
            .as_ref()
            .is_some_and(|d| d.space.as_ref().is_some_and(gone))
        {
            self.room.draft = None;
        }
        if let Some(draft) = &mut self.room.draft {
            let existing = draft
                .space
                .and_then(|id| doc.spaces.get(&id).map(|s| (id, s)));
            let (lacks_slab, lacks_ceiling) = match existing {
                Some((id, space)) => {
                    ui.label(format!("Space {}: add what it lacks", space.name));
                    room::missing(&doc, id)
                }
                None => {
                    ui.label(format!(
                        "Seed at ({}, {})",
                        format_length(Length::from_nanometers(draft.seed.0)),
                        format_length(Length::from_nanometers(draft.seed.1))
                    ));
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(140.0));
                    });
                    (true, true)
                }
            };
            if lacks_slab {
                ui.checkbox(&mut draft.slab, "Floor slab");
            }
            if lacks_slab && draft.slab {
                for (name, text) in [
                    ("Slab thickness", &mut draft.slab_thickness),
                    ("Slab elevation", &mut draft.slab_elevation),
                ] {
                    ui.label(format!("{name} (blank for the default):"));
                    length_text(ui, text, unit);
                }
            }
            if lacks_ceiling {
                ui.checkbox(&mut draft.ceiling, "Ceiling");
            }
            if lacks_ceiling && draft.ceiling {
                for (name, text) in [
                    ("Ceiling thickness", &mut draft.ceiling_thickness),
                    ("Ceiling elevation", &mut draft.ceiling_elevation),
                ] {
                    ui.label(format!("{name} (blank for the default):"));
                    length_text(ui, text, unit);
                }
            }
            let built = match draw::storey_for(&doc) {
                Some(storey) => draft.commands(&doc, unit, storey, || session.ids()),
                None => Err("the project has no storey".to_string()),
            };
            let name = existing.map_or_else(|| draft.name.trim(), |(_, s)| &s.name);
            let name = name.to_string();
            let why = built.as_ref().err().cloned();
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(built.is_ok(), egui::Button::new("Propose"))
                    .clicked()
                    && let Ok(commands) = built
                {
                    propose = Some((name, commands));
                }
                cancel = ui.button("Cancel").clicked();
                // Why Propose is disabled, beside it.
                if let Some(why) = why {
                    ui.colored_label(WARN, why);
                }
            });
        } else {
            ui.label("Click inside walls to make a room.");
        }
        let mut spaces: Vec<_> = doc.spaces.iter().collect();
        spaces.sort_by(|a, b| (&a.1.name, a.0).cmp(&(&b.1.name, b.0)));
        let mut edit = None;
        let rows = spaces
            .iter()
            .map(|(id, _)| Entity::Space(**id))
            .chain(doc.slabs.keys().map(|id| Entity::Slab(*id)))
            .chain(doc.ceilings.keys().map(|id| Entity::Ceiling(*id)));
        for entity in rows {
            if let Some(found) = room_edit_row(ui, &doc, entity, &mut self.room.edits) {
                edit = Some(found);
            }
        }
        if let Some((what, id, action)) = edit
            && !self.refused_by_pending(&what)
        {
            self.room.edits.remove(&id);
            self.propose_actions(&what, vec![action]);
        }
        if cancel {
            self.room.draft = None;
            self.message = "Room: cancelled.".to_string();
        } else if let Some((name, commands)) = propose
            && !self.refused_by_pending(&format!("Room {name}"))
        {
            self.room.draft = None;
            self.propose(&format!("Room {name}"), commands);
        }
    }

    /// For a selected space, slab or ceiling outside the Room tool: its
    /// fields, editable through SetSpace, SetSlab and SetCeiling (T-217b,
    /// Q-89).
    pub(crate) fn room_fields(&mut self, ui: &mut egui::Ui) {
        let (Some(session), Some(entity)) = (&self.session, self.plan.selected) else {
            return;
        };
        if self.plan.room
            || !matches!(
                entity,
                Entity::Space(_) | Entity::Slab(_) | Entity::Ceiling(_)
            )
        {
            return;
        }
        let doc = session.document();
        ui.separator();
        // What Delete removes with a space (T-247), as the status line says.
        if let (Entity::Space(_), Some((version, of, text))) = (entity, &self.delete_preview)
            && *version == session.version()
            && *of == entity
        {
            ui.label(text);
        }
        if let Some((what, id, action)) = room_edit_row(ui, &doc, entity, &mut self.room.edits)
            && !self.refused_by_pending(&what)
        {
            self.room.edits.remove(&id);
            self.propose_actions(&what, vec![action]);
        }
    }
}

/// One space, slab or ceiling with its fields and sources, a "new" box for
/// each field (blank leaves it unchanged, Q-89) and a button that proposes
/// the change: the proposal's description, the entity and the action.
pub(crate) fn room_edit_row(
    ui: &mut egui::Ui,
    doc: &archviz_core::Document,
    entity: Entity,
    edits: &mut std::collections::BTreeMap<Uuid, [String; 3]>,
) -> Option<(String, Uuid, Action)> {
    let unit = doc.project.default_unit;
    let id = entity_id(entity);
    let boxes = edits.entry(id).or_default();
    let (what, button, built) = match entity {
        Entity::Space(_) => {
            let s = doc.spaces.get(&id)?;
            ui.strong(format!("Space {}", s.name));
            ui.label(format!(
                "Seed ({}, {})",
                format_length(s.seed.x),
                format_length(s.seed.y)
            ));
            ui.horizontal(|ui| {
                ui.label("New name:");
                ui.add(egui::TextEdit::singleline(&mut boxes[0]).desired_width(140.0));
            });
            let [_, x, y] = boxes;
            for (name, text) in [("seed X", x), ("seed Y", y)] {
                ui.label(format!("New {name}:"));
                length_text_signed(ui, text, unit);
            }
            (
                format!("Edit space {}", s.name),
                "Change space",
                room::space_action(id, s.seed, boxes, unit),
            )
        }
        Entity::Slab(_) | Entity::Ceiling(_) => {
            let (kind, thickness, elevation) = match entity {
                Entity::Slab(_) => {
                    let s = doc.slabs.get(&id)?;
                    ("slab", &s.thickness, s.elevation.clone())
                }
                _ => {
                    let c = doc.ceilings.get(&id)?;
                    ("ceiling", &c.thickness, doc.ceiling_elevation(c)?)
                }
            };
            ui.strong(format!("Room {kind}"));
            ui.label(format!(
                "Thickness {} ({:?}); new:",
                format_length(thickness.value),
                thickness.source
            ));
            length_text(ui, &mut boxes[0], unit);
            ui.label(format!(
                "Elevation {} ({:?}); new:",
                format_length(elevation.value),
                elevation.source
            ));
            length_text_signed(ui, &mut boxes[1], unit);
            (
                format!("Edit {kind}"),
                if kind == "slab" {
                    "Change slab"
                } else {
                    "Change ceiling"
                },
                room::surface_action(entity, boxes, unit),
            )
        }
        _ => return None,
    };
    if let Err(e) = &built {
        ui.colored_label(WARN, e);
    }
    let clicked = ui
        .add_enabled(matches!(built, Ok(Some(_))), egui::Button::new(button))
        .clicked();
    match built {
        Ok(Some(action)) if clicked => Some((what, id, action)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::info_ui::entity_id;
    use crate::scene::Entity;
    use crate::scene::Scene;
    use crate::session::dimension_tests::{g5_shed, g5_shed_and_hut, g5_shed_divided};
    use crate::test_support::*;
    use archviz_core::Action;
    use archviz_core::Length;
    use archviz_core::Source;
    use archviz_core::Uuid;
    use archviz_core::format_length;
    use eframe::egui;

    /// T-217 Done when: the T-203 room gets a space, slab and ceiling in one
    /// proposal, and (T-246, DEC-5) the slab's outline equals the walls' outer
    /// faces exactly; moving a wall afterwards moves the slab edge with it.
    #[test]
    fn the_t203_room_gets_a_space_slab_and_ceiling_in_one_proposal() {
        let (ctx, mut app, center) = t203_room_with_room_tool("room-tool");
        let before = canonical(&app);
        app.room_click(center);
        assert!(app.room.draft.is_some(), "{}", app.message);
        // A name is required: Propose is not offered without one.
        let Some(draft) = &mut app.room.draft else {
            panic!("a draft");
        };
        draft.name = "Office".to_string();
        click_on(&ctx, &mut app, "Propose");
        assert!(app.room.draft.is_none(), "{}", app.message);
        let review = review_of(&app);
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        assert_eq!(canonical(&app), before, "nothing commits before Confirm");
        confirm_offscreen(&mut app);

        let doc = doc_of(&app);
        assert_eq!(
            (doc.spaces.len(), doc.slabs.len(), doc.ceilings.len()),
            (1, 1, 1)
        );
        let slab = doc.slabs.values().next().unwrap_or_else(|| panic!("slab"));
        let space_id = *doc.spaces.keys().next().unwrap_or_else(|| panic!("space"));
        assert_eq!(
            slab.boundary,
            archviz_core::Boundary::FromSpaces {
                spaces: vec![space_id]
            }
        );
        assert_eq!(slab.thickness.source, Source::Proposed);
        assert_eq!(slab.elevation.source, Source::Proposed);
        let ceiling = doc.ceilings.values().next().unwrap_or_else(|| panic!("c"));
        assert_eq!(
            ceiling.boundary,
            archviz_core::Boundary::FromSpace { space: space_id }
        );

        // The slab's outline is the outer faces of the four walls (DEC-5,
        // Q-97 (10)), which T-246 restored; the ceiling stays inside.
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let outline = &scene.slabs[0].outline;
        assert_eq!(outline.len(), 4);
        let faces = wall_box(&doc);
        assert_eq!(outline_box(outline), faces);
        assert_ne!(faces, inner_faces(&doc, center), "walls have thickness");

        // Move the east wall's outer face 1 ft; the slab edge follows it.
        let east = wall_id(&doc, "W-002");
        let action = Action::MoveWall(archviz_core::MoveWall {
            wall: east,
            reference: archviz_core::Reference::WallFace {
                wall: east,
                side: archviz_core::WallSide::Right,
                boundary: 0,
            },
            motion: archviz_core::Motion::Delta {
                delta: Length::from_nanometers(FT),
                source: None,
            },
            edit: None,
            absorb: Vec::new(),
        });
        app.propose_actions("Move wall", vec![action]);
        assert!(app.pending.is_some(), "{}", app.message);
        accept_all(&mut app);
        let review = review_of(&app);
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        confirm_offscreen(&mut app);
        let moved = doc_of(&app);
        let after = wall_box(&moved);
        assert_ne!(after, faces, "the wall moved");
        let scene = Scene::build(&moved).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(outline_box(&scene.slabs[0].outline), after);
    }

    /// The size of the slab mesh in the GLB of `doc`, in meters, sorted: the
    /// two horizontal sides and the thickness, read from the POSITION
    /// accessor's min and max (glTF axes do not matter to a sorted list).
    fn slab_size_in_glb(doc: &archviz_core::Document) -> Vec<f64> {
        let glb = archviz_export::write_glb(doc).unwrap_or_else(|e| panic!("glb: {e}"));
        let at =
            |i: usize| u32::from_le_bytes([glb[i], glb[i + 1], glb[i + 2], glb[i + 3]]) as usize;
        assert_eq!(&glb[16..20], b"JSON");
        let json: serde_json::Value =
            serde_json::from_slice(&glb[20..20 + at(12)]).unwrap_or_else(|e| panic!("json: {e}"));
        let slabs: Vec<&serde_json::Value> = json["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|n| n["name"].as_str().is_some_and(|s| s.starts_with("slab ")))
            .collect();
        assert_eq!(slabs.len(), 1, "one slab in the GLB");
        let mesh = slabs[0]["mesh"].as_u64().unwrap_or(u64::MAX) as usize;
        let accessor = json["meshes"][mesh]["primitives"][0]["attributes"]["POSITION"]
            .as_u64()
            .unwrap_or(u64::MAX) as usize;
        let a = &json["accessors"][accessor];
        let mut size: Vec<f64> = (0..3)
            .map(|k| a["max"][k].as_f64().unwrap_or(f64::NAN) - a["min"][k].as_f64().unwrap_or(0.0))
            .collect();
        size.sort_by(f64::total_cmp);
        size
    }

    /// T-246 Done when: a room made in the G-5 shed has a slab whose outline
    /// is the walls' outer faces, in the app and in the GLB.
    #[test]
    fn a_room_in_the_g5_shed_has_a_slab_out_to_the_outer_faces() {
        let (dir, shed) = g5_shed("room-g5-shed");
        let outer = [0, 0, 16 * FT, 12 * FT];
        assert_eq!(wall_box(&shed), outer, "16'-0\" by 12'-0\" outside");
        let (ctx, mut app) = app_with_room_tool(&dir);
        make_room(&ctx, &mut app, (8 * FT, 6 * FT), "Shed", "");
        let doc = doc_of(&app);
        assert_eq!((doc.spaces.len(), doc.slabs.len()), (1, 1));
        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            outline_box(&scene.slabs[0].outline),
            outer,
            "the app's slab"
        );
        // The GLB: 16'-0" x 12'-0" x 4" in meters.
        let size = slab_size_in_glb(&doc);
        for (got, want) in size.iter().zip([0.1016, 3.6576, 4.8768]) {
            assert!((got - want).abs() < 1e-4, "{size:?}");
        }
    }

    /// T-246 Done when: the shed with its interior wall, made into two
    /// rooms, has one slab spanning both and the interior wall; deleting one
    /// room leaves the slab over the other room and its walls only, and
    /// deleting the other removes it.
    #[test]
    fn two_rooms_in_the_divided_shed_share_one_slab_and_deleting_them_shrinks_it() {
        let (dir, _) = g5_shed_divided("room-g5-divided");
        let (ctx, mut app) = app_with_room_tool(&dir);
        make_room(&ctx, &mut app, (3 * FT, 6 * FT), "West", "");
        let one = doc_of(&app);
        assert_eq!(one.slabs.len(), 1);
        let west = *one.spaces.keys().next().unwrap_or_else(|| panic!("west"));
        let slab = *one.slabs.keys().next().unwrap_or_else(|| panic!("slab"));
        let west_only = {
            let scene = Scene::build(&one).unwrap_or_else(|e| panic!("{e}"));
            outline_box(&scene.slabs[0].outline)
        };
        assert!(
            west_only[2] < 16 * FT,
            "the west room's slab stops at the interior wall"
        );

        make_room(&ctx, &mut app, (12 * FT, 6 * FT), "East", "");
        let both = doc_of(&app);
        assert_eq!((both.spaces.len(), both.slabs.len()), (2, 1), "one slab");
        let east = *both
            .spaces
            .keys()
            .find(|id| **id != west)
            .unwrap_or_else(|| panic!("east"));
        let mut spaces = vec![west, east];
        spaces.sort();
        assert_eq!(
            both.slabs[&slab].boundary,
            archviz_core::Boundary::FromSpaces { spaces }
        );
        let scene = Scene::build(&both).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(scene.slabs.len(), 1);
        assert_eq!(
            outline_box(&scene.slabs[0].outline),
            [0, 0, 16 * FT, 12 * FT],
            "both rooms and the interior wall"
        );
        let size = slab_size_in_glb(&both);
        assert!(
            (size[0] - 0.1016).abs() < 1e-4 && (size[2] - 4.8768).abs() < 1e-4,
            "{size:?}"
        );

        // Deleting the east room leaves the slab over the west room only.
        let delete = |room: Uuid| {
            Action::DeleteEntity(archviz_core::DeleteEntity {
                entities: archviz_core::EntitySet::new([room]).unwrap_or_else(|| panic!("a set")),
            })
        };
        app.propose_actions("Delete room", vec![delete(east)]);
        assert!(app.pending.is_some(), "{}", app.message);
        accept_all(&mut app);
        confirm_offscreen(&mut app);
        let left = doc_of(&app);
        assert_eq!((left.spaces.len(), left.slabs.len()), (1, 1));
        let scene = Scene::build(&left).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(outline_box(&scene.slabs[0].outline), west_only);

        // Deleting the west room removes it.
        app.propose_actions("Delete room", vec![delete(west)]);
        accept_all(&mut app);
        confirm_offscreen(&mut app);
        assert!(doc_of(&app).slabs.is_empty());
    }

    /// DEC-24: a room joins an adjacent slab only when its thickness and
    /// elevation are equal to that slab's and they share a bounding wall.
    #[test]
    fn a_room_gets_its_own_slab_unless_it_matches_and_shares_a_wall() {
        // A different typed thickness: its own slab, as before.
        let (dir, _) = g5_shed_divided("room-g5-thick");
        let (ctx, mut app) = app_with_room_tool(&dir);
        make_room(&ctx, &mut app, (3 * FT, 6 * FT), "West", "");
        make_room(&ctx, &mut app, (12 * FT, 6 * FT), "East", "6");
        let doc = doc_of(&app);
        assert_eq!(doc.slabs.len(), 2, "6 in against 4 in");
        // A typed thickness equal to the catalog one still joins.
        let (dir, _) = g5_shed_divided("room-g5-equal");
        let (ctx, mut app) = app_with_room_tool(&dir);
        make_room(&ctx, &mut app, (3 * FT, 6 * FT), "West", "");
        make_room(&ctx, &mut app, (12 * FT, 6 * FT), "East", "4");
        assert_eq!(doc_of(&app).slabs.len(), 1);
        // A hut that shares no wall with the shed.
        let (dir, _) = g5_shed_and_hut("room-g5-hut");
        let (ctx, mut app) = app_with_room_tool(&dir);
        make_room(&ctx, &mut app, (8 * FT, 6 * FT), "Shed", "");
        make_room(&ctx, &mut app, (35 * FT, 5 * FT), "Hut", "");
        assert_eq!(doc_of(&app).slabs.len(), 2, "no shared wall");
    }

    /// T-217: a click with no closed boundary is refused with the reason and
    /// proposes nothing; each box leaves its command out.
    #[test]
    fn a_click_outside_the_walls_is_refused_with_the_reason() {
        let (ctx, mut app, center) = t203_room_with_room_tool("room-refused");
        let before = canonical(&app);
        app.room_click((center.0 + 100 * FT, center.1 + 100 * FT));
        assert!(app.room.draft.is_none());
        assert!(
            app.message.starts_with("Room not made: "),
            "{}",
            app.message
        );
        assert!(app.pending.is_none());
        assert_eq!(canonical(&app), before);

        app.room_click(center);
        let Some(draft) = &mut app.room.draft else {
            panic!("a draft");
        };
        draft.name = "Office".to_string();
        draft.slab = false;
        click_on(&ctx, &mut app, "Propose");
        confirm_offscreen(&mut app);
        let doc = doc_of(&app);
        assert_eq!(
            (doc.spaces.len(), doc.slabs.len(), doc.ceilings.len()),
            (1, 0, 1)
        );
    }

    /// T-217b Done when: retyping each field in the app changes only that
    /// field, and its source becomes UserStated; undo restores the document
    /// byte-identically.
    #[test]
    fn retyping_each_room_field_changes_only_that_field_and_undo_restores_it() {
        let (ctx, mut app, _, [space, slab, ceiling]) = room_made("room-edit");
        let before_doc = doc_of(&app);
        let before = canonical(&app);
        // Nothing typed proposes nothing.
        app.plan.selected = Some(Entity::Slab(slab));
        texts(&ctx, &mut app);
        click_on(&ctx, &mut app, "Change slab");
        assert!(app.pending.is_none());

        type Edit = fn(&mut archviz_core::Document, Uuid);
        let cases: [(Entity, usize, &str, &str, Edit); 6] = [
            (Entity::Space(space), 0, "Den", "Change space", |d, id| {
                if let Some(s) = d.spaces.get_mut(&id) {
                    s.name = "Den".to_string();
                }
            }),
            (Entity::Space(space), 1, "-6", "Change space", |d, id| {
                if let Some(s) = d.spaces.get_mut(&id) {
                    s.seed.x = Length::from_nanometers(-6 * INCH);
                }
            }),
            (Entity::Slab(slab), 0, "6", "Change slab", |d, id| {
                if let Some(s) = d.slabs.get_mut(&id) {
                    s.thickness = archviz_core::Sourced {
                        value: Length::from_nanometers(6 * INCH),
                        source: Source::UserStated,
                    };
                }
            }),
            (Entity::Slab(slab), 1, "-2", "Change slab", |d, id| {
                if let Some(s) = d.slabs.get_mut(&id) {
                    s.elevation = archviz_core::Sourced {
                        value: Length::from_nanometers(-2 * INCH),
                        source: Source::UserStated,
                    };
                }
            }),
            (
                Entity::Ceiling(ceiling),
                0,
                "1/2",
                "Change ceiling",
                |d, id| {
                    if let Some(c) = d.ceilings.get_mut(&id) {
                        c.thickness = archviz_core::Sourced {
                            value: Length::from_nanometers(INCH / 2),
                            source: Source::UserStated,
                        };
                    }
                },
            ),
            (
                Entity::Ceiling(ceiling),
                1,
                "100",
                "Change ceiling",
                |d, id| {
                    if let Some(c) = d.ceilings.get_mut(&id) {
                        c.elevation = Some(archviz_core::Sourced {
                            value: Length::from_nanometers(100 * INCH),
                            source: Source::UserStated,
                        });
                    }
                },
            ),
        ];
        for (entity, which, text, button, edit) in cases {
            retype_room(&ctx, &mut app, entity, which, text, button);
            assert!(app.pending.is_some(), "{text}: {}", app.message);
            accept_all(&mut app);
            let review = review_of(&app);
            assert!(review.blocked.is_empty(), "{:?}", review.blocked);
            confirm_offscreen(&mut app);
            let mut expect = before_doc.clone();
            edit(&mut expect, entity_id(entity));
            let after = doc_of(&app);
            assert_eq!(
                (after.spaces, after.slabs, after.ceilings),
                (expect.spaces, expect.slabs, expect.ceilings),
                "{text}: {}",
                app.message
            );
            click_on(&ctx, &mut app, "Undo");
            assert_eq!(canonical(&app), before, "undo of {text}");
        }
    }

    /// T-217b Done when: a non-positive thickness and a seed outside the
    /// walls each show their error or violation before Confirm, and nothing
    /// commits.
    #[test]
    fn a_bad_thickness_and_a_seed_outside_the_walls_show_before_confirm() {
        let (ctx, mut app, center, [space, slab, ceiling]) = room_made("room-edit-bad");
        let before = canonical(&app);
        // Zero reaches core, which refuses it by name; no review opens.
        retype_room(&ctx, &mut app, Entity::Slab(slab), 0, "0", "Change slab");
        assert!(app.pending.is_none());
        assert!(
            app.message.contains("thickness must be more than 0"),
            "{}",
            app.message
        );
        // Negative is refused where it is typed: the button is disabled and
        // the reason is drawn.
        app.message.clear();
        retype_room(
            &ctx,
            &mut app,
            Entity::Ceiling(ceiling),
            0,
            "-3",
            "Change ceiling",
        );
        assert!(app.pending.is_none());
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn.iter().any(|(t, _)| t.contains("cannot be negative")),
            "{drawn:?}"
        );
        // A seed in no closed boundary is a violation that blocks Confirm.
        app.room.edits.clear();
        let far = format_length(Length::from_nanometers(center.0 + 100 * FT));
        retype_room(
            &ctx,
            &mut app,
            Entity::Space(space),
            1,
            &far,
            "Change space",
        );
        assert!(app.pending.is_some(), "{}", app.message);
        let review = review_of(&app);
        assert!(!review.blocked.is_empty(), "{:?}", review.violations);
        assert!(
            review.violations.iter().any(|v| v.contains("space")),
            "{:?}",
            review.violations
        );
        assert_eq!(canonical(&app), before, "nothing committed");
    }

    /// Deletes `ids` in one proposal and confirms it.
    fn remove(app: &mut crate::App, ids: &[Uuid]) {
        let entities =
            archviz_core::EntitySet::new(ids.iter().copied()).unwrap_or_else(|| panic!("a set"));
        app.propose_actions(
            "Delete",
            vec![Action::DeleteEntity(archviz_core::DeleteEntity {
                entities,
            })],
        );
        commit_review(app);
    }

    /// The G-5 shed with one room named Shed, open with the Room tool off.
    /// Returns the context, the app, the space, the slab and the ceiling.
    fn shed_with_room(tag: &str) -> (egui::Context, crate::App, [Uuid; 3]) {
        let (dir, _) = g5_shed(tag);
        let (ctx, mut app) = app_with_room_tool(&dir);
        make_room(&ctx, &mut app, (8 * FT, 6 * FT), "Shed", "");
        click_on(&ctx, &mut app, "Room tool");
        assert!(!app.plan.room);
        let doc = doc_of(&app);
        let ids = [
            *doc.spaces.keys().next().unwrap_or_else(|| panic!("space")),
            *doc.slabs.keys().next().unwrap_or_else(|| panic!("slab")),
            *doc.ceilings.keys().next().unwrap_or_else(|| panic!("c")),
        ];
        (ctx, app, ids)
    }

    /// Clicks the plan where it draws the world point `at`.
    fn click_world(ctx: &egui::Context, app: &mut crate::App, at: (i64, i64)) {
        let _ = texts(ctx, app);
        let at = app.plan.screen_of(at).unwrap_or_else(|| panic!("no view"));
        click_at(ctx, app, at);
    }

    /// The commands of the proposal under review, as JSON.
    fn pending_commands(app: &crate::App) -> Vec<serde_json::Value> {
        let (_, review) = app.pending.as_ref().unwrap_or_else(|| panic!("no review"));
        let confirmed = review.clone().confirm();
        confirmed.pending().action["commands"]
            .as_array()
            .cloned()
            .unwrap_or_else(|| panic!("commands"))
    }

    /// T-247 Done when: with its slab and ceiling deleted, a click inside the
    /// G-5 shed selects the space and Delete removes it, after which the Room
    /// tool clicked there proposes a new space.
    #[test]
    fn a_space_without_slab_or_ceiling_is_selected_deleted_and_made_again() {
        let (ctx, mut app, [space, slab, ceiling]) = shed_with_room("room-delete-space");
        remove(&mut app, &[slab, ceiling]);
        let middle = (8 * FT, 6 * FT);
        click_world(&ctx, &mut app, middle);
        assert_eq!(app.plan.selected, Some(Entity::Space(space)));
        // The panel names what Delete removes.
        let drawn = texts(&ctx, &mut app);
        assert!(
            drawn
                .iter()
                .any(|(t, _)| t == "Delete removes space \"Shed\""),
            "{drawn:?}"
        );
        let at = app
            .plan
            .screen_of(middle)
            .unwrap_or_else(|| panic!("no view"));
        shapes_after(&ctx, &mut app, at, vec![key(egui::Key::Delete)]);
        let commands = pending_commands(&app);
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0]["kind"], "delete_entity");
        assert_eq!(
            commands[0]["args"]["entities"],
            serde_json::json!([space.to_string()])
        );
        click_on(&ctx, &mut app, "Confirm");
        assert!(doc_of(&app).spaces.is_empty(), "{}", app.message);

        click_on(&ctx, &mut app, "Room tool");
        app.room_click(middle);
        let Some(draft) = &mut app.room.draft else {
            panic!("a draft: {}", app.message);
        };
        assert_eq!(draft.space, None);
        draft.name = "Again".to_string();
        click_on(&ctx, &mut app, "Propose");
        assert_eq!(pending_commands(&app)[0]["kind"], "create_space");
    }

    /// T-247: the panel of a selected space names its ceiling and its slab
    /// with it.
    #[test]
    fn a_selected_space_names_its_ceiling_and_slab_in_the_panel() {
        let (ctx, mut app, [space, ..]) = shed_with_room("room-delete-names");
        app.plan.selected = Some(Entity::Space(space));
        let drawn = texts(&ctx, &mut app);
        let line = drawn
            .iter()
            .map(|(t, _)| t)
            .find(|t| t.starts_with("Delete removes space \"Shed\""))
            .unwrap_or_else(|| panic!("{drawn:?}"));
        assert!(line.contains("ceiling") && line.contains("slab"), "{line}");
    }

    /// T-247 Done when: with only the slab deleted, the Room tool proposes
    /// exactly one CreateSlab naming the existing space and no CreateSpace.
    #[test]
    fn the_room_tool_offers_only_the_missing_slab() {
        let (ctx, mut app, [space, slab, _]) = shed_with_room("room-refit-slab");
        remove(&mut app, &[slab]);
        click_on(&ctx, &mut app, "Room tool");
        app.room_click((8 * FT, 6 * FT));
        let drawn = texts(&ctx, &mut app);
        let has = |label: &str| drawn.iter().any(|(t, _)| t == label);
        assert!(has("Space Shed: add what it lacks"), "{drawn:?}");
        assert!(has("Floor slab"));
        assert!(!has("Ceiling"), "it has its ceiling");
        assert!(!has("Name"), "no name box");
        click_on(&ctx, &mut app, "Propose");
        let commands = pending_commands(&app);
        assert_eq!(commands.len(), 1, "{commands:?}");
        assert_eq!(commands[0]["kind"], "create_slab");
        assert_eq!(
            commands[0]["args"]["boundary"]["spaces"],
            serde_json::json!([space.to_string()])
        );
        commit_review(&mut app);
        let doc = doc_of(&app);
        assert_eq!(
            (doc.spaces.len(), doc.slabs.len(), doc.ceilings.len()),
            (1, 1, 1)
        );
    }

    /// T-247 Done when: every case in which the Room tool's Propose is
    /// disabled shows a reason beside it.
    #[test]
    fn every_disabled_propose_says_why() {
        let (ctx, mut app, [_, slab, _]) = shed_with_room("room-reasons");
        let check = |ctx: &egui::Context, app: &mut crate::App, reason: &str| {
            let drawn = texts(ctx, app);
            let rect = |label: &str| {
                drawn
                    .iter()
                    .find(|(t, _)| t.starts_with(label))
                    .map(|(_, r)| *r)
                    .unwrap_or_else(|| panic!("{label}: {drawn:?}"))
            };
            let (button, why) = (rect("Propose"), rect(reason));
            assert!(
                (why.min.y - button.min.y).abs() < 20.0,
                "{reason} is not beside Propose: {why:?} {button:?}"
            );
            click_on(ctx, app, "Propose");
            assert!(app.pending.is_none(), "{reason}: Propose was enabled");
        };
        // The space lacks neither part.
        click_on(&ctx, &mut app, "Room tool");
        app.room_click((8 * FT, 6 * FT));
        check(&ctx, &mut app, "it has its floor slab and ceiling already");

        // The space lacks its slab, and nothing is ticked.
        remove(&mut app, &[slab]);
        app.room_click((8 * FT, 6 * FT));
        if let Some(d) = &mut app.room.draft {
            d.slab = false;
        }
        check(&ctx, &mut app, "tick Floor slab");
        for (thickness, elevation, reason) in [
            ("x", "", "slab thickness: "),
            ("0", "", "slab thickness: "),
            ("", "x", "slab elevation: "),
        ] {
            if let Some(d) = &mut app.room.draft {
                d.slab = true;
                d.slab_thickness = thickness.to_string();
                d.slab_elevation = elevation.to_string();
            }
            check(&ctx, &mut app, reason);
        }

        // A new space: a blank name, and each bad value.
        let (dir, _) = g5_shed("room-reasons-new");
        let (ctx, mut app) = app_with_room_tool(&dir);
        app.room_click((8 * FT, 6 * FT));
        check(&ctx, &mut app, "name: type a name");
        type Set = fn(&mut crate::room::Draft);
        let cases: [(Set, &str); 4] = [
            (|d| d.slab_thickness = "x".to_string(), "slab thickness: "),
            (|d| d.slab_elevation = "x".to_string(), "slab elevation: "),
            (
                |d| d.ceiling_thickness = "x".to_string(),
                "ceiling thickness: ",
            ),
            (
                |d| d.ceiling_elevation = "x".to_string(),
                "ceiling elevation: ",
            ),
        ];
        for (set, reason) in cases {
            if let Some(d) = &mut app.room.draft {
                *d = crate::room::Draft::new(d.seed);
                d.name = "Shed".to_string();
                set(d);
            }
            check(&ctx, &mut app, reason);
        }
    }

    /// T-247 Done when: clicks stepping through slab, ceiling, space and roof
    /// on the shop visit each once and return to the first, and the status
    /// line says another click selects the next. The fixture has no ceiling,
    /// so the Room tool adds the Extension's first.
    #[test]
    fn clicks_on_the_shop_step_through_slab_ceiling_space_and_roof() {
        let (dir, doc) = crate::scene::tests::shop("room-cycle-shop");
        let extension = doc
            .spaces
            .iter()
            .find(|(_, s)| s.name == "Extension")
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("the Extension"));
        let (ctx, mut app) = app_with_room_tool(&dir);
        let seed = doc.spaces[&extension].seed;
        app.room_click((seed.x.nanometers(), seed.y.nanometers()));
        click_on(&ctx, &mut app, "Propose");
        commit_review(&mut app);
        click_on(&ctx, &mut app, "Room tool");
        let doc = doc_of(&app);
        assert_eq!(doc.ceilings.len(), 1, "{}", app.message);
        assert_eq!((doc.spaces.len(), doc.slabs.len()), (4, 1));

        let scene = Scene::build(&doc).unwrap_or_else(|e| panic!("{e}"));
        let ((x0, y0), (x1, y1)) = scene
            .extent(Entity::Space(extension))
            .unwrap_or_else(|| panic!("extent"));
        let tolerance = 6 * INCH;
        let point = (1..20)
            .flat_map(|i| (1..20).map(move |j| (i, j)))
            .map(|(i, j)| (x0 + (x1 - x0) * i / 20, y0 + (y1 - y0) * j / 20))
            .find(|p| {
                matches!(scene.pick(*p, tolerance), Some(Entity::Slab(_)))
                    && scene.stack(*p, tolerance).len() == 4
            })
            .unwrap_or_else(|| panic!("no point under all four"));
        let mut seen = Vec::new();
        for _ in 0..5 {
            click_world(&ctx, &mut app, point);
            seen.push(app.plan.selected.unwrap_or_else(|| panic!("selected")));
            let status = app.status();
            assert!(status.contains("click again for the next"), "{status}");
        }
        assert!(
            matches!(
                seen[..],
                [
                    Entity::Slab(_),
                    Entity::Ceiling(_),
                    Entity::Space(_),
                    Entity::Roof(_),
                    Entity::Slab(_)
                ]
            ),
            "{seen:?}"
        );
        assert_eq!(seen[2], Entity::Space(extension));
        assert_eq!(seen[0], seen[4]);
    }

    /// T-217b: spaces and ceilings are selectable on the plan: clicks on a
    /// room's floor step through the slab, its ceiling and its space.
    #[test]
    fn clicks_on_a_room_step_through_slab_ceiling_and_space() {
        let (_, app, center, [space, slab, ceiling]) = room_made("room-edit-pick");
        let scene = Scene::build(&doc_of(&app)).unwrap_or_else(|e| panic!("{e}"));
        let mut at = None;
        let mut seen = Vec::new();
        for _ in 0..4 {
            at = scene.pick_cycling(center, 0, at);
            seen.extend(at);
        }
        assert_eq!(
            seen,
            [
                Entity::Slab(slab),
                Entity::Ceiling(ceiling),
                Entity::Space(space),
                Entity::Slab(slab)
            ]
        );
        assert!(seen.iter().all(|e| scene.contains(*e)));
    }
}
