use super::*;
use crate::gltf::tests::{IN, len, provisional, uid, user};
use archviz_core::*;
use std::collections::{BTreeMap, BTreeSet};

/// The T-119 L-room with the material its one wall layer names.
fn l_room(with_openings: bool) -> Document {
    let mut doc = crate::gltf::tests::l_room(with_openings);
    doc.materials.insert(
        uid(6, 0),
        Material {
            name: "Gypsum".into(),
            asset: None,
            tile_size: None,
            fidelity: archviz_core::Fidelity::Proxy,
            proxy: Default::default(),
            properties: Default::default(),
        },
    );
    doc
}

fn ifc(doc: &Document) -> String {
    write_ifc(doc).unwrap_or_else(|e| panic!("{e}"))
}

/// One STEP entity line: `#n=NAME(args);`.
struct Entity {
    id: u32,
    name: String,
    args: String,
}

/// Splits the DATA section into entities, checking the line syntax.
fn entities(text: &str) -> Vec<Entity> {
    let data = text
        .split("DATA;\n")
        .nth(1)
        .and_then(|d| d.split("ENDSEC;").next())
        .unwrap_or_else(|| panic!("no DATA section"));
    data.lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let body = l
                .strip_prefix('#')
                .and_then(|r| r.strip_suffix(';'))
                .unwrap_or_else(|| panic!("not an entity line: {l}"));
            let (id, rest) = body.split_once('=').unwrap_or_else(|| panic!("no =: {l}"));
            let (name, args) = rest.split_once('(').unwrap_or_else(|| panic!("no (: {l}"));
            Entity {
                id: id.parse().unwrap_or_else(|_| panic!("bad id: {l}")),
                name: name.to_string(),
                args: args.to_string(),
            }
        })
        .collect()
}

/// The top-level attributes of an entity's argument text (the text between
/// the outer parentheses), split at commas outside nested parentheses and
/// strings.
fn attributes(args: &str) -> Vec<String> {
    let (mut out, mut cur) = (Vec::new(), String::new());
    let (mut depth, mut quoted) = (0i32, false);
    let mut chars = args.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            cur.push(c);
            if c == '\'' {
                if chars.peek() == Some(&'\'') {
                    cur.push('\'');
                    chars.next();
                } else {
                    quoted = false;
                }
            }
            continue;
        }
        match c {
            '\'' => {
                quoted = true;
                cur.push(c);
            }
            '(' => {
                depth += 1;
                cur.push(c);
            }
            ')' => {
                depth -= 1;
                cur.push(c);
            }
            ',' if depth == 0 => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    assert!(!quoted && depth == -1, "unbalanced: {args}");
    // The closing parenthesis of the entity was left on the last attribute.
    cur.pop();
    out.push(cur);
    out
}

/// The attribute count the IFC4 schema gives each entity this writer emits.
fn arity(name: &str) -> Option<usize> {
    Some(match name {
        "IFCCARTESIANPOINT" | "IFCDIRECTION" | "IFCPOLYLINE" | "IFCUNITASSIGNMENT" => 1,
        "IFCLOCALPLACEMENT" => 2,
        "IFCAXIS2PLACEMENT3D" | "IFCPRODUCTDEFINITIONSHAPE" | "IFCMATERIALLAYERSET" => 3,
        "IFCSIUNIT" => 4,
        "IFCPROJECT" => 9,
        "IFCGEOMETRICREPRESENTATIONCONTEXT" => 6,
        "IFCGEOMETRICREPRESENTATIONSUBCONTEXT" => 10,
        "IFCSHAPEREPRESENTATION" => 4,
        "IFCARBITRARYCLOSEDPROFILEDEF" => 3,
        "IFCEXTRUDEDAREASOLID" => 4,
        "IFCSITE" => 14,
        "IFCBUILDING" => 12,
        "IFCBUILDINGSTOREY" => 10,
        "IFCWALL" | "IFCOPENINGELEMENT" | "IFCBUILDINGELEMENTPROXY" => 9,
        "IFCDOOR" | "IFCWINDOW" => 13,
        "IFCSPACE" => 11,
        "IFCBUILDINGELEMENTPROXYTYPE" => 10,
        "IFCRELAGGREGATES"
        | "IFCRELCONTAINEDINSPATIALSTRUCTURE"
        | "IFCRELDEFINESBYTYPE"
        | "IFCRELDEFINESBYPROPERTIES"
        | "IFCRELVOIDSELEMENT"
        | "IFCRELFILLSELEMENT"
        | "IFCRELASSOCIATESMATERIAL" => 6,
        "IFCPROPERTYSET" => 5,
        "IFCPROPERTYSINGLEVALUE" => 4,
        "IFCMATERIAL" => 3,
        "IFCMATERIALLAYER" => 7,
        "IFCMATERIALLAYERSETUSAGE" => 5,
        _ => return None,
    })
}

