//! The plan view shows an agent's pending proposals (T-321, spec 9.4, 8.3,
//! DEC-28).
//!
//! The selected proposal of the Agent proposals panel, else the newest, is
//! drawn on the plan: what it adds dashed, what it moves at both positions,
//! what it removes struck through. The overlay is derived from the
//! proposal's `diff` (8.3): the diff is applied to a copy of the committed
//! document and the plan is built from that copy as it is for the committed
//! one, then compared with it as T-245 does. The app computes no geometry
//! (P2).

use archviz_cli::host::PendingProposal;
use archviz_core::{Change, DiffEntry, Document, Uuid};
use serde_json::Value;

use crate::App;
use crate::preview::Proposed;
use crate::scene::Scene;

/// Which agent proposal the plan draws.
#[derive(Debug, Default)]
pub(crate) struct State {
    /// The proposals seen, oldest first; the last drawable one is the newest.
    seen: Vec<Uuid>,
    /// The one the user picked in the panel.
    selected: Option<Uuid>,
    /// The one drawn now, and the version it was worked out at, with why it
    /// is not drawn when it is not.
    built: Option<(Uuid, u64, Option<String>)>,
}

impl State {
    /// The user's pick in the panel.
    pub(crate) fn select(&mut self, id: Uuid) {
        self.selected = Some(id);
    }

    /// The proposal the plan shows now, if any.
    pub(crate) fn shown(&self) -> Option<Uuid> {
        self.built.as_ref().map(|(id, _, _)| *id)
    }

    /// Why the plan cannot show the proposal it is asked to, if so.
    pub(crate) fn note(&self) -> Option<&str> {
        self.built.as_ref().and_then(|(_, _, why)| why.as_deref())
    }

    /// Forgets what was drawn, so the next refresh draws it again.
    pub(crate) fn redraw(&mut self) {
        self.built = None;
    }

    /// The proposal to draw among `proposals`: the one picked if it is still
    /// there, else the newest seen. An export, a stale proposal and one that
    /// changes nothing are not drawn.
    pub(crate) fn choose(&mut self, proposals: &[PendingProposal]) -> Option<Uuid> {
        self.seen.retain(|id| proposals.iter().any(|p| p.id == *id));
        for p in proposals {
            if !self.seen.contains(&p.id) {
                self.seen.push(p.id);
            }
        }
        let drawable = |id: &Uuid| {
            proposals
                .iter()
                .any(|p| p.id == *id && !p.export && !p.stale && !p.diff.is_empty())
        };
        if self.selected.is_some_and(|id| !drawable(&id)) {
            self.selected = None;
        }
        self.selected
            .or_else(|| self.seen.iter().rev().find(|id| drawable(id)).copied())
    }
}

/// `document` with every entity of `diff` as the diff says it ends: added
/// or changed ones as `after`, removed ones gone.
pub(crate) fn patched(document: &Document, diff: &[DiffEntry]) -> Result<Document, String> {
    let mut root = serde_json::to_value(document).map_err(|e| e.to_string())?;
    let fields = root
        .as_object_mut()
        .ok_or_else(|| "the document is not an object".to_string())?;
    for entry in diff {
        match (entry.id, &entry.after) {
            (Some(id), after) => {
                let collection = fields
                    .get_mut(&entry.collection)
                    .and_then(Value::as_object_mut)
                    .ok_or_else(|| format!("the document has no {}", entry.collection))?;
                match (entry.change, after) {
                    (Change::Removed, _) | (_, None) => {
                        let _ = collection.remove(&id.to_string());
                    }
                    (_, Some(after)) => {
                        let _ = collection.insert(id.to_string(), after.clone());
                    }
                }
            }
            (None, Some(after)) => {
                let _ = fields.insert(entry.collection.clone(), after.clone());
            }
            (None, None) => {}
        }
    }
    serde_json::from_value(root).map_err(|e| e.to_string())
}

