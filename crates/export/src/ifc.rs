//! IFC4 export (spec 4.1, 11.2; T-507).
//!
//! One STEP physical file (ISO 10303-21), schema IFC4, written as text with
//! LF line ends. Lengths are millimeters, written from integer nanometers
//! with exactly six decimals, so every stored nanometer reads back. The file
//! has no clock value: the header carries a fixed time stamp, and entity ids
//! count from 1 in emission order, so the same document gives the same bytes.
//!
//! Content, in the order it is written:
//! - IfcProject (its id), IfcSite (derived id), IfcBuilding and one
//!   IfcBuildingStorey per storey, each placed relative to its parent;
//! - one IfcMaterial per material, and one IfcMaterialLayerSet per layer
//!   set;
//! - IfcWall per wall, every function kept (a demolished wall carries its
//!   function in its property set): its footprint extruded from the
//!   profile's base to the highest point of its top edge, a two-point axis
//!   along its reference line, and an IfcMaterialLayerSetUsage with axis
//!   AXIS2, sense NEGATIVE and offset `left_extent`, since the layers run
//!   left to right and the left face is on the wall's positive side (6.1);
//! - IfcOpeningElement per opening, voiding its wall (IfcRelVoidsElement) at
//!   the wall profile's void, and for a door or window an IfcDoor or
//!   IfcWindow filling it (IfcRelFillsElement) as a panel as thick as the
//!   glTF export's, centered in the wall;
//! - IfcSpace per space, its stored boundary extruded to the storey's default
//!   ceiling height and aggregated by its storey;
//! - IfcBuildingElementProxyType per element type, and IfcBuildingElementProxy
//!   per occurrence as the box of its footprint and height range, related to
//!   its type (IfcRelDefinesByType);
//! - IfcPropertySet per element: labels, function, sizes, type properties,
//!   light data, and for a provisional model a project-level
//!   `ArchViz_Proposed` set with one text property per Proposed item (7.4).
//!
//! Not written: slabs, ceilings, coverings and roofs (the task lists walls,
//! openings, doors, windows, spaces and furniture proxies), the document's
//! constraints and features (IFC stores results, not intent, spec 4.1), and
//! an IfcOwnerHistory (optional in IFC4).
//!
//! GlobalIds are the 22-character compression of the entity's UUID (D-12).
//! Objects the document has no entity for (the site, relationships, property
//! sets, a door's filling element) take UUIDv5 ids derived from their owner's
//! id, operator `ifc` and a fixed slot name.

use std::collections::BTreeMap;
use std::fmt;

use archviz_core::{
    CanonicalError, Direction, Document, GeometryError, Length, LimitError, OpeningKind, Placement,
    PropertyValue, Uuid, check_document_limit, footprint, height_range, proposed_items,
    wall_geometry, wall_profiles,
};
use serde::Serialize;

use crate::gltf::{DOOR_THICKNESS, WINDOW_THICKNESS};

/// Why a document cannot be exported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IfcError {
    /// The document holds a length beyond the limit (T-283).
    Limit(LimitError),
    Geometry(GeometryError),
    Canonical(CanonicalError),
    /// An entity names one the document does not have, or one that cannot be
    /// written (a space without a boundary, an opening without a void).
    UnknownEntity(Uuid),
}

impl fmt::Display for IfcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IfcError::Limit(e) => write!(f, "{e}"),
            IfcError::Geometry(e) => write!(f, "{e}"),
            IfcError::Canonical(e) => write!(f, "{e}"),
            IfcError::UnknownEntity(id) => write!(f, "{id} is missing or cannot be exported"),
        }
    }
}

impl std::error::Error for IfcError {}

/// Millimeters written from `nm` nanometers: six decimals, exact.
fn mm(nm: i128) -> String {
    let sign = if nm < 0 { "-" } else { "" };
    let m = nm.unsigned_abs();
    format!("{sign}{}.{:06}", m / 1_000_000, m % 1_000_000)
}

