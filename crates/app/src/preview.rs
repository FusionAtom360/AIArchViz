//! A pending proposal drawn on the plan (T-245, Q-97 (4), spec 3.1, 8.3).
//!
//! While a proposal waits in the review panel, the plan draws the document
//! the proposal would produce. The app computes no geometry (P2): the
//! document is core's own, made by applying the proposal's resolved commands
//! to a copy of the session's document through `History::apply_entry`, the
//! call a commit makes. [`Proposed`] only compares the plan built from that
//! document with the plan built from the committed one, element by element.

use std::collections::{BTreeMap, BTreeSet};

use archviz_core::{Document, Event, Function, History, LogEntry, ProposedAction, Uuid};

use crate::scene::Scene;
use crate::session::Pending;
use crate::viewport::World;

/// What the proposal does to the plan, by element id. Ids are unique across
/// walls, openings, equipment and slabs, so one set each is enough.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposed {
    /// The plan the proposal would produce.
    pub after: Scene,
    /// Elements the proposal adds.
    pub added: BTreeSet<Uuid>,
    /// Elements it changes: another place, shape or phase.
    pub changed: BTreeSet<Uuid>,
    /// Where each changed element is now, when that is not where it ends.
    pub before: BTreeMap<Uuid, Vec<World>>,
    /// The outlines of the elements it removes, as committed.
    pub removed: Vec<Vec<World>>,
    /// An agent's pending proposal (T-321): what it adds is drawn dashed
    /// and what it removes is struck through.
    pub agent: bool,
}

/// One element as the plan draws it: its outline, and for a wall its phase.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Element {
    outline: Vec<World>,
    phase: Option<Function>,
}

/// The corners of a rectangle given by its min and max corners.
pub fn corners(r: &(World, World)) -> Vec<World> {
    vec![r.0, (r.1.0, r.0.1), r.1, (r.0.0, r.1.1)]
}

/// Every wall, opening, item of equipment and slab of `scene`.
fn elements(scene: &Scene) -> BTreeMap<Uuid, Element> {
    let mut out = BTreeMap::new();
    for w in &scene.walls {
        let _ = out.insert(
            w.id,
            Element {
                outline: w.footprint.clone(),
                phase: Some(w.function),
            },
        );
    }
    for o in &scene.openings {
        let _ = out.insert(
            o.id,
            Element {
                outline: corners(&o.rect),
                phase: None,
            },
        );
    }
    for o in &scene.occurrences {
        let _ = out.insert(
            o.id,
            Element {
                outline: corners(&o.rect),
                phase: None,
            },
        );
    }
    for s in &scene.slabs {
        let _ = out.insert(
            s.id,
            Element {
                outline: s.outline.clone(),
                phase: None,
            },
        );
    }
    out
}

impl Proposed {
    /// What building `after` instead of `before` does to the plan.
    pub fn new(before: &Scene, after: Scene) -> Proposed {
        let (was, will) = (elements(before), elements(&after));
        let mut proposed = Proposed {
            after,
            added: BTreeSet::new(),
            changed: BTreeSet::new(),
            before: BTreeMap::new(),
            removed: Vec::new(),
            agent: false,
        };
        for (id, now) in &will {
            match was.get(id) {
                None => {
                    let _ = proposed.added.insert(*id);
                }
                Some(then) if then != now => {
                    let _ = proposed.changed.insert(*id);
                    if then.outline != now.outline {
                        let _ = proposed.before.insert(*id, then.outline.clone());
                    }
                }
                Some(_) => {}
            }
        }
        for (id, then) in &was {
            if !will.contains_key(id) {
                proposed.removed.push(then.outline.clone());
            }
        }
        proposed
    }
}

/// The document `pending` would produce on top of `document`, made by core:
/// the proposal's resolved commands and demotions, applied as a commit
/// applies them.
pub fn document_after(document: &Document, pending: &Pending) -> Result<Document, String> {
    let resolved = pending
        .result
        .get("resolved")
        .filter(|v| !v.is_null())
        .cloned()
        .ok_or_else(|| "the proposal lists no resolved commands".to_string())?;
    let action: ProposedAction = serde_json::from_value(resolved).map_err(|e| e.to_string())?;
    let ProposedAction::Commands { commands } = action else {
        return Err("an undo or redo is not drawn".to_string());
    };
    let demoted = pending
        .result
        .get("constraint_status")
        .and_then(serde_json::Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(_, report)| report["outcome"] == "demoted")
        .map(|(id, _)| serde_json::from_value(serde_json::Value::String(id.clone())))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let mut history = History::new(document.clone());
    let entry = LogEntry {
        sequence: history.version().saturating_add(1),
        timestamp_ms: 0,
        actor: "preview".to_string(),
        event: Event::Commit {
            commands,
            demoted,
            group: None,
        },
    };
    history.apply_entry(&entry).map_err(|e| e.to_string())?;
    Ok(history.document().clone())
}