impl App {
    /// Gives the plan the agent proposal to draw, or takes it away when
    /// there is none. Worked out once per proposal and version.
    pub(crate) fn refresh_agent_overlay(&mut self) {
        let Some(session) = &self.session else {
            self.agent_overlay.redraw();
            self.plan.proposal = None;
            return;
        };
        let proposals = session.proposals();
        let Some(id) = self.agent_overlay.choose(&proposals) else {
            self.agent_overlay.redraw();
            self.plan.proposal = None;
            return;
        };
        let version = session.version();
        if self
            .agent_overlay
            .built
            .as_ref()
            .is_some_and(|(shown, v, _)| *shown == id && *v == version)
        {
            return;
        }
        self.build_scene();
        let diff = proposals
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.diff.clone());
        let made = match (&self.session, &self.scene, diff) {
            (Some(session), Some((_, Ok(before))), Some(diff)) => {
                patched(&session.document(), &diff)
                    .and_then(|after| Scene::build(&after))
                    .map(|after| Proposed::new(before, after.with_baseline(&session.baseline())))
            }
            (_, Some((_, Err(e))), _) => Err(e.clone()),
            _ => Err("the plan is not built".to_string()),
        };
        let note = made.as_ref().err().cloned();
        self.plan.proposal = made.ok().map(|p| Proposed { agent: true, ..p });
        self.agent_overlay.built = Some((id, version, note));
    }
}

#[cfg(test)]
mod tests {
    use crate::App;
    use crate::plan_view::tests::{outlines, same_box, strokes};
    use crate::plan_view::{GHOST, PROPOSED, faded};
    use crate::test_support::*;
    use archviz_cli::host::Attached;
    use archviz_core::{Document, Uuid};
    use eframe::egui::{Context, Pos2};
    use serde_json::{Value, json};

    fn call(app: &App, tool: &str, args: Value) -> Result<Value, archviz_cli::CliError> {
        let dir = app.session.as_ref().unwrap_or_else(|| panic!("open")).dir();
        Attached::open(dir)
            .unwrap_or_else(|e| panic!("{e:?}"))
            .call(tool, &args)
    }

    /// Proposes one command through the tools, as an agent does; the
    /// proposal's id and the first line of its echo.
    fn propose(app: &App, n: u32, kind: &str, args: Value) -> (String, String) {
        let command = json!({
            "id": format!("00000000-0000-4000-8000-0000000000{n:02x}"),
            "idempotency_key": format!("00000000-0000-4000-9000-0000000000{n:02x}"),
            "kind": kind,
            "args": args,
        });
        let p = call(app, "propose_edit", json!({"commands": [command]}))
            .unwrap_or_else(|e| panic!("{e:?}"));
        let id = p["proposal_id"].as_str().unwrap_or_else(|| panic!("{p}"));
        let echo = p["echo"][0]["untrusted"].as_str().unwrap_or_default();
        (id.to_string(), echo.to_string())
    }

    fn move_wall(app: &App, doc: &Document, label: &str, n: u32) -> (String, String) {
        let wall = wall_id(doc, label);
        let args = json!({
            "wall": wall,
            "reference": {"kind": "wall_center", "wall": wall},
            "motion": {"kind": "delta", "delta": "1 ft"},
            "edit": null,
            "absorb": [],
        });
        propose(app, n, "move_wall", args)
    }

    fn delete_wall(app: &App, doc: &Document, label: &str, n: u32) -> (String, String) {
        let args = json!({"entities": [wall_id(doc, label)]});
        propose(app, n, "delete_entity", args)
    }

    /// A wall between two nodes committed for it, `feet` apart up the Y
    /// axis from the first.
    fn create_wall(ctx: &Context, app: &mut App, from: i64, to: i64, n: u32) -> (String, String) {
        let before = doc_of(app);
        let _ = commit_node(ctx, app, from);
        let _ = commit_node(ctx, app, to);
        let doc = doc_of(app);
        let fresh: Vec<Uuid> = doc
            .nodes
            .keys()
            .filter(|id| !before.nodes.contains_key(id))
            .copied()
            .collect();
        let at = |feet: i64| {
            fresh
                .iter()
                .find(|id| doc.nodes[id].y.nanometers() == feet * 12 * 25_400_000)
                .copied()
                .unwrap_or_else(|| panic!("the node at {feet} ft"))
        };
        let storey = *doc
            .storeys
            .keys()
            .next()
            .unwrap_or_else(|| panic!("a storey"));
        let args = json!({
            "storey": storey,
            "node_a": at(from),
            "node_b": at(to),
            "direction": "pos_y",
            "function": "new",
        });
        propose(app, n, "create_wall", args)
    }

    fn frame(ctx: &Context, app: &mut App) -> Vec<eframe::egui::epaint::ClippedShape> {
        shapes_after(ctx, app, Pos2::new(5.0, 5.0), Vec::new())
    }

    fn on_screen(app: &App, footprint: &[(i64, i64)]) -> Vec<Pos2> {
        footprint
            .iter()
            .map(|p| app.plan.screen_of(*p).unwrap_or_else(|| panic!("off")))
            .collect()
    }

