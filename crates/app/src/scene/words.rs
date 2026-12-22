//! Each drawn object's name in words, shown on hover (T-578). Lengths are
//! feet-inches-fractions.

use std::collections::BTreeMap;

use archviz_core::{
    Document, Length, PropertyValue, Uuid, describe_constraint, describe_opening, format_length,
};

use super::*;
use crate::operator_ui::{capitalized, spoken};
use crate::widgets::direction_label;

/// The hover words, made with the scene.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Words {
    pub entities: BTreeMap<Entity, String>,
    /// By constraint.
    pub dimensions: BTreeMap<Uuid, String>,
}

fn nm(value: i64) -> String {
    format_length(Length::from_nanometers(value))
}

fn len(value: Length) -> String {
    format_length(value)
}

/// "30'-0\" by 20'-0\"", the box around an outline, X first.
fn extent_of(outline: &[World]) -> Option<String> {
    let (x0, x1) = extent(outline, Axis::X)?;
    let (y0, y1) = extent(outline, Axis::Y)?;
    Some(format!("{} by {}", nm(x1 - x0), nm(y1 - y0)))
}

fn walls(doc: &Document, scene: &Scene, out: &mut Words) {
    for w in &scene.walls {
        let [a, b] = w.ends;
        let function = match w.function {
            Function::Existing => "existing",
            Function::New => "new",
            Function::Demolished => "demolished",
        };
        // Between its nodes, as the Inspect tab's Length.
        let text = format!(
            "Wall {}, {function}, {} long, {} thick",
            w.label,
            nm((a.0 - b.0).abs() + (a.1 - b.1).abs()),
            nm((w.left - w.right).abs()),
        );
        out.entities.insert(Entity::Wall(w.id), text);
    }
    for o in &scene.openings {
        // A styled door or window is named as its marking is.
        let text = match scene.doors.iter().find(|m| m.opening == o.id) {
            Some(mark) => mark.words.clone(),
            None => {
                let Some(opening) = doc.openings.get(&o.id) else {
                    continue;
                };
                let name = describe_opening(doc, o.id);
                format!(
                    "{}, {} wide, {} high",
                    capitalized(name.strip_prefix("the ").unwrap_or(&name)),
                    len(opening.width.value),
                    len(opening.height.value),
                )
            }
        };
        out.entities.insert(Entity::Opening(o.id), text);
    }
}

fn items(doc: &Document, scene: &Scene, out: &mut Words) {
    for item in &scene.occurrences {
        let mut text = crate::names::title(item);
        let declared = doc
            .occurrences
            .get(&item.id)
            .and_then(|o| doc.element_types.get(&o.element_type));
        if let Some(t) = declared {
            let d = &t.declared_dimensions;
            text.push_str(&format!(
                ", {} wide, {} deep, {} high",
                len(d.width),
                len(d.depth),
                len(d.height)
            ));
        }
        out.entities.insert(Entity::Occurrence(item.id), text);
    }
    for f in &scene.features {
        let mut text = format!("{} on {}", capitalized(&f.operator), f.targets.join(", "));
        let parameters = doc.features.get(&f.id).map(|f| &f.parameters);
        for (name, value) in parameters.into_iter().flatten() {
            if let PropertyValue::Length(l) = value {
                text.push_str(&format!(", {} {}", spoken(name), len(*l)));
            }
        }
        out.entities.insert(Entity::Feature(f.id), text);
    }
}

/// The name of the one room labeled inside `outline`, if there is one.
fn room_over<'a>(scene: &'a Scene, outline: &[World]) -> Option<&'a str> {
    let mut inside_it = scene
        .room_names
        .iter()
        .filter(|(_, at)| inside(outline, *at));
    let first = inside_it.next()?;
    inside_it.next().is_none().then_some(first.0.as_str())
}

fn surfaces(doc: &Document, scene: &Scene, out: &mut Words) {
    for s in &scene.spaces {
        let (Some(space), Some(size)) = (doc.spaces.get(&s.id), extent_of(&s.outline)) else {
            continue;
        };
        // The extent of a room that is not a rectangle is not its sides.
        let overall = if s.outline.len() > 4 { " overall" } else { "" };
        out.entities.insert(
            Entity::Space(s.id),
            format!("{}, room, {size}{overall}", space.name),
        );
    }
    for s in &scene.slabs {
        let (Some(slab), Some(size)) = (doc.slabs.get(&s.id), extent_of(&s.outline)) else {
            continue;
        };
        out.entities.insert(
            Entity::Slab(s.id),
            format!("Floor slab, {size}, {} thick", len(slab.thickness.value)),
        );
    }
    for s in &scene.ceilings {
        let (Some(ceiling), Some(size)) = (doc.ceilings.get(&s.id), extent_of(&s.outline)) else {
            continue;
        };
        let room = room_over(scene, &s.outline).map_or_else(String::new, |r| format!(" over {r}"));
        let mut text = format!(
            "Ceiling{room}, {size}, {} thick",
            len(ceiling.thickness.value)
        );
        if let Some(elevation) = &ceiling.elevation {
            text.push_str(&format!(", at {}", len(elevation.value)));
        }
        out.entities.insert(Entity::Ceiling(s.id), text);
    }
    for r in &scene.roofs {
        let (Some(roof), Some(size)) = (doc.roofs.get(&r.id), extent_of(&r.outline)) else {
            continue;
        };
        out.entities.insert(
            Entity::Roof(r.id),
            format!(
                "Shed roof, slopes down toward {}, {size} with overhangs, {} thick",
                direction_label(r.slope),
                len(roof.thickness.value)
            ),
        );
    }
}

fn dimensions(doc: &Document, scene: &Scene, out: &mut Words) {
    for d in &scene.dimensions {
        let Some(constraint) = doc.constraints.get(&d.constraint) else {
            continue;
        };
        let described = describe_constraint(doc, &constraint.kind);
        let described = described.strip_prefix("the ").unwrap_or(&described);
        let mut text = if constraint.status == ConstraintStatus::Reference {
            format!("Reference {described}")
        } else {
            capitalized_first(described)
        };
        // An Align has no value, and an Equal's is in its two dimensions.
        if matches!(d.kind, Kind::Distance | Kind::Fixed) {
            text.push_str(&format!(": {}", d.text.trim_matches(['(', ')'])));
        }
        out.dimensions.insert(
            d.constraint,
            crate::names::name_items(&scene.occurrences, &text),
        );
    }
}

/// `text` with its first letter a capital, its underscores kept (a datum's
/// name is the user's).
fn capitalized_first(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

pub(super) fn read(doc: &Document, scene: &Scene) -> Words {
    let mut out = Words::default();
    walls(doc, scene, &mut out);
    items(doc, scene, &mut out);
    surfaces(doc, scene, &mut out);
    dimensions(doc, scene, &mut out);
    out
}