/// A STEP string: quotes and backslashes doubled, everything outside
/// printable ASCII written as `\X2\` (BMP) or `\X4\` escapes.
fn string(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(c),
            _ => {
                let code = u32::from(c);
                if code <= 0xFFFF {
                    out.push_str(&format!("\\X2\\{code:04X}\\X0\\"));
                } else {
                    out.push_str(&format!("\\X4\\{code:08X}\\X0\\"));
                }
            }
        }
    }
    out.push('\'');
    out
}

/// A reference to an entity already written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Ref(usize);

impl fmt::Display for Ref {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

fn refs(list: &[Ref]) -> String {
    let items: Vec<String> = list.iter().map(ToString::to_string).collect();
    format!("({})", items.join(","))
}

/// A typed property value.
enum Val {
    Label(String),
    Text(String),
    Length(i128),
    Integer(i64),
    Boolean(bool),
}

impl Val {
    fn step(&self) -> String {
        match self {
            Val::Label(s) => format!("IFCLABEL({})", string(s)),
            Val::Text(s) => format!("IFCTEXT({})", string(s)),
            Val::Length(nm) => format!("IFCLENGTHMEASURE({})", mm(*nm)),
            Val::Integer(i) => format!("IFCINTEGER({i})"),
            Val::Boolean(b) => format!("IFCBOOLEAN({})", if *b { ".T." } else { ".F." }),
        }
    }
}

fn n(l: Length) -> i128 {
    i128::from(l.nanometers())
}

/// The serde name of a unit enum, e.g. `demolished`.
fn word<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// The unit vector of a plan direction.
fn unit(d: Direction) -> (i128, i128) {
    match d {
        Direction::PosX => (1, 0),
        Direction::NegX => (-1, 0),
        Direction::PosY => (0, 1),
        Direction::NegY => (0, -1),
    }
}

/// The STEP file under construction.
struct Step {
    lines: Vec<String>,
    dirs: BTreeMap<(i8, i8, i8), Ref>,
}

impl Step {
    fn add(&mut self, name: &str, args: &str) -> Ref {
        self.lines
            .push(format!("#{}={name}({args});", self.lines.len() + 1));
        Ref(self.lines.len())
    }

    fn point3(&mut self, p: [i128; 3]) -> Ref {
        self.add(
            "IFCCARTESIANPOINT",
            &format!("({},{},{})", mm(p[0]), mm(p[1]), mm(p[2])),
        )
    }

    fn point2(&mut self, p: (i128, i128)) -> Ref {
        self.add("IFCCARTESIANPOINT", &format!("({},{})", mm(p.0), mm(p.1)))
    }

    /// A shared unit direction.
    fn dir(&mut self, x: i8, y: i8, z: i8) -> Ref {
        if let Some(r) = self.dirs.get(&(x, y, z)) {
            return *r;
        }
        let r = self.add(
            "IFCDIRECTION",
            &format!("({}.,{}.,{}.)", i32::from(x), i32::from(y), i32::from(z)),
        );
        self.dirs.insert((x, y, z), r);
        r
    }

    /// A local placement at `origin` with its X axis along the plan
    /// direction `x`, relative to `parent`.
    fn placement(&mut self, parent: Option<Ref>, origin: [i128; 3], x: (i128, i128)) -> Ref {
        let o = self.point3(origin);
        let up = self.dir(0, 0, 1);
        let along = self.dir(
            i8::try_from(x.0).unwrap_or(1),
            i8::try_from(x.1).unwrap_or(0),
            0,
        );
        let axis = self.add("IFCAXIS2PLACEMENT3D", &format!("{o},{up},{along}"));
        let parent = parent.map_or("$".to_string(), |p| p.to_string());
        self.add("IFCLOCALPLACEMENT", &format!("{parent},{axis}"))
    }