    fn inside(p: Pos2, corners: &[Pos2]) -> bool {
        let lo = corners
            .iter()
            .fold(Pos2::new(f32::MAX, f32::MAX), |a, b| a.min(*b));
        let hi = corners
            .iter()
            .fold(Pos2::new(f32::MIN, f32::MIN), |a, b| a.max(*b));
        p.x >= lo.x - 1.0 && p.x <= hi.x + 1.0 && p.y >= lo.y - 1.0 && p.y <= hi.y + 1.0
    }

    fn long(a: &[[Pos2; 2]]) -> Vec<[Pos2; 2]> {
        a.iter()
            .filter(|[p, q]| p.distance(*q) > 6.5)
            .copied()
            .collect()
    }

    fn short(a: &[[Pos2; 2]]) -> Vec<[Pos2; 2]> {
        a.iter()
            .filter(|[p, q]| p.distance(*q) <= 6.5)
            .copied()
            .collect()
    }

    /// T-321 done when: a pending create is drawn dashed in the Proposed
    /// style, and not as a solid outline.
    #[test]
    fn a_pending_create_is_drawn_dashed_in_the_proposed_style() {
        let (ctx, mut app, _) = shop_app("overlay-create");
        let (id, _) = create_wall(&ctx, &mut app, 3, 7, 1);
        let shapes = frame(&ctx, &mut app);
        let proposal = app
            .plan
            .proposal
            .as_ref()
            .unwrap_or_else(|| panic!("no overlay for {id}"));
        let added: Vec<_> = proposal
            .after
            .walls
            .iter()
            .filter(|w| proposal.added.contains(&w.id))
            .collect();
        assert_eq!(added.len(), 1, "the created wall");
        let corners = on_screen(&app, &added[0].footprint);
        let dashes: Vec<_> = short(&strokes(&shapes, PROPOSED))
            .into_iter()
            .filter(|[a, b]| inside(*a, &corners) && inside(*b, &corners))
            .collect();
        assert!(dashes.len() >= 4, "{dashes:?}");
        assert!(
            !outlines(&shapes)
                .iter()
                .any(|(p, _, c)| *c == PROPOSED && same_box(p, &corners)),
            "the new wall is not a solid outline"
        );
    }

    /// T-321 done when: a pending move shows the element at both positions.
    #[test]
    fn a_pending_move_is_drawn_at_both_positions() {
        let (ctx, mut app, doc) = shop_app("overlay-move");
        let old = wall_shape(&app, "W-013").footprint;
        let (id, _) = move_wall(&app, &doc, "W-013", 2);
        let shapes = frame(&ctx, &mut app);
        let proposal = app
            .plan
            .proposal
            .as_ref()
            .unwrap_or_else(|| panic!("no overlay for {id}"));
        let new = proposal
            .after
            .walls
            .iter()
            .find(|w| w.label == "W-013")
            .map(|w| w.footprint.clone())
            .unwrap_or_else(|| panic!("W-013"));
        assert_ne!(new, old);
        let (old, new) = (on_screen(&app, &old), on_screen(&app, &new));
        let all = outlines(&shapes);
        let at = |points: &[Pos2], color| {
            all.iter()
                .any(|(p, _, c)| same_box(p, points) && *c == color)
        };
        assert!(at(&new, PROPOSED), "the new position is proposed");
        assert!(at(&old, faded()), "the old position is faded");
    }

    /// T-321 done when: a pending removal is drawn dashed with a line struck
    /// through it, and not as a solid outline.
    #[test]
    fn a_pending_removal_is_struck_through() {
        let (ctx, mut app, doc) = shop_app("overlay-remove");
        let wall = wall_shape(&app, "W-011");
        let before = frame(&ctx, &mut app);
        assert!(strokes(&before, GHOST).is_empty());
        let (id, _) = delete_wall(&app, &doc, "W-011", 3);
        let shapes = frame(&ctx, &mut app);
        assert!(app.plan.proposal.is_some(), "no overlay for {id}");
        let corners = on_screen(&app, &wall.footprint);
        let ghost = strokes(&shapes, GHOST);
        assert!(short(&ghost).len() >= 4, "dashes: {ghost:?}");
        let strike = long(&ghost);
        assert_eq!(strike.len(), 1, "one line struck through it: {strike:?}");
        assert!(inside(strike[0][0], &corners) && inside(strike[0][1], &corners));
        assert!(
            !outlines(&shapes)
                .iter()
                .any(|(p, _, _)| same_box(p, &corners)),
            "the removed wall is still drawn solid"
        );
    }

