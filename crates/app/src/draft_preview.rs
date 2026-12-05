//! The opening being edited, drawn on the plan before it is proposed
//! (T-252, Q-101 (6), Q-104, spec 3.1, 8.3, P2).
//!
//! The commands the form would send are proposed through the command API,
//! which stores nothing, and drawn as a pending proposal is (T-245): core's
//! apply on a copy of the document. The app computes no geometry.

use archviz_core::{Action, Command, Uuid, format_length};

use crate::App;
use crate::dimension::parse_signed;
use crate::opening;
use crate::preview::{self, Proposed};
use crate::scene::Entity;

/// What the preview is made from.
#[derive(Debug, Clone, PartialEq)]
struct Source {
    version: u64,
    /// The commands the form would send, or why it cannot send them.
    actions: Result<Vec<Action>, String>,
    /// The selected opening they edit, drawn as proposed even when its
    /// rectangle does not change.
    edited: Option<Uuid>,
    /// Between two clicks, the width to draw.
    width: Option<String>,
}

/// The preview last made, and why there is none when there is none.
pub(crate) struct DraftPreview {
    from: Source,
    why: Option<String>,
}

impl DraftPreview {
    /// The panel's line when the plan cannot show the opening.
    pub(crate) fn note(&self) -> Option<String> {
        self.why
            .as_ref()
            .map(|why| format!("The plan cannot show this opening: {why}."))
    }
}

impl App {
    pub(crate) fn preview_note(&self) -> Option<String> {
        self.draft_preview.as_ref().and_then(DraftPreview::note)
    }

    /// What to preview now: the opening being placed (to the pointer between
    /// its clicks), else the selected opening whose boxes hold a change.
    /// Nothing while a proposal waits: the plan draws that.
    fn draft_source(&self) -> Option<Source> {
        let session = self.session.as_ref()?;
        let edits =
            self.opening.is_some() || matches!(self.plan.selected, Some(Entity::Opening(_)));
        if self.pending.is_some() || !edits {
            return None;
        }
        let doc = session.document();
        let unit = doc.project.default_unit;
        let version = session.version();
        if let Some(draft) = &self.opening {
            let mut shown = draft.clone();
            let mut width = None;
            if let (None, Some(hover), Some((_, Ok(scene)))) =
                (draft.second(), self.plan.opening_hover, &self.scene)
                && hover.host == draft.site.host
                && hover.at != draft.site.at
            {
                shown.set_second(&doc, scene, hover.at);
                width = Some(shown.width.clone());
            }
            return Some(Source {
                version,
                actions: shown.action(unit).map(|a| vec![a]),
                edited: None,
                width,
            });
        }
        let Some(Entity::Opening(id)) = self.plan.selected else {
            return None;
        };
        let o = doc.openings.get(&id)?;
        let changes = || -> Result<Vec<Action>, String> {
            let mut actions = Vec::new();
            if let Some((_, text)) = self.opening_edit.as_ref().filter(|(e, _)| *e == id)
                && *text != format_length(o.offset.value)
            {
                let typed = parse_signed(text, unit).map_err(|e| format!("offset: {e}"))?;
                if typed != o.offset.value {
                    actions.push(opening::retype_action(&doc, id, typed)?);
                }
            }
            if let Some((_, sizes)) = self.opening_sizes.as_ref().filter(|(e, _)| *e == id) {
                actions.extend(opening::resize_action(id, sizes, unit)?);
            }
            Ok(actions)
        };
        let actions = changes();
        if actions.as_ref().is_ok_and(Vec::is_empty) {
            return None;
        }
        Some(Source {
            version,
            actions,
            edited: Some(id),
            width: None,
        })
    }

    fn make_preview(&self, from: &Source) -> Result<Proposed, String> {
        let (Some(session), Some((_, Ok(before)))) = (&self.session, &self.scene) else {
            return Err("the plan is not built".to_string());
        };
        let commands = from
            .actions
            .clone()?
            .into_iter()
            .map(|action| {
                let (id, idempotency_key) = session.ids();
                Command {
                    id,
                    idempotency_key,
                    action,
                }
            })
            .collect();
        let doc = session.document();
        let readable = |e: String| crate::deletion::readable(&doc, &e);
        let pending = session.propose_commands(commands).map_err(readable)?;
        if pending.result["resolved"]["commands"]
            .as_array()
            .is_some_and(Vec::is_empty)
        {
            return Err("the change is blocked or ambiguous; Propose shows why".to_string());
        }
        let mut made =
            preview::build(&doc, &session.baseline(), before, &pending).map_err(readable)?;
        if let Some(id) = from.edited {
            let _ = made.changed.insert(id);
        }
        Ok(made)
    }