    /// A body representation: `outline` extruded by `depth` along Z.
    fn body(&mut self, context: Ref, outline: &[(i128, i128)], depth: i128) -> Ref {
        let mut pts: Vec<Ref> = outline.iter().map(|&p| self.point2(p)).collect();
        if let Some(first) = pts.first().copied() {
            pts.push(first);
        }
        let poly = self.add("IFCPOLYLINE", &refs(&pts));
        let profile = self.add("IFCARBITRARYCLOSEDPROFILEDEF", &format!(".AREA.,$,{poly}"));
        let o = self.point3([0, 0, 0]);
        let position = self.add("IFCAXIS2PLACEMENT3D", &format!("{o},$,$"));
        let up = self.dir(0, 0, 1);
        let solid = self.add(
            "IFCEXTRUDEDAREASOLID",
            &format!("{profile},{position},{up},{}", mm(depth)),
        );
        self.add(
            "IFCSHAPEREPRESENTATION",
            &format!("{context},'Body','SweptSolid',({solid})"),
        )
    }

    fn shape(&mut self, representations: &[Ref]) -> Ref {
        self.add(
            "IFCPRODUCTDEFINITIONSHAPE",
            &format!("$,$,{}", refs(representations)),
        )
    }

    fn property_set(&mut self, owner: Uuid, name: &str, props: &[(String, Val)]) -> Ref {
        let list: Vec<Ref> = props
            .iter()
            .map(|(k, v)| {
                self.add(
                    "IFCPROPERTYSINGLEVALUE",
                    &format!("{},$,{},$", string(k), v.step()),
                )
            })
            .collect();
        let guid = Uuid::derive(owner, "ifc", &format!("pset-{name}")).global_id();
        self.add(
            "IFCPROPERTYSET",
            &format!("'{guid}',$,{},$,{}", string(name), refs(&list)),
        )
    }

    /// A relationship with the GlobalId derived from `owner` and `slot`;
    /// `tail` holds its attributes after the four common ones.
    fn relation(&mut self, name: &str, owner: Uuid, slot: &str, tail: &str) -> Ref {
        let guid = Uuid::derive(owner, "ifc", slot).global_id();
        self.add(name, &format!("'{guid}',$,$,$,{tail}"))
    }

