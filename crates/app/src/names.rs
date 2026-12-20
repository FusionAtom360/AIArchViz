//! Names on the plan and in what the app says (T-251, Q-101 (4), spec 3.1,
//! 5.3): where a room's name is drawn, and equipment named as its type's
//! name with its label, "Band saw (EQ-001)". Core's wording (echo, exports,
//! stored labels) is untouched; only the app's own copies are reworded.

use crate::Built;
use crate::scene::OccurrenceShape;
use crate::viewport::World;

/// A strip of an outline between two of its corners' y: the bottom, the top
/// and the x intervals inside it.
type Strip = (i64, i64, Vec<(i64, i64)>);

/// Where a room's name is drawn: the middle of the largest rectangle that
/// fits in `outline`, which is rectilinear (D-5). That is inside the room
/// whatever its shape, where the middle of its bounding box need not be. The
/// first of equals, lowest first. None for an outline enclosing nothing.
pub(crate) fn label_point(outline: &[World]) -> Option<World> {
    let mut ys: Vec<i64> = outline.iter().map(|p| p.1).collect();
    ys.sort_unstable();
    ys.dedup();
    let strips: Vec<Strip> = ys
        .iter()
        .zip(ys.iter().skip(1))
        .map(|(&lo, &hi)| {
            let mut xs: Vec<i64> = outline
                .iter()
                .zip(outline.iter().cycle().skip(1))
                .filter(|(a, b)| a.0 == b.0 && a.1.min(b.1) <= lo && a.1.max(b.1) >= hi)
                .map(|(a, _)| a.0)
                .collect();
            xs.sort_unstable();
            let (pairs, _) = xs.as_chunks::<2>();
            (lo, hi, pairs.iter().map(|&[a, b]| (a, b)).collect())
        })
        .collect();
    let mid = |a: i64, b: i64| i64::try_from((i128::from(a) + i128::from(b)) / 2).ok();
    let mut best: Option<(i128, i64, i64, i64, i64)> = None;
    for (i, (bottom, _, first)) in strips.iter().enumerate() {
        let mut open = first.clone();
        for (_, top, inside) in strips.iter().skip(i) {
            open = open
                .iter()
                .flat_map(|&(a, b)| inside.iter().map(move |&(c, d)| (a.max(c), b.min(d))))
                .filter(|(a, b)| a < b)
                .collect();
            for &(a, b) in &open {
                let area = (i128::from(b) - i128::from(a))
                    .saturating_mul(i128::from(*top) - i128::from(*bottom));
                if best.is_none_or(|(most, ..)| area > most) {
                    best = Some((area, a, b, *bottom, *top));
                }
            }
        }
    }
    let (_, a, b, bottom, top) = best?;
    Some((mid(a, b)?, mid(bottom, top)?))
}

/// The items of the plan as built.
pub(crate) fn items_of(scene: &Built) -> &[OccurrenceShape] {
    match scene {
        Some((_, Ok(scene))) => &scene.occurrences,
        _ => &[],
    }
}

/// An item as the app names it: "Band saw (EQ-001)".
pub(crate) fn title(item: &OccurrenceShape) -> String {
    format!("{} ({})", item.name, item.label)
}