/// The items of a list attribute `(a,b)`.
fn list(attr: &str) -> Vec<String> {
    let inner = attr
        .strip_prefix('(')
        .unwrap_or_else(|| panic!("not a list: {attr}"));
    if inner == ")" {
        return Vec::new();
    }
    attributes(inner)
}

fn count(text: &str, name: &str) -> usize {
    entities(text).iter().filter(|e| e.name == name).count()
}

fn l_room_ifc() -> String {
    ifc(&l_room(true))
}

/// The attributes of the entity `#id`.
fn by_id(es: &[Entity], id: u32) -> &Entity {
    es.iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("no #{id}"))
}

fn reference(attr: &str) -> u32 {
    attr.strip_prefix('#')
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("not a reference: {attr}"))
}

/// T-507 Done when: entity counts match the document.
#[test]
fn entity_counts_match_the_document() {
    let doc = l_room(true);
    let text = ifc(&doc);
    let kind = |k: OpeningKind| doc.openings.values().filter(|o| o.kind == k).count();
    assert_eq!(count(&text, "IFCPROJECT"), 1);
    assert_eq!(count(&text, "IFCBUILDING"), 1);
    assert_eq!(count(&text, "IFCBUILDINGSTOREY"), doc.storeys.len());
    assert_eq!(count(&text, "IFCWALL"), doc.walls.len());
    assert_eq!(count(&text, "IFCOPENINGELEMENT"), doc.openings.len());
    assert_eq!(count(&text, "IFCDOOR"), kind(OpeningKind::Door));
    assert_eq!(count(&text, "IFCWINDOW"), kind(OpeningKind::Window));
    assert_eq!(count(&text, "IFCSPACE"), doc.spaces.len());
    assert_eq!(
        count(&text, "IFCBUILDINGELEMENTPROXY"),
        doc.occurrences.len()
    );
    assert_eq!(
        count(&text, "IFCBUILDINGELEMENTPROXYTYPE"),
        doc.element_types.len()
    );
    assert_eq!(count(&text, "IFCMATERIALLAYERSET"), doc.layer_sets.len());
    assert_eq!(count(&text, "IFCMATERIAL"), doc.materials.len());
    assert_eq!(count(&text, "IFCRELVOIDSELEMENT"), doc.openings.len());
    assert_eq!(
        count(&text, "IFCRELFILLSELEMENT"),
        kind(OpeningKind::Door) + kind(OpeningKind::Window)
    );
    assert!(doc.walls.len() == 6 && doc.openings.len() == 3, "fixture");
}