    fn describe(&mut self, owner: Uuid, objects: &[Ref], set: Ref) {
        self.relation(
            "IFCRELDEFINESBYPROPERTIES",
            owner,
            "props",
            &format!("{},{set}", refs(objects)),
        );
    }
}

/// What the openings of a wall need to know about it.
struct WallInfo {
    entity: Ref,
    placement: Ref,
    /// Along-axis coordinate of node_a and the sign of the wall's direction.
    along_origin: i128,
    along_sign: i128,
    /// Absolute elevation of its base.
    base: i128,
    /// The wall's extent across its axis in its own frame.
    across: (i128, i128),
    label: String,
}

/// The IFC4 text of `document`, which should be derived (solved).
pub fn write_ifc(document: &Document) -> Result<String, IfcError> {
    check_document_limit(document).map_err(IfcError::Limit)?;
    let proposed = proposed_items(document).map_err(IfcError::Canonical)?;
    let geometry = wall_geometry(document).map_err(IfcError::Geometry)?;
    let profiles = wall_profiles(document).map_err(IfcError::Geometry)?;
    let mut s = Step {
        lines: Vec::new(),
        dirs: BTreeMap::new(),
    };

    // Context and units.
    let origin = s.point3([0, 0, 0]);
    let up = s.dir(0, 0, 1);
    let east = s.dir(1, 0, 0);
    let world = s.add("IFCAXIS2PLACEMENT3D", &format!("{origin},{up},{east}"));
    let context = s.add(
        "IFCGEOMETRICREPRESENTATIONCONTEXT",
        &format!("$,'Model',3,1.E-05,{world},$"),
    );
    let body_context = s.add(
        "IFCGEOMETRICREPRESENTATIONSUBCONTEXT",
        &format!("'Body','Model',*,*,*,*,{context},$,.MODEL_VIEW.,$"),
    );
    let axis_context = s.add(
        "IFCGEOMETRICREPRESENTATIONSUBCONTEXT",
        &format!("'Axis','Model',*,*,*,*,{context},$,.GRAPH_VIEW.,$"),
    );
    let units: Vec<Ref> = [
        (".LENGTHUNIT.", ".MILLI.", ".METRE."),
        (".AREAUNIT.", "$", ".SQUARE_METRE."),
        (".VOLUMEUNIT.", "$", ".CUBIC_METRE."),
        (".PLANEANGLEUNIT.", "$", ".RADIAN."),
    ]
    .into_iter()
    .map(|(kind, prefix, name)| s.add("IFCSIUNIT", &format!("*,{kind},{prefix},{name}")))
    .collect();
    let unit_assignment = s.add("IFCUNITASSIGNMENT", &refs(&units));

    // Spatial structure.
    let project_id = document.project.id;
    let project = s.add(
        "IFCPROJECT",
        &format!(
            "'{}',$,{},$,$,$,$,({context}),{unit_assignment}",
            project_id.global_id(),
            string(&document.project.name)
        ),
    );
    let site_id = Uuid::derive(project_id, "ifc", "site");
    let site_placement = s.placement(None, [0, 0, 0], (1, 0));
    let site = s.add(
        "IFCSITE",
        &format!(
            "'{}',$,'Site',$,$,{site_placement},$,$,.ELEMENT.,$,$,$,$,$",
            site_id.global_id()
        ),
    );
    let building_placement = s.placement(Some(site_placement), [0, 0, 0], (1, 0));
    let building = s.add(
        "IFCBUILDING",
        &format!(
            "'{}',$,{},$,$,{building_placement},$,$,.ELEMENT.,$,$,$",
            document.building.id.global_id(),
            string(&document.building.name)
        ),
    );
    s.relation(
        "IFCRELAGGREGATES",
        project_id,
        "aggregates-site",
        &format!("{project},({site})"),
    );
    s.relation(
        "IFCRELAGGREGATES",
        site_id,
        "aggregates-building",
        &format!("{site},({building})"),
    );
    let mut storeys: BTreeMap<Uuid, (Ref, Ref, i128)> = BTreeMap::new();
    for (id, st) in &document.storeys {
        let elevation = n(st.elevation.value);
        let placement = s.placement(Some(building_placement), [0, 0, elevation], (1, 0));
        let r = s.add(
            "IFCBUILDINGSTOREY",
            &format!(
                "'{}',$,{},$,$,{placement},$,$,.ELEMENT.,{}",
                id.global_id(),
                string(&st.name),
                mm(elevation)
            ),
        );
        storeys.insert(*id, (r, placement, elevation));
    }
    if !storeys.is_empty() {
        let list: Vec<Ref> = storeys.values().map(|v| v.0).collect();
        s.relation(
            "IFCRELAGGREGATES",
            document.building.id,
            "aggregates-storeys",
            &format!("{building},{}", refs(&list)),
        );
    }
    let storey_of = |id: Uuid, owner: Uuid| {
        storeys
            .get(&id)
            .copied()
            .ok_or(IfcError::UnknownEntity(owner))
    };

    // Materials and layer sets.
    let mut material_refs: BTreeMap<Uuid, Ref> = BTreeMap::new();
    for (id, m) in &document.materials {
        let r = s.add("IFCMATERIAL", &format!("{},$,$", string(&m.name)));
        material_refs.insert(*id, r);
    }
    let mut layer_sets: BTreeMap<Uuid, Ref> = BTreeMap::new();
    for (id, set) in &document.layer_sets {
        let mut layers = Vec::new();
        for layer in &set.layers {
            let material = material_refs
                .get(&layer.material)
                .ok_or(IfcError::UnknownEntity(layer.material))?;
            let category = if layer.core { "'core'" } else { "$" };
            layers.push(s.add(
                "IFCMATERIALLAYER",
                &format!(
                    "{material},{},.F.,$,$,{category},$",
                    mm(n(layer.thickness.value))
                ),
            ));
        }
        let r = s.add(
            "IFCMATERIALLAYERSET",
            &format!("{},{},$", refs(&layers), string(&set.name)),
        );
        layer_sets.insert(*id, r);
    }

    let mut contained: BTreeMap<Uuid, Vec<Ref>> = BTreeMap::new();

    // Walls.
    let mut walls: BTreeMap<Uuid, WallInfo> = BTreeMap::new();
    for (id, w) in &document.walls {
        let (_, storey_placement, storey_elevation) = storey_of(w.storey, *id)?;
        let (Some(g), Some(p)) = (geometry.get(id), profiles.get(id)) else {
            return Err(IfcError::UnknownEntity(*id));
        };
        let (Some(a), Some(b)) = (document.nodes.get(&w.node_a), document.nodes.get(&w.node_b))
        else {
            return Err(IfcError::UnknownEntity(*id));
        };
        let set = layer_sets
            .get(&w.layer_set)
            .ok_or(IfcError::UnknownEntity(w.layer_set))?;
        let (dx, dy) = unit(w.direction);
        let (lx, ly) = (-dy, dx);
        let (ax, ay) = (n(a.x), n(a.y));
        let local = |p: &archviz_core::Point| {
            let (px, py) = (n(p.x) - ax, n(p.y) - ay);
            (px * dx + py * dy, px * lx + py * ly)
        };
        let outline: Vec<(i128, i128)> = g.footprint.iter().map(local).collect();
        let (Some(lo), Some(hi)) = (
            outline.iter().map(|q| q.1).min(),
            outline.iter().map(|q| q.1).max(),
        ) else {
            return Err(IfcError::UnknownEntity(*id));
        };
        let (base, top) = (n(p.base), n(p.top));
        if top <= base {
            return Err(IfcError::Geometry(GeometryError::BadWall { wall: *id }));
        }
        let length = {
            let (bx, by) = (n(b.x) - ax, n(b.y) - ay);
            (bx * dx + by * dy).abs()
        };
        let base_above_storey = base - storey_elevation;
        let placement = s.placement(
            Some(storey_placement),
            [ax, ay, base_above_storey],
            (dx, dy),
        );
        let body = s.body(body_context, &outline, top - base);
        let (p0, p1) = (s.point2((0, 0)), s.point2((length, 0)));
        let axis_line = s.add("IFCPOLYLINE", &refs(&[p0, p1]));
        let axis = s.add(
            "IFCSHAPEREPRESENTATION",
            &format!("{axis_context},'Axis','Curve2D',({axis_line})"),
        );
        let shape = s.shape(&[axis, body]);
        let wall = s.add(
            "IFCWALL",
            &format!(
                "'{}',$,{},$,$,{placement},{shape},$,.STANDARD.",
                id.global_id(),
                string(&w.label.to_string())
            ),
        );
        contained.entry(w.storey).or_default().push(wall);
        let usage = s.add(
            "IFCMATERIALLAYERSETUSAGE",
            &format!("{set},.AXIS2.,.NEGATIVE.,{},$", mm(n(w.left_extent.value))),
        );
        s.relation(
            "IFCRELASSOCIATESMATERIAL",
            *id,
            "material",
            &format!("({wall}),{usage}"),
        );
        let pset = s.property_set(
            *id,
            "ArchViz_Wall",
            &[
                ("Label".into(), Val::Label(w.label.to_string())),
                ("Function".into(), Val::Label(word(&w.function))),
                (
                    "JoinPriority".into(),
                    Val::Integer(i64::from(w.join_priority)),
                ),
            ],
        );
        s.describe(*id, &[wall], pset);
        walls.insert(
            *id,
            WallInfo {
                entity: wall,
                placement,
                along_origin: if dx != 0 { ax } else { ay },
                along_sign: dx + dy,
                base,
                across: (lo, hi),
                label: w.label.to_string(),
            },
        );
    }

    // Openings, doors and windows.
    for (id, o) in &document.openings {
        let host = walls.get(&o.host).ok_or(IfcError::UnknownEntity(o.host))?;
        let storey = document
            .walls
            .get(&o.host)
            .map(|w| w.storey)
            .ok_or(IfcError::UnknownEntity(o.host))?;
        let void = profiles
            .get(&o.host)
            .and_then(|p| p.voids.iter().find(|v| v.opening == *id))
            .ok_or(IfcError::UnknownEntity(*id))?;
        let along = |c: Length| (n(c) - host.along_origin) * host.along_sign;
        let (u0, u1) = (along(void.start), along(void.end));
        let (u_lo, u_hi) = (u0.min(u1), u0.max(u1));
        let (sill, head) = (n(void.sill), n(void.head));
        let z = sill - host.base;
        let (v_lo, v_hi) = host.across;
        let kind_name = match o.kind {
            OpeningKind::Opening => "Opening",
            OpeningKind::Door => "Door",
            OpeningKind::Window => "Window",
        };
        let name = string(&format!("{kind_name} in {}", host.label));
        let rect = |v0: i128, v1: i128| [(u_lo, v0), (u_hi, v0), (u_hi, v1), (u_lo, v1)];
        let placement = s.placement(Some(host.placement), [0, 0, z], (1, 0));
        let cut = s.body(body_context, &rect(v_lo, v_hi), head - sill);
        let shape = s.shape(&[cut]);
        let opening = s.add(
            "IFCOPENINGELEMENT",
            &format!(
                "'{}',$,{name},$,$,{placement},{shape},$,.OPENING.",
                id.global_id()
            ),
        );
        s.relation(
            "IFCRELVOIDSELEMENT",
            *id,
            "voids",
            &format!("{},{opening}", host.entity),
        );
        let mut objects = vec![opening];
        if o.kind != OpeningKind::Opening {
            let thickness = i128::from(if o.kind == OpeningKind::Door {
                DOOR_THICKNESS
            } else {
                WINDOW_THICKNESS
            });
            let c0 = v_lo + (v_hi - v_lo - thickness) / 2;
            let panel_placement = s.placement(Some(host.placement), [0, 0, z], (1, 0));
            let panel = s.body(body_context, &rect(c0, c0 + thickness), head - sill);
            let panel_shape = s.shape(&[panel]);
            let filler_id = Uuid::derive(*id, "ifc", "filling");
            let (entity, tail) = if o.kind == OpeningKind::Door {
                ("IFCDOOR", ".DOOR.,.NOTDEFINED.,$")
            } else {
                ("IFCWINDOW", ".WINDOW.,.NOTDEFINED.,$")
            };
            let filler = s.add(
                entity,
                &format!(
                    "'{}',$,{name},$,$,{panel_placement},{panel_shape},$,{},{},{tail}",
                    filler_id.global_id(),
                    mm(n(o.height.value)),
                    mm(n(o.width.value)),
                ),
            );
            s.relation(
                "IFCRELFILLSELEMENT",
                *id,
                "fills",
                &format!("{opening},{filler}"),
            );
            contained.entry(storey).or_default().push(filler);
            objects.push(filler);
        }
        let pset = s.property_set(
            *id,
            "ArchViz_Opening",
            &[
                ("Kind".into(), Val::Label(word(&o.kind))),
                ("Width".into(), Val::Length(n(o.width.value))),
                ("Height".into(), Val::Length(n(o.height.value))),
                ("Sill".into(), Val::Length(n(o.sill.value))),
            ],
        );
        s.describe(*id, &objects, pset);
    }

    // Spaces.
    let mut spaces: BTreeMap<Uuid, Vec<Ref>> = BTreeMap::new();
    for (id, sp) in &document.spaces {
        let (_, storey_placement, _) = storey_of(sp.storey, *id)?;
        if sp.boundary.len() < 3 {
            return Err(IfcError::UnknownEntity(*id));
        }
        let height = document
            .storeys
            .get(&sp.storey)
            .map(|st| n(st.default_ceiling_height.value))
            .ok_or(IfcError::UnknownEntity(*id))?;
        let outline: Vec<(i128, i128)> = sp.boundary.iter().map(|p| (n(p.x), n(p.y))).collect();
        let placement = s.placement(Some(storey_placement), [0, 0, 0], (1, 0));
        let body = s.body(body_context, &outline, height);
        let shape = s.shape(&[body]);
        let space = s.add(
            "IFCSPACE",
            &format!(
                "'{}',$,{},$,$,{placement},{shape},$,.ELEMENT.,.SPACE.,$",
                id.global_id(),
                string(&sp.name)
            ),
        );
        spaces.entry(sp.storey).or_default().push(space);
        let mut props = Vec::new();
        for (name, finish) in [
            ("FloorFinish", sp.finishes.floor),
            ("WallFinish", sp.finishes.walls),
            ("CeilingFinish", sp.finishes.ceiling),
        ] {
            if let Some(m) = finish.and_then(|m| document.materials.get(&m)) {
                props.push((name.to_string(), Val::Label(m.name.clone())));
            }
        }
        if !props.is_empty() {
            let pset = s.property_set(*id, "ArchViz_Space", &props);
            s.describe(*id, &[space], pset);
        }
    }
    for (storey, list) in &spaces {
        let (r, _, _) = storey_of(*storey, *storey)?;
        s.relation(
            "IFCRELAGGREGATES",
            *storey,
            "aggregates-spaces",
            &format!("{r},{}", refs(list)),
        );
    }

    // Element types and occurrences.
    let mut types: BTreeMap<Uuid, Ref> = BTreeMap::new();
    for (id, t) in &document.element_types {
        let d = &t.declared_dimensions;
        let sets = s.property_set(
            *id,
            "ArchViz_Type",
            &[
                ("Fidelity".into(), Val::Label(word(&t.fidelity))),
                ("Authority".into(), Val::Label(word(&d.authority))),
                ("Width".into(), Val::Length(n(d.width))),
                ("Depth".into(), Val::Length(n(d.depth))),
                ("Height".into(), Val::Length(n(d.height))),
                ("Source".into(), Val::Text(t.source.clone())),
                ("License".into(), Val::Label(t.license.clone())),
            ],
        );
        let mut psets = vec![sets];
        if !t.properties.is_empty() {
            let props: Vec<(String, Val)> = t
                .properties
                .iter()
                .map(|(k, v)| {
                    let v = match v {
                        PropertyValue::String(s) => Val::Label(s.clone()),
                        PropertyValue::Integer(i) => Val::Integer(*i),
                        PropertyValue::Boolean(b) => Val::Boolean(*b),
                        PropertyValue::Length(l) => Val::Length(n(*l)),
                    };
                    (k.clone(), v)
                })
                .collect();
            psets.push(s.property_set(*id, "ArchViz_Properties", &props));
        }
        let r = s.add(
            "IFCBUILDINGELEMENTPROXYTYPE",
            &format!(
                "'{}',$,{},$,$,{},$,$,$,.NOTDEFINED.",
                id.global_id(),
                string(&t.name),
                refs(&psets)
            ),
        );
        types.insert(*id, r);
    }
    let mut typed: BTreeMap<Uuid, Vec<Ref>> = BTreeMap::new();
    for (id, o) in &document.occurrences {
        let (_, storey_placement, storey_elevation) = storey_of(o.storey, *id)?;
        let kind = document
            .element_types
            .get(&o.element_type)
            .ok_or(IfcError::UnknownEntity(o.element_type))?;
        let rect = footprint(document, *id).map_err(IfcError::Geometry)?;
        let (bottom, top) = height_range(document, *id).map_err(IfcError::Geometry)?;
        let (min_x, min_y) = (n(rect.min.x), n(rect.min.y));
        let (w, d) = (n(rect.max.x) - min_x, n(rect.max.y) - min_y);
        let placement = s.placement(
            Some(storey_placement),
            [min_x, min_y, n(bottom) - storey_elevation],
            (1, 0),
        );
        let body = s.body(
            body_context,
            &[(0, 0), (w, 0), (w, d), (0, d)],
            n(top) - n(bottom),
        );
        let shape = s.shape(&[body]);
        let proxy = s.add(
            "IFCBUILDINGELEMENTPROXY",
            &format!(
                "'{}',$,{},$,{},{placement},{shape},$,.NOTDEFINED.",
                id.global_id(),
                string(&o.label.to_string()),
                string(&kind.name)
            ),
        );
        contained.entry(o.storey).or_default().push(proxy);
        typed.entry(o.element_type).or_default().push(proxy);
        let mut props = vec![
            ("Label".to_string(), Val::Label(o.label.to_string())),
            ("Fixed".into(), Val::Boolean(o.fixed)),
            ("OverlapAllowed".into(), Val::Boolean(o.overlap_allowed)),
            (
                "Placement".into(),
                Val::Label(
                    match &o.placement {
                        Placement::Floor { .. } => "floor",
                        Placement::WallMounted { .. } => "wall_mounted",
                        Placement::CeilingMounted { .. } => "ceiling_mounted",
                    }
                    .to_string(),
                ),
            ),
        ];
        if let Some(light) = &o.light {
            props.push(("LightKind".into(), Val::Label(word(&light.kind))));
            props.push(("Lumens".into(), Val::Integer(i64::from(light.lumens.value))));
            props.push((
                "ColorTemperatureKelvin".into(),
                Val::Integer(i64::from(light.kelvin.value)),
            ));
        }
        let pset = s.property_set(*id, "ArchViz_Occurrence", &props);
        s.describe(*id, &[proxy], pset);
    }
    for (type_id, list) in &typed {
        let r = types
            .get(type_id)
            .ok_or(IfcError::UnknownEntity(*type_id))?;
        s.relation(
            "IFCRELDEFINESBYTYPE",
            *type_id,
            "defines-by-type",
            &format!("{},{r}", refs(list)),
        );
    }

    // Containment in the storeys.
    for (storey, list) in &contained {
        let (r, _, _) = storey_of(*storey, *storey)?;
        s.relation(
            "IFCRELCONTAINEDINSPATIALSTRUCTURE",
            *storey,
            "contains",
            &format!("{},{r}", refs(list)),
        );
    }

    // Spec 7.4: a provisional model lists its Proposed items.
    if !proposed.is_empty() {
        let props: Vec<(String, Val)> = proposed
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let who = item
                    .label
                    .clone()
                    .unwrap_or_else(|| item.entity.to_string());
                let value = item
                    .proposed_display
                    .as_ref()
                    .map_or(String::new(), |d| format!(" = {d}"));
                (
                    format!("{:03}", i + 1),
                    Val::Text(format!("{} {who} {}{value}", item.collection, item.field)),
                )
            })
            .collect();
        let pset = s.property_set(project_id, "ArchViz_Proposed", &props);
        s.describe(project_id, &[project], pset);
    }

    let mut out = String::from(
        "ISO-10303-21;\nHEADER;\n\
         FILE_DESCRIPTION(('ViewDefinition [ReferenceView_V1.2]'),'2;1');\n\
         FILE_NAME('model.ifc','1970-01-01T00:00:00',(''),(''),'archviz','archviz-export','');\n\
         FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n",
    );
    for line in &s.lines {
        out.push_str(line);
        out.push('\n');
    }
    out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    Ok(out)
}

#[cfg(test)]
mod tests;