    /// Gives the plan the preview of the opening being edited, or takes it
    /// away; made again only when what it is made from changes. True if it
    /// did.
    pub(crate) fn refresh_draft_preview(&mut self) -> bool {
        let source = self.draft_source();
        if source.as_ref() == self.draft_preview.as_ref().map(|d| &d.from) {
            return false;
        }
        let made = source.as_ref().map(|from| self.make_preview(from));
        self.plan.draft = None;
        self.plan.draft_width = None;
        self.draft_preview = source.zip(made).map(|(from, made)| {
            let why = match made {
                Ok(proposed) => {
                    self.plan.draft = Some(proposed);
                    self.plan.draft_width.clone_from(&from.width);
                    None
                }
                Err(why) => Some(why),
            };
            DraftPreview { from, why }
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::App;
    use crate::opening;
    use crate::plan_view::PROPOSED;
    use crate::plan_view::tests::{outlines, same_box};
    use crate::preview::corners;
    use crate::scene::{self, Entity, OpeningShape, Scene, WallShape};
    use crate::session::Session;
    use crate::test_support::*;
    use archviz_core::{
        Action, Axis, Function, Length, OpeningEdge, OpeningKind, ProjectUnit, Source,
        format_length, opening_size, to_canonical_json,
    };
    use eframe::egui::{self, Context, Pos2};

    const FT: i64 = 12 * INCH;

    /// A shop without openings with the Opening tool on, its longest wall
    /// that is staying, and two points along it on whole feet.
    struct Setup {
        ctx: Context,
        app: App,
        host: WallShape,
        a: i64,
        b: i64,
    }

    fn span(wall: &WallShape) -> (i64, i64) {
        let axis = scene::along(wall.direction);
        let on = wall
            .footprint
            .iter()
            .map(|p| if axis == Axis::X { p.0 } else { p.1 });
        (
            on.clone().min().unwrap_or_else(|| panic!("footprint")),
            on.max().unwrap_or_else(|| panic!("footprint")),
        )
    }

    fn setup(tag: &str) -> Setup {
        let (dir, _) = crate::scene::tests::shop_with(tag, |l| !l.contains("\"create_opening\""));
        let ctx = context();
        let mut app = App::new();
        app.opened(Session::open(&dir, Box::new(|| {})));
        let _ = texts(&ctx, &mut app);
        click_on(&ctx, &mut app, "Opening tool");
        let host = scene_of(&app)
            .walls
            .iter()
            .filter(|w| w.function != Function::Demolished)
            .max_by_key(|w| (span(w).1 - span(w).0, w.label.clone()))
            .cloned()
            .unwrap_or_else(|| panic!("a wall"));
        let (lo, hi) = span(&host);
        let foot = |v: i64| v.div_euclid(FT) * FT;
        let (a, b) = (foot(lo) + 3 * FT, foot(lo) + 7 * FT);
        assert!(b < hi - FT, "the wall is long enough");
        Setup {
            ctx,
            app,
            host,
            a,
            b,
        }
    }

    /// The world point on `wall`'s middle line at `at` along it.
    fn on_wall(wall: &WallShape, at: i64) -> (i64, i64) {
        let mid = wall.left / 2 + wall.right / 2;
        match scene::along(wall.direction) {
            Axis::X => (at, mid),
            Axis::Y => (mid, at),
        }
    }

    fn screen(app: &App, world: (i64, i64)) -> Pos2 {
        app.plan
            .screen_of(world)
            .unwrap_or_else(|| panic!("no view"))
    }

    /// Clicks the plan on `wall` at `at` along it.
    fn click_wall(ctx: &Context, app: &mut App, wall: &WallShape, at: i64) {
        let p = screen(app, on_wall(wall, at));
        click_at(ctx, app, p);
    }

    /// Frames with the pointer at `pointer` and nothing pressed.
    fn hover(ctx: &Context, app: &mut App, pointer: Pos2) -> Vec<egui::epaint::ClippedShape> {
        shapes_after(ctx, app, pointer, Vec::new())
    }

    /// Frames with the pointer off the plan.
    fn away(ctx: &Context, app: &mut App) -> Vec<egui::epaint::ClippedShape> {
        hover(ctx, app, Pos2::new(5.0, 5.0))
    }

    fn unit(app: &App) -> ProjectUnit {
        doc_of(app).project.default_unit
    }

    fn action(app: &App) -> Action {
        app.opening
            .as_ref()
            .unwrap_or_else(|| panic!("no draft: {}", app.message))
            .action(unit(app))
            .unwrap_or_else(|e| panic!("{e}"))
    }

    fn draft(app: &mut App) -> &mut opening::Draft {
        app.opening
            .as_mut()
            .unwrap_or_else(|| panic!("no draft: {}", app.message))
    }

    fn drafted(app: &App) -> &opening::Draft {
        app.opening
            .as_ref()
            .unwrap_or_else(|| panic!("no draft: {}", app.message))
    }

    /// An opening's geometry, without its id.
    type Geometry = (archviz_core::Uuid, i64, i64, (i64, i64), (i64, i64));

    fn shape(o: &OpeningShape) -> Geometry {
        (o.host, o.start, o.end, o.rect.0, o.rect.1)
    }

    fn openings(scene: &Scene) -> Vec<Geometry> {
        let mut all: Vec<_> = scene.openings.iter().map(shape).collect();
        all.sort();
        all
    }

    /// The openings the plan's draft preview adds or changes.
    fn previewed(app: &App) -> Vec<OpeningShape> {
        let Some(p) = &app.plan.draft else {
            return Vec::new();
        };
        p.after
            .openings
            .iter()
            .filter(|o| p.added.contains(&o.id) || p.changed.contains(&o.id))
            .cloned()
            .collect()
    }

    /// The one previewed opening, checked to be drawn in the proposed color.
    fn drawn_preview(ctx: &Context, app: &mut App) -> OpeningShape {
        let shapes = away(ctx, app);
        let all = previewed(app);
        assert_eq!(all.len(), 1, "{:?} {}", all, app.message);
        let o = all[0].clone();
        assert_proposed(app, &shapes, &o);
        o
    }

    fn assert_proposed(app: &App, shapes: &[egui::epaint::ClippedShape], o: &OpeningShape) {
        let points: Vec<Pos2> = corners(&o.rect).iter().map(|p| screen(app, *p)).collect();
        assert!(
            outlines(shapes)
                .iter()
                .any(|(p, _, c)| *c == PROPOSED && same_box(p, &points)),
            "the preview is not drawn in the proposed color"
        );
    }

    fn propose_and_confirm(ctx: &Context, app: &mut App) {
        click_on(ctx, app, "Propose");
        let review = review_of(app);
        assert!(review.blocked.is_empty(), "{:?}", review.blocked);
        confirm_offscreen(app);
        let _ = away(ctx, app);
    }

    /// T-252 Done when: two clicks in either order give the same
    /// CreateOpening, with its edges at the two snapped points.
    #[test]
    fn two_clicks_in_either_order_give_the_same_opening_between_them() {
        let mut got = Vec::new();
        for reversed in [false, true] {
            let mut s = setup(&format!("t252-order-{reversed}"));
            let (first, second) = if reversed { (s.b, s.a) } else { (s.a, s.b) };
            click_wall(&s.ctx, &mut s.app, &s.host, first);
            assert_eq!(drafted(&s.app).second(), None);
            click_wall(&s.ctx, &mut s.app, &s.host, second);
            assert_eq!(drafted(&s.app).second(), Some(second), "{}", s.app.message);
            assert_eq!(
                draft(&mut s.app).width,
                format_length(Length::from_nanometers(s.b - s.a))
            );
            let made = action(&s.app);
            let Action::CreateOpening(c) = &made else {
                panic!("{made:?}");
            };
            assert_eq!(c.width.as_ref().map(|w| w.source), Some(Source::UserStated));
            got.push(made);
            propose_and_confirm(&s.ctx, &mut s.app);
            let all = openings(scene_of(&s.app));
            assert_eq!(all.len(), 1, "{}", s.app.message);
            assert_eq!((all[0].0, all[0].1, all[0].2), (s.host.id, s.a, s.b));
        }
        assert_eq!(got[0], got[1]);
    }

    /// Between the clicks the plan shows the opening from the first side to
    /// the pointer, with its width; nothing is committed.
    #[test]
    fn between_the_clicks_the_plan_shows_the_opening_to_the_pointer() {
        let mut s = setup("t252-rubber");
        let before = to_canonical_json(&doc_of(&s.app)).unwrap_or_default();
        click_wall(&s.ctx, &mut s.app, &s.host, s.b);
        for to in [s.b - FT, s.a] {
            let pointer = screen(&s.app, on_wall(&s.host, to));
            let shapes = hover(&s.ctx, &mut s.app, pointer);
            let all = previewed(&s.app);
            assert_eq!(all.len(), 1, "{}", s.app.message);
            assert_eq!((all[0].start, all[0].end), (s.b.min(to), s.b.max(to)));
            assert_proposed(&s.app, &shapes, &all[0]);
            let width = format_length(Length::from_nanometers((s.b - to).abs()));
            let mut all_texts = Vec::new();
            shapes
                .iter()
                .for_each(|c| collect(&c.shape, &mut all_texts));
            assert!(
                all_texts.iter().any(|(t, _)| *t == width),
                "{width}: {all_texts:?}"
            );
        }
        // Off the plan, the one-click draft: the catalog width.
        let o = drawn_preview(&s.ctx, &mut s.app);
        assert_eq!(
            o.end - o.start,
            opening_size(OpeningKind::Door).width.nanometers()
        );
        assert_eq!(
            to_canonical_json(&doc_of(&s.app)).unwrap_or_default(),
            before
        );
    }

    /// The width from two clicks can be retyped, keeping the first side,
    /// whichever way the second lay.
    #[test]
    fn a_retyped_width_keeps_the_first_side() {
        for reversed in [false, true] {
            let mut s = setup(&format!("t252-keep-{reversed}"));
            let (first, second) = if reversed { (s.b, s.a) } else { (s.a, s.b) };
            click_wall(&s.ctx, &mut s.app, &s.host, first);
            click_wall(&s.ctx, &mut s.app, &s.host, second);
            for anchor in [None, Some(OpeningEdge::Center), Some(OpeningEdge::End)] {
                if let Some(anchor) = anchor {
                    draft(&mut s.app).set_anchor(anchor);
                }
                for width in [2 * FT, 3 * FT] {
                    draft(&mut s.app).width = format_length(Length::from_nanometers(width));
                    let o = drawn_preview(&s.ctx, &mut s.app);
                    let want = if reversed {
                        (first - width, first)
                    } else {
                        (first, first + width)
                    };
                    assert_eq!((o.start, o.end), want, "{anchor:?} {width}");
                }
            }
            // A blank width is the catalog's, still from the first side.
            draft(&mut s.app).width.clear();
            let o = drawn_preview(&s.ctx, &mut s.app);
            assert_eq!(if reversed { o.end } else { o.start }, first);
        }
    }

    /// T-252 Done when: one click followed by Propose gives the same command
    /// as before: the draft of that one site, sizes left to the catalog.
    #[test]
    fn one_click_gives_the_command_it_gave_before() {
        let mut s = setup("t252-one");
        click_wall(&s.ctx, &mut s.app, &s.host, s.a);
        let doc = doc_of(&s.app);
        let site = opening::site(scene_of(&s.app), on_wall(&s.host, s.a), 1000, INCH / 16)
            .unwrap_or_else(|| panic!("a site"));
        assert_eq!(site.at, s.a);
        let want = opening::Draft::new(OpeningKind::Door, &doc, scene_of(&s.app), site)
            .unwrap_or_else(|| panic!("a draft"))
            .action(unit(&s.app));
        assert_eq!(Ok(action(&s.app)), want);
        let Action::CreateOpening(c) = action(&s.app) else {
            panic!("an opening");
        };
        assert_eq!((c.width, c.height, c.sill), (None, None, None));
        propose_and_confirm(&s.ctx, &mut s.app);
        let made = doc_of(&s.app);
        let o = made
            .openings
            .values()
            .next()
            .unwrap_or_else(|| panic!("{}", s.app.message));
        assert_eq!(o.width.source, Source::Proposed);
    }

    /// While the second side is awaited, another wall starts again there, as
    /// does a third click; the same point again is refused; a reference on
    /// the host is a side, and re-picks only afterwards.
    #[test]
    fn other_walls_and_third_clicks_start_again() {
        let mut s = setup("t252-again");
        let other = scene_of(&s.app)
            .walls
            .iter()
            .filter(|w| w.across != s.host.across && w.function != Function::Demolished)
            .max_by_key(|w| (span(w).1 - span(w).0, w.label.clone()))
            .cloned()
            .unwrap_or_else(|| panic!("a crossing wall"));
        let (lo, hi) = span(&other);
        let there = (lo / 2 + hi / 2).div_euclid(FT) * FT;

        click_wall(&s.ctx, &mut s.app, &s.host, s.a);
        click_wall(&s.ctx, &mut s.app, &s.host, s.a);
        assert_eq!(drafted(&s.app).second(), None);
        assert!(s.app.message.contains("other side"), "{}", s.app.message);

        click_wall(&s.ctx, &mut s.app, &other, there);
        assert_eq!(drafted(&s.app).site.host, other.id, "{}", s.app.message);
        assert_eq!(drafted(&s.app).second(), None);

        click_wall(&s.ctx, &mut s.app, &s.host, s.a);
        click_wall(&s.ctx, &mut s.app, &s.host, s.b);
        assert!(drafted(&s.app).second().is_some());
        let third = s.b - FT;
        click_wall(&s.ctx, &mut s.app, &s.host, third);
        assert_eq!(drafted(&s.app).site.at, third, "{}", s.app.message);
        assert_eq!(drafted(&s.app).second(), None);
        assert_eq!(draft(&mut s.app).width, "", "the clicked width goes");

        // A reference on the host is the second side while one is awaited.
        let (host_lo, host_hi) = span(&s.host);
        let face = scene_of(&s.app)
            .walls
            .iter()
            .filter(|w| w.across == scene::along(s.host.direction))
            .flat_map(|w| [w.left, w.right])
            .find(|c| *c > host_lo && *c < host_hi && (*c - third).abs() > FT)
            .unwrap_or_else(|| panic!("a face on the host"));
        let reference = drafted(&s.app).reference.clone();
        click_wall(&s.ctx, &mut s.app, &s.host, face);
        assert_eq!(drafted(&s.app).second(), Some(face), "{}", s.app.message);
        // Afterwards a click on a reference re-picks it, keeping both sides.
        let sides = (drafted(&s.app).site.at, drafted(&s.app).second());
        let again = drafted(&s.app).reference.clone();
        click_wall(&s.ctx, &mut s.app, &s.host, face);
        assert_eq!((drafted(&s.app).site.at, drafted(&s.app).second()), sides);
        assert_ne!(drafted(&s.app).reference, again, "{reference:?}");
    }

    /// A reference chosen before the second click is kept by it.
    #[test]
    fn a_reference_chosen_between_the_clicks_is_kept() {
        let mut s = setup("t252-chosen");
        click_wall(&s.ctx, &mut s.app, &s.host, s.a);
        let datum = *doc_of(&s.app)
            .datums
            .keys()
            .next()
            .unwrap_or_else(|| panic!("a datum"));
        let picked = crate::dimension::Picked {
            reference: archviz_core::Reference::Datum { datum },
            axis: None,
            name: "the datum".to_string(),
        };
        s.app.opening_reference(picked.clone());
        assert_eq!(drafted(&s.app).reference, picked, "{}", s.app.message);
        click_wall(&s.ctx, &mut s.app, &s.host, s.b);
        assert_eq!(drafted(&s.app).reference, picked);
        let o = drawn_preview(&s.ctx, &mut s.app);
        assert_eq!((o.start, o.end), (s.a, s.b));
    }

    /// T-252 Done when: the preview equals, in geometry, the plan after
    /// Confirm for a new opening, a retyped offset and a resize.
    #[test]
    fn the_preview_equals_the_plan_after_confirming() {
        let mut s = setup("t252-equals");
        click_wall(&s.ctx, &mut s.app, &s.host, s.a);
        click_wall(&s.ctx, &mut s.app, &s.host, s.b);
        let _ = drawn_preview(&s.ctx, &mut s.app);
        let want = s.app.plan.draft.as_ref().map(|p| p.after.clone());
        let want = want.unwrap_or_else(|| panic!("no preview"));
        propose_and_confirm(&s.ctx, &mut s.app);
        assert!(s.app.plan.draft.is_none(), "the draft is gone");
        assert_eq!(openings(scene_of(&s.app)), openings(&want));
        assert_eq!(scene_of(&s.app).walls, want.walls);

        let id = *doc_of(&s.app)
            .openings
            .keys()
            .next()
            .unwrap_or_else(|| panic!("an opening"));
        s.app.leave_opening();
        s.app.plan.selected = Some(Entity::Opening(id));
        let _ = away(&s.ctx, &mut s.app);
        assert!(s.app.plan.draft.is_none(), "nothing typed, nothing drawn");

        // A retyped offset, then each size.
        let offset = doc_of(&s.app).openings[&id].offset.value.nanometers();
        if let Some((_, text)) = &mut s.app.opening_edit {
            *text = format_length(Length::from_nanometers(offset + FT));
        }
        let before = openings(scene_of(&s.app));
        let moved = drawn_preview(&s.ctx, &mut s.app);
        assert_ne!(vec![shape(&moved)], before);
        let want = openings(
            &s.app
                .plan
                .draft
                .as_ref()
                .map_or_else(Scene::default, |p| p.after.clone()),
        );
        click_on(&s.ctx, &mut s.app, "Move");
        confirm_offscreen(&mut s.app);
        let _ = away(&s.ctx, &mut s.app);
        assert_eq!(openings(scene_of(&s.app)), want, "{}", s.app.message);
        assert!(s.app.plan.draft.is_none(), "the box follows the opening");

        if let Some((_, sizes)) = &mut s.app.opening_sizes {
            sizes[0] = "2'".to_string();
        }
        let resized = drawn_preview(&s.ctx, &mut s.app);
        assert_eq!(resized.end - resized.start, 2 * FT);
        let want = openings(
            &s.app
                .plan
                .draft
                .as_ref()
                .map_or_else(Scene::default, |p| p.after.clone()),
        );
        click_on(&s.ctx, &mut s.app, "Resize");
        confirm_offscreen(&mut s.app);
        let _ = away(&s.ctx, &mut s.app);
        assert_eq!(openings(scene_of(&s.app)), want, "{}", s.app.message);
        assert!(s.app.plan.draft.is_none());

        // Undo puts the opening back; the boxes follow and draw nothing.
        click_on(&s.ctx, &mut s.app, "Undo");
        click_on(&s.ctx, &mut s.app, "Undo");
        let _ = away(&s.ctx, &mut s.app);
        assert!(s.app.plan.draft.is_none(), "{:?}", s.app.opening_edit);
    }

    /// T-252 Done when: changing each field changes the drawn preview, for
    /// every field the plan can show; height, sill, kind and reference leave
    /// the rectangle where it is, still drawn (Q-104 (2)).
    #[test]
    fn each_field_with_plan_geometry_changes_the_preview() {
        let mut s = setup("t252-fields");
        click_wall(&s.ctx, &mut s.app, &s.host, s.b);
        let mut last = drawn_preview(&s.ctx, &mut s.app);
        let mut changes = |s: &mut Setup, what: &str, differs: bool| {
            let now = drawn_preview(&s.ctx, &mut s.app);
            assert_eq!(shape(&now) != shape(&last), differs, "{what}: {now:?}");
            last = now;
        };

        let datum = *doc_of(&s.app)
            .datums
            .keys()
            .next()
            .unwrap_or_else(|| panic!("a datum"));
        let other = match drafted(&s.app).anchor {
            OpeningEdge::Start => OpeningEdge::End,
            _ => OpeningEdge::Start,
        };
        draft(&mut s.app).set_anchor(other);
        changes(&mut s, "anchor", true);
        let offset = opening::offset(&drafted(&s.app).site, drafted(&s.app).reference_at)
            .unwrap_or_else(|| panic!("an offset"));
        draft(&mut s.app).offset = format_length(Length::from_nanometers(offset.nanometers() + FT));
        changes(&mut s, "offset", true);
        draft(&mut s.app).width = "2'".to_string();
        changes(&mut s, "width", true);
        draft(&mut s.app).height = "5'".to_string();
        changes(&mut s, "height", false);
        click_on(&s.ctx, &mut s.app, "Window");
        changes(&mut s, "kind", false);
        draft(&mut s.app).sill = "1'".to_string();
        changes(&mut s, "sill", false);
        s.app.opening_reference(crate::dimension::Picked {
            reference: archviz_core::Reference::Datum { datum },
            axis: None,
            name: "the datum".to_string(),
        });
        // Re-picking rewrites the offset from the click, undoing the typed one.
        changes(&mut s, "reference after a typed offset", true);
        let wall = scene_of(&s.app)
            .walls
            .iter()
            .find(|w| w.across == scene::along(s.host.direction))
            .map(|w| crate::dimension::Picked {
                reference: archviz_core::Reference::WallCenter { wall: w.id },
                axis: Some(scene::along(s.host.direction)),
                name: "a wall".to_string(),
            })
            .unwrap_or_else(|| panic!("a crossing wall"));
        s.app.opening_reference(wall);
        changes(&mut s, "reference", false);
    }

    /// While the fields do not parse, or core cannot apply them, nothing is
    /// previewed and the panel says why.
    #[test]
    fn fields_that_do_not_parse_remove_the_preview_and_say_why() {
        let said = |ctx: &Context, app: &mut App| {
            texts(ctx, app)
                .into_iter()
                .any(|(t, _)| t.starts_with("The plan cannot show this opening: "))
        };
        let mut s = setup("t252-bad");
        click_wall(&s.ctx, &mut s.app, &s.host, s.a);
        assert!(!said(&s.ctx, &mut s.app));
        for bad in ["x", "1/32\""] {
            draft(&mut s.app).width = "2'".to_string();
            let _ = drawn_preview(&s.ctx, &mut s.app);
            draft(&mut s.app).width = bad.to_string();
            let _ = away(&s.ctx, &mut s.app);
            assert!(s.app.plan.draft.is_none(), "{bad}");
            assert!(said(&s.ctx, &mut s.app), "{bad}");
        }

        let (ctx, mut app, doc) = shop_app("t252-bad-selected");
        let id = *doc
            .openings
            .keys()
            .next()
            .unwrap_or_else(|| panic!("an opening"));
        app.plan.selected = Some(Entity::Opening(id));
        let _ = away(&ctx, &mut app);
        if let Some((_, sizes)) = &mut app.opening_sizes {
            sizes[1] = "5'".to_string();
        }
        // A height has no plan geometry: the opening itself is drawn proposed.
        let o = drawn_preview(&ctx, &mut app);
        assert_eq!(o.id, id);
        if let Some((_, text)) = &mut app.opening_edit {
            *text = "x".to_string();
        }
        let _ = away(&ctx, &mut app);
        assert!(app.plan.draft.is_none());
        assert!(said(&ctx, &mut app));
    }

    /// While a proposal waits, the plan draws it and not the draft.
    #[test]
    fn a_pending_proposal_is_drawn_instead_of_the_draft() {
        let mut s = setup("t252-pending");
        click_wall(&s.ctx, &mut s.app, &s.host, s.a);
        let _ = drawn_preview(&s.ctx, &mut s.app);
        s.app.propose_actions("Node", vec![node_at(100)]);
        assert!(s.app.pending.is_some(), "{}", s.app.message);
        let _ = away(&s.ctx, &mut s.app);
        assert!(s.app.plan.draft.is_none());
        s.app.release();
        let _ = drawn_preview(&s.ctx, &mut s.app);
    }

    /// T-252 Done when: Esc drops the second side, then the first, then
    /// leaves the tool.
    #[test]
    fn esc_drops_the_second_side_then_the_first_then_the_tool() {
        let mut s = setup("t252-esc");
        click_wall(&s.ctx, &mut s.app, &s.host, s.b);
        click_wall(&s.ctx, &mut s.app, &s.host, s.a);
        let esc = |s: &mut Setup| {
            shapes_after(&s.ctx, &mut s.app, Pos2::new(5.0, 5.0), escape_press());
        };
        esc(&mut s);
        assert_eq!(drafted(&s.app).second(), None, "{}", s.app.message);
        assert_eq!(drafted(&s.app).site.at, s.b);
        assert_eq!(draft(&mut s.app).width, "");
        let o = drawn_preview(&s.ctx, &mut s.app);
        assert_eq!(
            o.end - o.start,
            opening_size(OpeningKind::Door).width.nanometers()
        );
        esc(&mut s);
        assert!(s.app.opening.is_none());
        assert!(s.app.plan.openings.is_some());
        assert!(s.app.plan.draft.is_none());
        esc(&mut s);
        assert!(s.app.plan.openings.is_none(), "{}", s.app.message);
    }
}