/// `text` with every item's label in it written as name and label. A label
/// is a whole word, and one already written so is left as it is.
pub(crate) fn name_items(items: &[OccurrenceShape], text: &str) -> String {
    let named: Vec<(&str, String)> = items.iter().map(|o| (o.label.as_str(), title(o))).collect();
    let part_of_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let mut out = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        if let Some((_, full)) = named.iter().find(|(_, full)| rest.starts_with(full)) {
            out.push_str(full);
            rest = &rest[full.len()..];
            continue;
        }
        let label = named.iter().find(|(label, _)| {
            !part_of_word(out.chars().next_back())
                && rest
                    .strip_prefix(label)
                    .is_some_and(|after| !part_of_word(after.chars().next()))
        });
        if let Some((label, full)) = label {
            out.push_str(full);
            rest = &rest[label.len()..];
        } else {
            out.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::App;
    use crate::scene::{Entity, inside};
    use crate::test_support::*;
    use eframe::egui::{Pos2, Rect};
    use proptest::prelude::*;

    fn item(label: &str, name: &str) -> OccurrenceShape {
        OccurrenceShape {
            id: archviz_core::Uuid::from_bytes([1; 16]),
            label: label.to_string(),
            name: name.to_string(),
            rect: ((0, 0), (0, 0)),
            center: (0, 0),
            along: None,
            floor: true,
            fixed: false,
            zone: ((0, 0), (0, 0)),
            edges: Vec::new(),
        }
    }

    #[test]
    fn labels_are_written_as_name_and_label_once() {
        let items = [item("EQ-001", "Band saw"), item("EQ-002", "Drill press")];
        let said = "Delete removes EQ-001 and moves EQ-002; EQ-001 center";
        let named = "Delete removes Band saw (EQ-001) and moves Drill press (EQ-002); \
                     Band saw (EQ-001) center";
        assert_eq!(name_items(&items, said), named);
        assert_eq!(name_items(&items, named), named, "already named");
        // A label is a whole word: neither part of a longer one.
        for other in ["EQ-0011", "XEQ-001", "W-001"] {
            assert_eq!(name_items(&items, other), other);
        }
        // A name that quotes a label is not named again.
        let odd = [item("EQ-001", "Spare for EQ-001")];
        assert_eq!(name_items(&odd, "EQ-001."), "Spare for EQ-001 (EQ-001).");
    }

    /// A rectangle's name is at its middle; an L's is in its wider part,
    /// not in the notch its bounding box's middle falls in.
    #[test]
    fn a_name_is_placed_in_the_largest_rectangle() {
        let square = [(0, 0), (10, 0), (10, 8), (0, 8)];
        assert_eq!(label_point(&square), Some((5, 4)));
        let ell = [(0, 0), (100, 0), (100, 20), (20, 20), (20, 90), (0, 90)];
        assert_eq!(label_point(&ell), Some((50, 10)));
        assert_eq!(label_point(&[]), None);
    }

    proptest! {
        /// For any staircase of columns, whichever way round it is
        /// listed, the point is inside the outline.
        #[test]
        fn a_name_is_inside_its_outline(
            columns in proptest::collection::vec((1_i64..50, 1_i64..50), 1..8),
            reversed in any::<bool>(),
        ) {
            let mut outline = vec![(0, 0)];
            let mut x = 0;
            for (width, height) in &columns {
                outline.push((x * 10, height * 10));
                x += width;
                outline.push((x * 10, height * 10));
            }
            outline.push((x * 10, 0));
            if reversed {
                outline.reverse();
            }
            let p = label_point(&outline);
            prop_assert!(p.is_some_and(|p| inside(&outline, p)), "{p:?} {outline:?}");
        }
    }

    /// The texts drawn as exactly `text` whose middle is in `outline` as
    /// the plan shows it.
    fn drawn_in(app: &App, drawn: &[(String, Rect)], text: &str, outline: &[World]) -> usize {
        let hundredths = |p: Pos2| ((p.x * 100.0) as i64, (p.y * 100.0) as i64);
        let on_screen: Vec<World> = outline
            .iter()
            .map(|p| hundredths(app.plan.screen_of(*p).unwrap_or_else(|| panic!("no plan"))))
            .collect();
        drawn
            .iter()
            .filter(|(t, r)| t == text && inside(&on_screen, hundredths(r.center())))
            .count()
    }

    /// Whether a text drawn as exactly `text` is centered on `at` on the
    /// plan, within what the glyphs' own bounds differ from their line's.
    fn drawn_at(app: &App, drawn: &[(String, Rect)], text: &str, at: World) -> bool {
        let at = app.plan.screen_of(at).unwrap_or_else(|| panic!("no plan"));
        drawn
            .iter()
            .any(|(t, r)| t == text && r.center().distance(at) <= 4.0)
    }

    /// T-251 Done when: the shop plan draws every space name and every
    /// equipment type name and no "EQ-" text.
    #[test]
    fn the_shop_plan_draws_room_and_equipment_names() {
        let (ctx, mut app, doc) = shop_app("names-shop");
        let drawn = texts(&ctx, &mut app);
        let scene = scene_of(&app);
        assert!(!doc.spaces.is_empty() && !doc.occurrences.is_empty());
        for (id, space) in &doc.spaces {
            let outline = scene
                .spaces
                .iter()
                .find(|s| s.id == *id)
                .unwrap_or_else(|| panic!("{} has no outline", space.name));
            assert_eq!(
                drawn_in(&app, &drawn, &space.name, &outline.outline),
                1,
                "{}: {drawn:?}",
                space.name
            );
        }
        for (id, o) in &doc.occurrences {
            let name = &doc.element_types[&o.element_type].name;
            let center = scene
                .occurrences
                .iter()
                .find(|x| x.id == *id)
                .map(|x| x.center)
                .unwrap_or_else(|| panic!("{name}"));
            assert!(drawn_at(&app, &drawn, name, center), "{name}: {drawn:?}");
        }
        // The plan: left of the side panel, above the status line. The
        // panel's Required parameters rows still go by label.
        let side = drawn
            .iter()
            .find(|(t, _)| t == "Selection: nothing")
            .map(|(_, r)| r.min.x - 10.0)
            .unwrap_or_else(|| panic!("{drawn:?}"));
        let plan: Vec<&str> = drawn
            .iter()
            .filter(|(_, r)| r.max.x < side && r.max.y < HEIGHT - 60.0)
            .map(|(t, _)| t.as_str())
            .collect();
        assert!(plan.contains(&"W-001"), "{plan:?}");
        assert!(!plan.iter().any(|t| t.contains("EQ-")), "{plan:?}");
    }

    /// T-251 Done when: selecting an item shows its name and label, in the
    /// panel and the status line; so does a dimension row naming it.
    #[test]
    fn selecting_an_item_shows_its_name_and_label() {
        let (ctx, mut app, doc) = shop_app("names-select");
        let (id, o) = doc
            .occurrences
            .iter()
            .next()
            .unwrap_or_else(|| panic!("an item"));
        let name = &doc.element_types[&o.element_type].name;
        let named = format!("{name} ({})", o.label);
        let center = scene_of(&app)
            .occurrences
            .iter()
            .find(|x| x.id == *id)
            .map(|x| x.center)
            .unwrap_or_else(|| panic!("{name}"));
        let at = app
            .plan
            .screen_of(center)
            .unwrap_or_else(|| panic!("no plan"));
        click_at(&ctx, &mut app, at);
        assert_eq!(app.plan.selected, Some(Entity::Occurrence(*id)));
        let drawn = texts(&ctx, &mut app);
        // The header of the item's Inspect layout (T-333q).
        assert!(drawn.iter().any(|(t, _)| *t == named), "{drawn:?}");
        let status = app.status();
        assert!(
            status.contains(&format!("; Delete removes {named}")),
            "{status}"
        );
        // Messages and snap descriptions that name it by label alone.
        app.message = format!("Moved {}.", o.label);
        let status = app.status();
        assert!(status.contains(&format!("Moved {named}.")), "{status}");
        // The stored label is unchanged.
        assert_eq!(doc_of(&app).occurrences[id].label, o.label);
    }

    /// T-251 Done when: a pending new room shows its name on the plan.
    #[test]
    fn a_pending_new_room_shows_its_name() {
        let (ctx, mut app, center) = t203_room_with_room_tool("names-pending");
        app.room_click(center);
        let Some(draft) = &mut app.room.draft else {
            panic!("a draft: {}", app.message);
        };
        draft.name = "Office".to_string();
        click_on(&ctx, &mut app, "Propose");
        assert!(app.pending.is_some(), "{}", app.message);
        let drawn = texts(&ctx, &mut app);
        assert!(doc_of(&app).spaces.is_empty(), "nothing is committed");
        let outline = app
            .plan
            .proposal
            .as_ref()
            .and_then(|p| p.after.spaces.first())
            .map(|s| s.outline.clone())
            .unwrap_or_else(|| panic!("no pending room: {:?}", app.previewed));
        assert_eq!(drawn_in(&app, &drawn, "Office", &outline), 1, "{drawn:?}");
    }
}
