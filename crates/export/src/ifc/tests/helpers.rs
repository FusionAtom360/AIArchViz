//! Fixtures and a small STEP reader for the IFC tests.

use super::super::*;
use crate::gltf::tests::uid;
use archviz_core::*;

/// The T-119 L-room with the material its one wall layer names.
pub(super) fn l_room(with_openings: bool) -> Document {
    let mut doc = crate::gltf::tests::l_room(with_openings);
    doc.materials.insert(
        uid(6, 0),
        Material {
            name: "Gypsum".into(),
            asset: None,
            tile_size: None,
            fidelity: archviz_core::Fidelity::Proxy,
            proxy: Default::default(),
            transparency: None,
            properties: Default::default(),
        },
    );
    doc
}

pub(super) fn ifc(doc: &Document) -> String {
    write_ifc(doc).unwrap_or_else(|e| panic!("{e}"))
}

/// One STEP entity line: `#n=NAME(args);`.
pub(super) struct Entity {
    pub(super) id: u32,
    pub(super) name: String,
    pub(super) args: String,
}

/// Splits the DATA section into entities, checking the line syntax.
pub(super) fn entities(text: &str) -> Vec<Entity> {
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
pub(super) fn attributes(args: &str) -> Vec<String> {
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
pub(super) fn arity(name: &str) -> Option<usize> {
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
pub(super) fn list(attr: &str) -> Vec<String> {
    let inner = attr
        .strip_prefix('(')
        .unwrap_or_else(|| panic!("not a list: {attr}"));
    if inner == ")" {
        return Vec::new();
    }
    attributes(inner)
}

pub(super) fn count(text: &str, name: &str) -> usize {
    entities(text).iter().filter(|e| e.name == name).count()
}

pub(super) fn l_room_ifc() -> String {
    ifc(&l_room(true))
}

/// The attributes of the entity `#id`.
pub(super) fn by_id(es: &[Entity], id: u32) -> &Entity {
    es.iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("no #{id}"))
}

pub(super) fn reference(attr: &str) -> u32 {
    attr.strip_prefix('#')
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("not a reference: {attr}"))
}