    /// T-321 done when: a discarded or committed proposal leaves no overlay.
    #[test]
    fn a_discarded_or_committed_proposal_leaves_no_overlay() {
        let (ctx, mut app, doc) = shop_app("overlay-gone");
        let plain = frame(&ctx, &mut app);
        let (_, _) = delete_wall(&app, &doc, "W-011", 4);
        let _ = frame(&ctx, &mut app);
        assert!(app.plan.proposal.is_some());
        assert!(!click_on(&ctx, &mut app, "Discard"));
        let after = frame(&ctx, &mut app);
        assert!(app.plan.proposal.is_none(), "discarded");
        assert!(strokes(&after, GHOST).is_empty());
        assert_eq!(strokes(&after, PROPOSED), strokes(&plain, PROPOSED));

        let (id, _) = delete_wall(&app, &doc, "W-011", 5);
        let _ = frame(&ctx, &mut app);
        assert!(app.plan.proposal.is_some());
        assert!(!click_on(&ctx, &mut app, "Confirm"));
        let out = call(&app, "commit_proposal", json!({"proposal_id": id}))
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(out["status"], "committed", "{out}");
        let after = frame(&ctx, &mut app);
        assert!(app.plan.proposal.is_none(), "committed");
        assert!(strokes(&after, GHOST).is_empty());
        assert!(strokes(&after, PROPOSED).is_empty());
    }

    /// T-321 done when: the newest proposal is drawn, and selecting another
    /// in the panel draws that one instead.
    #[test]
    fn selecting_a_proposal_in_the_panel_selects_it_in_the_view() {
        let (ctx, mut app, doc) = shop_app("overlay-select");
        let (_, moved) = move_wall(&app, &doc, "W-013", 6);
        let _ = frame(&ctx, &mut app);
        let (_, deleted) = delete_wall(&app, &doc, "W-011", 7);
        // The bar shows one; the list of all is in the Assistant tab.
        app.panel.tab = crate::statechart::Tab::Assistant;
        let shapes = frame(&ctx, &mut app);
        assert!(!strokes(&shapes, GHOST).is_empty(), "the newest is drawn");
        assert!(!click_on(&ctx, &mut app, &moved));
        let shapes = frame(&ctx, &mut app);
        assert!(strokes(&shapes, GHOST).is_empty(), "the removal is not");
        assert!(
            outlines(&shapes).iter().any(|(_, _, c)| *c == PROPOSED),
            "the move is"
        );
        assert!(!click_on(&ctx, &mut app, &deleted));
        let shapes = frame(&ctx, &mut app);
        assert!(!strokes(&shapes, GHOST).is_empty(), "back to the removal");
    }

    /// T-321: the overlay's document is the proposal's diff applied to the
    /// committed document: committing the proposal gives the same document.
    #[test]
    fn the_overlay_document_is_the_diff_applied() {
        let (ctx, mut app, doc) = shop_app("overlay-diff");
        let (id, _) = move_wall(&app, &doc, "W-013", 8);
        let diff = {
            let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
            let all = session.proposals();
            assert_eq!(all.len(), 1);
            all[0].diff.clone()
        };
        assert!(!diff.is_empty());
        let patched = super::patched(&doc, &diff).unwrap_or_else(|e| panic!("{e}"));
        assert_ne!(patched, doc);
        assert!(!click_on(&ctx, &mut app, "Confirm"));
        let out = call(&app, "commit_proposal", json!({"proposal_id": id}))
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(out["status"], "committed", "{out}");
        assert_eq!(patched, doc_of(&app));
    }

    #[test]
    fn nothing_is_chosen_without_a_proposal() {
        let mut state = super::State::default();
        assert_eq!(state.choose(&[]), None);
        assert_eq!(state.shown(), None);
    }

    /// A stale proposal is not drawn: its diff is of an older version.
    #[test]
    fn a_stale_proposal_is_not_drawn() {
        let (ctx, mut app, doc) = shop_app("overlay-stale");
        let _ = delete_wall(&app, &doc, "W-011", 9);
        let _ = frame(&ctx, &mut app);
        assert!(app.plan.proposal.is_some());
        let _ = commit_node(&ctx, &mut app, 40);
        let shapes = frame(&ctx, &mut app);
        assert!(app.plan.proposal.is_none(), "stale");
        assert!(strokes(&shapes, GHOST).is_empty());
    }
}
