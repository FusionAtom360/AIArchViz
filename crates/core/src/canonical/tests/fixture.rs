//! The document the golden canonical JSON is made from.

use super::*;

mod items;
mod rules;

use items::space_assets_and_items;
use rules::rules_roof_and_views;

/// A small document touching every entity kind: one 20 ft wall with a
/// door, a lean-to roof, a light, an underlay and a bookmark.
pub(super) fn small_document() -> Document {
    let mut doc = Document::new(
        Project {
            id: id("project", 0),
            name: "Shop".into(),
            default_unit: crate::units::ProjectUnit::Inches,
        },
        Building {
            id: id("building", 0),
            name: "Main \"shop\" building".into(),
        },
    );
    let mut labels = LabelAllocator::new();
    shop_wall(&mut doc, &mut labels);
    space_assets_and_items(&mut doc, &mut labels);
    rules_roof_and_views(&mut doc);
    doc.labels = labels;
    doc
}

fn shop_wall(doc: &mut Document, labels: &mut LabelAllocator) {
    let mut label = |p: &str| labels.allocate(p).unwrap_or_else(|_| unreachable!());

    let storey = id("storey", 1);
    doc.storeys.insert(
        storey,
        Storey {
            name: "Ground".into(),
            elevation: user(0),
            floor_to_floor: user(10 * FT),
            default_ceiling_height: proposed(9 * FT),
        },
    );
    doc.datums.insert(
        id("datum", 1),
        Datum {
            name: "Origin".into(),
            geometry: DatumGeometry::Point {
                x: len(0),
                y: len(0),
            },
        },
    );
    doc.datums.insert(
        id("datum", 2),
        Datum {
            name: "Grid A".into(),
            geometry: DatumGeometry::XLine { x: len(-3 * IN) },
        },
    );
    let (na, nb) = (id("node", 1), id("node", 2));
    doc.nodes.insert(
        na,
        Node {
            x: len(0),
            y: len(0),
            join: JoinType::FreeEnd,
            x_source: None,
            y_source: None,
        },
    );
    doc.nodes.insert(
        nb,
        Node {
            x: len(20 * FT),
            y: len(0),
            join: JoinType::FreeEnd,
            x_source: None,
            y_source: None,
        },
    );

    let (gyp, stud, paint) = (id("material", 1), id("material", 2), id("material", 3));
    for (m, name) in [
        (gyp, "Gypsum board"),
        (stud, "Wood stud"),
        (paint, "Eggshell white"),
    ] {
        doc.materials.insert(
            m,
            Material {
                name: name.into(),
                asset: None,
                tile_size: None,
                fidelity: Fidelity::Proxy,
                proxy: Default::default(),
                transparency: None,
                properties: BTreeMap::new(),
            },
        );
    }
    doc.materials.entry(paint).and_modify(|m| {
        m.tile_size = Some(TileSize::square(len(2 * FT), Authority::ProposedDefault));
        m.properties
            .insert("finish".into(), PropertyValue::String("eggshell".into()));
        m.properties
            .insert("coats".into(), PropertyValue::Integer(2));
        m.properties
            .insert("low_voc".into(), PropertyValue::Boolean(true));
    });

    let layers = id("layer_set", 1);
    let half_inch = IN / 2;
    let stud_depth = 3 * IN + IN / 2;
    doc.layer_sets.insert(
        layers,
        LayerSet {
            name: "Interior stud, gypsum both sides".into(),
            layers: vec![
                Layer {
                    material: gyp,
                    thickness: proposed(half_inch),
                    core: false,
                },
                Layer {
                    material: stud,
                    thickness: proposed(stud_depth),
                    core: true,
                },
                Layer {
                    material: gyp,
                    thickness: proposed(half_inch),
                    core: false,
                },
            ],
        },
    );
    let wall = id("wall", 1);
    doc.walls.insert(
        wall,
        Wall {
            label: label("W"),
            storey,
            node_a: na,
            node_b: nb,
            direction: Direction::PosX,
            layer_set: layers,
            left_extent: src(len(half_inch + stud_depth / 2), Source::Derived),
            base_offset: user(0),
            top: WallTop::Storey,
            join_priority: 0,
            function: Function::Existing,
        },
    );
    let door = id("opening", 1);
    doc.openings.insert(
        door,
        Opening {
            kind: OpeningKind::Door,
            host: wall,
            reference: Reference::Node { node: na },
            anchor: OpeningEdge::Start,
            offset: user(4 * FT),
            start: len(4 * FT),
            width: proposed(3 * FT),
            height: proposed(6 * FT + 8 * IN),
            sill: user(0),
            centered: false,
            style: None,
            material: None,
        },
    );
}