/// Every line is a well-formed entity, ids are 1.. in order, every
/// reference resolves, and each entity has the attribute count of IFC4.
#[test]
fn the_file_is_well_formed_step_with_ifc4_arities() {
    let text = l_room_ifc();
    assert!(text.starts_with("ISO-10303-21;\nHEADER;\n"));
    assert!(text.contains("FILE_SCHEMA(('IFC4'));"));
    assert!(text.ends_with("ENDSEC;\nEND-ISO-10303-21;\n"));
    let es = entities(&text);
    for (i, e) in es.iter().enumerate() {
        assert_eq!(e.id as usize, i + 1, "ids run 1.. in order");
        let attrs = attributes(&e.args);
        match arity(&e.name) {
            Some(n) => assert_eq!(attrs.len(), n, "{} has {} attributes", e.name, attrs.len()),
            None => panic!("test has no arity for {}", e.name),
        }
    }
    let ids: BTreeSet<u32> = es.iter().map(|e| e.id).collect();
    let mut rest = text.as_str();
    while let Some(at) = rest.find('#') {
        rest = &rest[at + 1..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(n) = digits.parse::<u32>() {
            assert!(ids.contains(&n), "dangling #{n}");
        }
    }
}

/// D-12: GlobalIds are the compression of the document's ids.
#[test]
fn global_ids_are_the_compressed_document_ids() {
    let doc = l_room(true);
    let text = ifc(&doc);
    let es = entities(&text);
    let guid = |e: &Entity| attributes(&e.args)[0].trim_matches('\'').to_string();
    let named: BTreeMap<String, String> = es
        .iter()
        .filter(|e| {
            matches!(
                e.name.as_str(),
                "IFCPROJECT"
                    | "IFCBUILDING"
                    | "IFCBUILDINGSTOREY"
                    | "IFCWALL"
                    | "IFCOPENINGELEMENT"
                    | "IFCDOOR"
                    | "IFCWINDOW"
                    | "IFCSPACE"
                    | "IFCBUILDINGELEMENTPROXY"
                    | "IFCBUILDINGELEMENTPROXYTYPE"
            )
        })
        .map(|e| (guid(e), e.name.clone()))
        .collect();
    let mut expected: Vec<Uuid> = vec![doc.project.id, doc.building.id];
    expected.extend(doc.storeys.keys());
    expected.extend(doc.walls.keys());
    expected.extend(doc.openings.keys());
    expected.extend(doc.spaces.keys());
    expected.extend(doc.occurrences.keys());
    expected.extend(doc.element_types.keys());
    for id in &expected {
        assert!(named.contains_key(&id.global_id()), "{id} missing");
    }
    // A door's GlobalId is derived from its opening's, not the same.
    let all: Vec<String> = es
        .iter()
        .filter(|e| {
            e.name.starts_with("IFCREL")
                || e.name == "IFCPROPERTYSET"
                || named.contains_key(&guid(e))
        })
        .map(guid)
        .collect();
    let unique: BTreeSet<&String> = all.iter().collect();
    assert_eq!(unique.len(), all.len(), "GlobalIds are unique");
    for g in &all {
        assert_eq!(g.len(), 22, "{g}");
    }
}

/// Each wall carries an IfcMaterialLayerSetUsage on its layer set, layers
/// run left to right (negative sense) from the left face (6.1).
#[test]
fn each_wall_has_a_material_layer_set_usage_from_the_left_face() {
    let doc = l_room(true);
    let text = ifc(&doc);
    let es = entities(&text);
    let usages: Vec<&Entity> = es
        .iter()
        .filter(|e| e.name == "IFCMATERIALLAYERSETUSAGE")
        .collect();
    assert_eq!(usages.len(), doc.walls.len());
    for u in usages {
        let a = attributes(&u.args);
        assert_eq!(by_id(&es, reference(&a[0])).name, "IFCMATERIALLAYERSET");
        assert_eq!(a[1], ".AXIS2.");
        assert_eq!(a[2], ".NEGATIVE.");
        // 3 in left extent in millimeters.
        assert_eq!(a[3], "76.200000");
    }
    // The layer is 6 in = 152.4 mm.
    let layer = es
        .iter()
        .find(|e| e.name == "IFCMATERIALLAYER")
        .map(|e| attributes(&e.args));
    assert_eq!(layer.map(|a| a[1].clone()), Some("152.400000".to_string()));
    // Each wall is associated with its usage.
    let assoc: Vec<_> = es
        .iter()
        .filter(|e| e.name == "IFCRELASSOCIATESMATERIAL")
        .map(|e| attributes(&e.args))
        .filter(|a| by_id(&es, reference(&a[5])).name == "IFCMATERIALLAYERSETUSAGE")
        .collect();
    assert_eq!(assoc.len(), doc.walls.len());
}

/// Openings void their wall; a door or window fills its opening; a plain
/// opening is only a void.
#[test]
fn openings_void_walls_and_doors_and_windows_fill_them() {
    let doc = l_room(true);
    let text = ifc(&doc);
    let es = entities(&text);
    let wall_guid = |id: &Uuid| id.global_id();
    for (id, o) in &doc.openings {
        let opening = es
            .iter()
            .find(|e| {
                e.name == "IFCOPENINGELEMENT"
                    && attributes(&e.args)[0] == format!("'{}'", id.global_id())
            })
            .map(|e| e.id)
            .unwrap_or_else(|| panic!("opening {id}"));
        let voids: Vec<_> = es
            .iter()
            .filter(|e| e.name == "IFCRELVOIDSELEMENT")
            .map(|e| attributes(&e.args))
            .filter(|a| reference(&a[5]) == opening)
            .collect();
        assert_eq!(voids.len(), 1);
        let host = by_id(&es, reference(&voids[0][4]));
        assert_eq!(host.name, "IFCWALL");
        assert_eq!(
            attributes(&host.args)[0],
            format!("'{}'", wall_guid(&o.host))
        );
        let fills = es
            .iter()
            .filter(|e| e.name == "IFCRELFILLSELEMENT")
            .map(|e| attributes(&e.args))
            .filter(|a| reference(&a[4]) == opening)
            .count();
        assert_eq!(
            fills,
            usize::from(o.kind != OpeningKind::Opening),
            "{:?}",
            o.kind
        );
    }
    // The door is 36 by 80 in = 914.4 by 2032 mm; width is attribute 9.
    let door = es
        .iter()
        .find(|e| e.name == "IFCDOOR")
        .map(|e| attributes(&e.args));
    let door = door.unwrap_or_else(|| panic!("no door"));
    assert_eq!(
        (door[8].as_str(), door[9].as_str()),
        ("2032.000000", "914.400000")
    );
}

/// Wall geometry: a wall extrudes its footprint over the storey height;
/// the axis is a two-point polyline of the wall's length.
#[test]
fn a_wall_extrudes_its_footprint_and_has_an_axis() {
    let doc = l_room(false);
    let text = ifc(&doc);
    let es = entities(&text);
    let wall = es
        .iter()
        .find(|e| e.name == "IFCWALL")
        .unwrap_or_else(|| panic!("wall"));
    let shape = by_id(&es, reference(&attributes(&wall.args)[6]));
    let reps: Vec<u32> = list(&attributes(&shape.args)[2])
        .iter()
        .map(|a| reference(a))
        .collect();
    assert_eq!(reps.len(), 2, "axis and body");
    let body = reps
        .iter()
        .map(|&r| by_id(&es, r))
        .find(|r| attributes(&r.args)[1] == "'Body'")
        .unwrap_or_else(|| panic!("body"));
    let solid = by_id(&es, reference(&list(&attributes(&body.args)[3])[0]));
    assert_eq!(solid.name, "IFCEXTRUDEDAREASOLID");
    // The storey is 120 in = 3048 mm high.
    assert_eq!(attributes(&solid.args)[3], "3048.000000");
}

/// Spec 7.4: a provisional model lists its Proposed items.
#[test]
fn a_provisional_file_lists_its_proposed_items() {
    let doc = provisional(l_room(true));
    let items = proposed_items(&doc).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(items.len(), 2);
    let text = ifc(&doc);
    let es = entities(&text);
    let sets: Vec<_> = es
        .iter()
        .filter(|e| e.name == "IFCPROPERTYSET" && attributes(&e.args)[2] == "'ArchViz_Proposed'")
        .collect();
    assert_eq!(sets.len(), 1);
    let props = list(&attributes(&sets[0].args)[4]);
    assert_eq!(props.len(), items.len());
    // Supplied: the set is gone.
    assert!(!ifc(&l_room(true)).contains("ArchViz_Proposed"));
}

/// Property sets carry the label and function of a wall and the type
/// properties of an element type.
#[test]
fn property_sets_carry_labels_and_type_properties() {
    let mut doc = l_room(true);
    if let Some(t) = doc.element_types.get_mut(&uid(13, 0)) {
        t.properties.insert(
            "finish".into(),
            PropertyValue::String("it's \"oak\" é".into()),
        );
        t.properties
            .insert("rated".into(), PropertyValue::Boolean(true));
        t.properties
            .insert("count".into(), PropertyValue::Integer(3));
        t.properties
            .insert("reach".into(), PropertyValue::Length(len(2 * IN)));
    }
    let text = ifc(&doc);
    assert!(text.contains("'W-001'"));
    assert!(text.contains("'EQ-001'"));
    // Quote doubled, non-ASCII as \X2\.
    assert!(
        text.contains(r#"IFCLABEL('it''s "oak" \X2\00E9\X0\')"#),
        "{text}"
    );
    assert!(text.contains("IFCBOOLEAN(.T.)"));
    assert!(text.contains("IFCINTEGER(3)"));
    assert!(text.contains("IFCLENGTHMEASURE(50.800000)"));
    assert!(text.is_ascii());
}

#[test]
fn output_is_deterministic() {
    assert_eq!(l_room_ifc(), l_room_ifc());
}

#[test]
fn golden_l_room_ifc() {
    insta::assert_snapshot!(l_room_ifc());
}

/// A demolished wall is exported with its function, not dropped, so counts
/// match the document.
#[test]
fn a_demolished_wall_is_kept_with_its_function() {
    let mut doc = l_room(true);
    if let Some(w) = doc.walls.get_mut(&uid(2, 0)) {
        w.function = Function::Demolished;
    }
    let text = ifc(&doc);
    assert_eq!(count(&text, "IFCWALL"), 6);
    assert!(text.contains("'demolished'"));
}

#[test]
fn a_document_with_nothing_but_a_storey_exports() {
    let mut doc = l_room(false);
    doc.walls.clear();
    doc.openings.clear();
    doc.spaces.clear();
    doc.occurrences.clear();
    doc.slabs.clear();
    doc.ceilings.clear();
    doc.roofs.clear();
    let text = ifc(&doc);
    assert_eq!(count(&text, "IFCWALL"), 0);
    assert_eq!(count(&text, "IFCBUILDINGSTOREY"), 1);
}

#[test]
fn a_lengths_text_is_exact_millimeters() {
    assert_eq!(mm(0), "0.000000");
    assert_eq!(mm(1), "0.000001");
    assert_eq!(mm(-1_500_000), "-1.500000");
    assert_eq!(mm(25_400_000), "25.400000");
    assert_eq!(mm(i128::from(i64::MAX)), "9223372036854.775807");
}

#[test]
fn strings_are_escaped() {
    assert_eq!(string("a'b\\c"), "'a''b\\\\c'");
    assert_eq!(string("é"), "'\\X2\\00E9\\X0\\'");
    assert_eq!(string("\u{1F600}"), "'\\X4\\0001F600\\X0\\'");
    assert_eq!(string("a\nb"), "'a\\X2\\000A\\X0\\b'");
}

#[test]
fn an_unknown_material_is_an_error_not_a_panic() {
    let mut doc = l_room(true);
    doc.materials.clear();
    assert!(matches!(write_ifc(&doc), Err(IfcError::UnknownEntity(_))));
}

#[test]
fn a_space_without_a_boundary_is_an_error_not_a_panic() {
    let mut doc = l_room(true);
    for s in doc.spaces.values_mut() {
        s.boundary.clear();
    }
    assert!(matches!(write_ifc(&doc), Err(IfcError::UnknownEntity(_))));
}

mod props {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// Whatever the wall layers, name and opening sizes, the file is
        /// well formed STEP with unique ids and counts matching the document.
        #[test]
        fn any_layer_and_name_exports_well_formed_counts(
            thickness in 1i64..400,
            name in "[ -~é\u{1F600}]{0,12}",
            width in 1i64..40,
        ) {
            let mut doc = l_room(true);
            if let Some(ls) = doc.layer_sets.get_mut(&uid(5, 0)) {
                ls.name = name.clone();
                ls.layers[0].thickness = user(thickness * IN / 16);
            }
            doc.project.name = name;
            if let Some(o) = doc.openings.get_mut(&uid(10, 0)) {
                o.width = user(width * IN);
            }
            if let Ok(text) = write_ifc(&doc) {
                let es = entities(&text);
                prop_assert_eq!(es.iter().filter(|e| e.name == "IFCWALL").count(), doc.walls.len());
                let ids: BTreeSet<u32> = es.iter().map(|e| e.id).collect();
                prop_assert_eq!(ids.len(), es.len());
                prop_assert!(text.is_ascii());
            }
        }
    }
}

/// The plan points of the extruded profile of the product `#id`, and the
/// extrusion depth.
fn profile_of(es: &[Entity], product: &Entity) -> (Vec<String>, String) {
    let shape = by_id(es, reference(&attributes(&product.args)[6]));
    let rep = by_id(es, reference(&list(&attributes(&shape.args)[2])[0]));
    let solid = by_id(es, reference(&list(&attributes(&rep.args)[3])[0]));
    let a = attributes(&solid.args);
    let profile = by_id(es, reference(&a[0]));
    let poly = by_id(es, reference(&attributes(&profile.args)[2]));
    let points = list(&attributes(&poly.args)[0])
        .iter()
        .map(|p| by_id(es, reference(p)).args.clone())
        .collect();
    (points, a[3].clone())
}

/// W-006 runs south from node_a at y = 180 in, so an opening 60 in from
/// node_a, 30 in wide, spans u = 60 to 90 in along the wall (1524 to 2286 mm)
/// and is 84 in (2133.6 mm) high from the base; the wall is 6 in thick.
#[test]
fn an_opening_on_a_wall_running_south_is_measured_from_node_a() {
    let text = l_room_ifc();
    let es = entities(&text);
    let opening = es
        .iter()
        .find(|e| e.name == "IFCOPENINGELEMENT" && e.args.contains("'Opening in W-006'"))
        .unwrap_or_else(|| panic!("no opening in W-006"));
    let (points, depth) = profile_of(&es, opening);
    assert_eq!(
        points,
        [
            "(1524.000000,-76.200000))",
            "(2286.000000,-76.200000))",
            "(2286.000000,76.200000))",
            "(1524.000000,76.200000))",
            "(1524.000000,-76.200000))",
        ]
    );
    assert_eq!(depth, "2133.600000");
}

/// A window pane sits centered in its wall: 1/4 in (6.35 mm) thick.
#[test]
fn a_window_is_a_pane_centered_in_its_wall() {
    let text = l_room_ifc();
    let es = entities(&text);
    let window = es
        .iter()
        .find(|e| e.name == "IFCWINDOW")
        .unwrap_or_else(|| panic!("no window"));
    let (points, depth) = profile_of(&es, window);
    // W-002 runs north: 24 to 72 in along it; v from -3.175 to 3.175 mm.
    assert_eq!(
        points.first().map(String::as_str),
        Some("(609.600000,-3.175000))")
    );
    assert_eq!(
        points.get(2).map(String::as_str),
        Some("(1828.800000,3.175000))")
    );
    assert_eq!(depth, "914.400000");
}