/// The plan `pending` would produce, compared with the committed `before`.
/// `baseline` is the session's (6.7).
pub fn build(
    document: &Document,
    baseline: &Document,
    before: &Scene,
    pending: &Pending,
) -> Result<Proposed, String> {
    let after = document_after(document, pending)?;
    let scene = Scene::build(&after)?.with_baseline(baseline);
    Ok(Proposed::new(before, scene))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::WallShape;
    use archviz_core::{DeleteEntity, Direction, EntitySet};
    use serde_json::json;

    fn wall(n: u128, footprint: Vec<World>, function: Function) -> WallShape {
        let id = Uuid::from_bytes(n.to_be_bytes());
        WallShape {
            id,
            label: format!("W-{n}"),
            function,
            direction: Direction::PosX,
            footprint,
            across: archviz_core::Axis::Y,
            left: 0,
            right: 0,
            ends: [(0, 0), (0, 0)],
            nodes: [id, id],
        }
    }

    fn square(x: i64) -> Vec<World> {
        vec![(x, 0), (x + 10, 0), (x + 10, 10), (x, 10)]
    }

    fn scene(walls: Vec<WallShape>) -> Scene {
        Scene {
            walls,
            ..Scene::default()
        }
    }

    /// Added, changed (moved and rephased), removed and untouched walls are
    /// told apart; a moved one keeps its old outline, a rephased one has no
    /// old place to show.
    #[test]
    fn walls_are_added_changed_removed_or_untouched() {
        let before = scene(vec![
            wall(1, square(0), Function::Existing),
            wall(2, square(100), Function::Existing),
            wall(3, square(200), Function::Existing),
            wall(4, square(300), Function::Existing),
        ]);
        let after = scene(vec![
            wall(1, square(0), Function::Existing),
            wall(2, square(110), Function::Existing),
            wall(3, square(200), Function::Demolished),
            wall(5, square(500), Function::New),
        ]);
        let p = Proposed::new(&before, after);
        let id = |n: u128| Uuid::from_bytes(n.to_be_bytes());
        assert_eq!(p.added, BTreeSet::from([id(5)]));
        assert_eq!(p.changed, BTreeSet::from([id(2), id(3)]));
        assert_eq!(p.before, BTreeMap::from([(id(2), square(100))]));
        assert_eq!(p.removed, vec![square(300)]);
    }

    #[test]
    fn a_proposal_that_changes_nothing_is_empty() {
        let s = scene(vec![wall(1, square(0), Function::New)]);
        let p = Proposed::new(&s, s.clone());
        assert!(p.added.is_empty() && p.changed.is_empty() && p.removed.is_empty());
    }

    /// A proposal core cannot apply gives an error, not a plan.
    #[test]
    fn a_proposal_core_cannot_apply_is_an_error() {
        let (_, doc) = crate::scene::tests::shop("preview-unit");
        let none = Pending {
            action: json!(null),
            result: json!({}),
        };
        assert!(document_after(&doc, &none).is_err());
        let undo = Pending {
            action: json!(null),
            result: json!({ "resolved": { "kind": "undo" } }),
        };
        assert_eq!(
            document_after(&doc, &undo),
            Err("an undo or redo is not drawn".to_string())
        );
        // A deletion of what is not there fails in core's apply.
        let missing = EntitySet::new([Uuid::from_bytes([7; 16])])
            .map(|entities| archviz_core::Action::DeleteEntity(DeleteEntity { entities }));
        let command = archviz_core::Command {
            id: Uuid::from_bytes([1; 16]),
            idempotency_key: Uuid::from_bytes([2; 16]),
            action: missing.unwrap_or_else(|| panic!("an entity set")),
        };
        let resolved = serde_json::to_value(ProposedAction::Commands {
            commands: vec![command],
        })
        .unwrap_or_else(|e| panic!("{e}"));
        let bad = Pending {
            action: json!(null),
            result: json!({ "resolved": resolved }),
        };
        assert!(document_after(&doc, &bad).is_err());
    }

    use crate::App;
    use crate::deletion;
    use crate::plan_view::tests::{drawn, outlines, same_box, strokes};
    use crate::plan_view::{GHOST, PROPOSED, faded};
    use crate::scene::Entity;
    use crate::test_support::*;
    use eframe::egui::{Color32, Context, Pos2};

    /// A wall's footprint where the plan draws it.
    fn on_screen(app: &App, footprint: &[World]) -> Vec<Pos2> {
        footprint
            .iter()
            .map(|p| {
                app.plan
                    .screen_of(*p)
                    .unwrap_or_else(|| panic!("off screen"))
            })
            .collect()
    }

    /// A frame with the pointer over the plan's corner and nothing pressed.
    fn frame(ctx: &Context, app: &mut App) -> Vec<eframe::egui::epaint::ClippedShape> {
        shapes_after(ctx, app, Pos2::new(5.0, 5.0), Vec::new())
    }

    /// The colors the plan draws a wall's outline in when nothing is
    /// proposed: existing, new in either theme, demolished.
    fn normal() -> [Color32; 4] {
        [
            crate::plan_view::EXISTING,
            Color32::from_gray(30),
            Color32::from_gray(220),
            crate::plan_view::DEMOLISHED,
        ]
    }

    /// T-245 done when: a pending Delete of a wall shows it as a dashed
    /// ghost: dashes in the ghost color along its footprint, and no solid
    /// outline of it in any color.
    #[test]
    fn a_pending_delete_of_a_wall_is_a_dashed_ghost() {
        let (ctx, mut app, _) = shop_app("preview-delete");
        let wall = wall_shape(&app, "W-011");
        let before = frame(&ctx, &mut app);
        assert!(!drawn(&before, GHOST));
        let actions = deletion::actions(&doc_of(&app), wall.id);
        app.propose_actions("Delete", actions);
        assert!(app.pending.is_some(), "{}", app.message);
        let shapes = frame(&ctx, &mut app);
        let proposal = app
            .plan
            .proposal
            .as_ref()
            .unwrap_or_else(|| panic!("no preview: {:?}", app.previewed));
        assert!(proposal.removed.contains(&wall.footprint));
        assert!(!proposal.after.walls.iter().any(|w| w.id == wall.id));

        // Dashes: short separate segments, all within the wall's box.
        let corners = on_screen(&app, &wall.footprint);
        let dashes = strokes(&shapes, GHOST);
        assert!(dashes.len() >= 4, "{dashes:?}");
        let (lo, hi) = corners.iter().fold(
            (Pos2::new(f32::MAX, f32::MAX), Pos2::new(f32::MIN, f32::MIN)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        );
        for [a, b] in &dashes {
            assert!(a.distance(*b) <= 6.5, "a dash, not a line: {a:?} {b:?}");
            for p in [a, b] {
                assert!(
                    p.x >= lo.x - 1.0
                        && p.x <= hi.x + 1.0
                        && p.y >= lo.y - 1.0
                        && p.y <= hi.y + 1.0,
                    "{p:?} outside {lo:?} {hi:?}"
                );
            }
        }
        // No solid outline of it in any color.
        let now = outlines(&shapes);
        assert!(
            !now.iter().any(|(points, _, _)| same_box(points, &corners)),
            "the deleted wall is still drawn solid"
        );
        // Every other wall is drawn as it was.
        let was = outlines(&before);
        let changed = &proposal.changed;
        for w in scene_of(&app)
            .walls
            .iter()
            .filter(|w| w.id != wall.id && !changed.contains(&w.id))
        {
            let box_of = on_screen(&app, &w.footprint);
            let color = |all: &[(Vec<Pos2>, f32, Color32)]| {
                all.iter()
                    .find(|(p, _, _)| same_box(p, &box_of))
                    .map(|(_, _, c)| *c)
            };
            assert!(color(&was).is_some(), "{} was drawn", w.label);
            assert_eq!(color(&now), color(&was), "{}", w.label);
        }
    }

    /// T-245 done when: a pending dimension change shows the wall at its new
    /// and its old position: the new in the proposed color, the old faded,
    /// and neither in the wall's normal color.
    #[test]
    fn a_pending_move_shows_the_wall_at_its_new_and_its_old_position() {
        let (ctx, mut app, _) = shop_app("preview-move");
        let old = wall_shape(&app, "W-013").footprint;
        drag_wall(&ctx, &mut app, "W-013", 1);
        assert!(app.pending.is_some(), "{}", app.message);
        let shapes = frame(&ctx, &mut app);
        let proposal = app
            .plan
            .proposal
            .as_ref()
            .unwrap_or_else(|| panic!("no preview: {:?}", app.previewed));
        let new = proposal
            .after
            .walls
            .iter()
            .find(|w| w.label == "W-013")
            .map(|w| w.footprint.clone())
            .unwrap_or_else(|| panic!("W-013 after"));
        assert_ne!(new, old, "the proposal moves the wall");
        let (old, new) = (on_screen(&app, &old), on_screen(&app, &new));
        let all = outlines(&shapes);
        let at = |points: &[Pos2], color: Color32| {
            all.iter()
                .any(|(p, _, c)| same_box(p, points) && *c == color)
        };
        assert!(at(&new, PROPOSED), "the new position is proposed");
        assert!(at(&old, faded()), "the old position is faded");
        for color in normal() {
            assert!(!at(&old, color), "the old position is not drawn as it was");
            assert!(!at(&new, color), "the new position is not drawn plain");
        }
    }

    /// T-245 done when: Discard leaves the drawn shapes equal to those before
    /// the proposal.
    #[test]
    fn discard_leaves_the_drawn_shapes_as_they_were() {
        let (ctx, mut app, _) = shop_app("preview-discard");
        // The drag selects the wall; select it first so only the proposal differs.
        let id = wall_shape(&app, "W-013").id;
        app.plan.selected = Some(Entity::Wall(id));
        let before = frame(&ctx, &mut app);
        drag_wall(&ctx, &mut app, "W-013", 1);
        assert!(app.pending.is_some(), "{}", app.message);
        let during = frame(&ctx, &mut app);
        // The plan's canvas is where a proposed wall is drawn; the panels
        // around it animate on their own, so only the canvas is compared.
        let canvas = during
            .iter()
            .find(|c| {
                outlines(std::slice::from_ref(c))
                    .iter()
                    .any(|(_, _, c)| *c == PROPOSED)
            })
            .map(|c| c.clip_rect)
            .unwrap_or_else(|| panic!("the proposal is drawn"));
        let on_canvas = |shapes: &[eframe::egui::epaint::ClippedShape]| -> Vec<_> {
            shapes
                .iter()
                .filter(|c| c.clip_rect == canvas)
                .cloned()
                .collect()
        };
        assert_ne!(
            on_canvas(&during),
            on_canvas(&before),
            "the proposal changes the plan"
        );
        // The review is taller than the test window, so its Discard is out
        // of view; drop it as Discard does.
        app.release();
        let _ = frame(&ctx, &mut app);
        assert!(app.plan.proposal.is_none());
        let after = frame(&ctx, &mut app);
        assert!(!on_canvas(&before).is_empty());
        assert!(
            on_canvas(&after) == on_canvas(&before),
            "the plan differs from before the proposal"
        );
    }
    /// T-245 done when: the preview of a proposal equals, in geometry, the
    /// plan drawn after it is confirmed.
    #[test]
    fn the_preview_equals_the_plan_after_confirming() {
        let (ctx, mut app, _) = shop_app("preview-equals");
        drag_wall(&ctx, &mut app, "W-013", 1);
        let _ = frame(&ctx, &mut app);
        let mut previewed = app
            .plan
            .proposal
            .as_ref()
            .map(|p| p.after.clone())
            .unwrap_or_else(|| panic!("no preview: {:?}", app.previewed));
        confirm_offscreen(&mut app);
        let _ = frame(&ctx, &mut app);
        assert!(app.plan.proposal.is_none());
        let mut committed = scene_of(&app).clone();
        assert!(!committed.walls.is_empty());
        // Ghosts are the baseline's, not the proposal's.
        previewed.ghosts.clear();
        committed.ghosts.clear();
        assert_eq!(previewed, committed);
    }

    /// A proposal core cannot apply draws nothing extra, and the review
    /// panel says why.
    #[test]
    fn a_proposal_core_cannot_apply_draws_nothing_and_the_panel_says_why() {
        let (ctx, mut app, _) = shop_app("preview-unavailable");
        drag_wall(&ctx, &mut app, "W-013", 1);
        // Break the resolved commands, as a proposal core cannot apply.
        if let Some((_, review)) = &mut app.pending {
            review.break_resolved_for_test();
        }
        app.previewed = None;
        let shapes = frame(&ctx, &mut app);
        assert!(app.plan.proposal.is_none());
        assert!(matches!(&app.previewed, Some((_, _, Some(_)))));
        assert!(!outlines(&shapes).iter().any(|(_, _, c)| *c == PROPOSED));
        // The panel's line is below the fold of the test window; read it from
        // the note it is made from.
        let why = app.previewed.as_ref().and_then(|(_, _, note)| note.clone());
        assert_eq!(
            why.as_deref(),
            Some("the proposal lists no resolved commands")
        );
    }
}
