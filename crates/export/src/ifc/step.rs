//! The STEP file under construction.

use super::*;

/// The STEP file under construction.
pub(super) struct Step {
    pub(super) lines: Vec<String>,
    pub(super) dirs: BTreeMap<(i8, i8, i8), Ref>,
}

impl Step {
    pub(super) fn add(&mut self, name: &str, args: &str) -> Ref {
        self.lines
            .push(format!("#{}={name}({args});", self.lines.len() + 1));
        Ref(self.lines.len())
    }

    pub(super) fn point3(&mut self, p: [i128; 3]) -> Ref {
        self.add(
            "IFCCARTESIANPOINT",
            &format!("({},{},{})", mm(p[0]), mm(p[1]), mm(p[2])),
        )
    }

    pub(super) fn point2(&mut self, p: (i128, i128)) -> Ref {
        self.add("IFCCARTESIANPOINT", &format!("({},{})", mm(p.0), mm(p.1)))
    }

    /// A shared unit direction.
    pub(super) fn dir(&mut self, x: i8, y: i8, z: i8) -> Ref {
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
    pub(super) fn placement(
        &mut self,
        parent: Option<Ref>,
        origin: [i128; 3],
        x: (i128, i128),
    ) -> Ref {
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
    pub(super) fn body(&mut self, context: Ref, outline: &[(i128, i128)], depth: i128) -> Ref {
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

    pub(super) fn shape(&mut self, representations: &[Ref]) -> Ref {
        self.add(
            "IFCPRODUCTDEFINITIONSHAPE",
            &format!("$,$,{}", refs(representations)),
        )
    }

    pub(super) fn property_set(&mut self, owner: Uuid, name: &str, props: &[(String, Val)]) -> Ref {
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
    pub(super) fn relation(&mut self, name: &str, owner: Uuid, slot: &str, tail: &str) -> Ref {
        let guid = Uuid::derive(owner, "ifc", slot).global_id();
        self.add(name, &format!("'{guid}',$,$,$,{tail}"))
    }

    pub(super) fn describe(&mut self, owner: Uuid, objects: &[Ref], set: Ref) {
        self.relation(
            "IFCRELDEFINESBYPROPERTIES",
            owner,
            "props",
            &format!("{},{set}", refs(objects)),
        );
    }
}

/// What the openings of a wall need to know about it.
pub(super) struct WallInfo {
    pub(super) entity: Ref,
    pub(super) placement: Ref,
    /// Along-axis coordinate of node_a and the sign of the wall's direction.
    pub(super) along_origin: i128,
    pub(super) along_sign: i128,
    /// Absolute elevation of its base.
    pub(super) base: i128,
    /// The wall's extent across its axis in its own frame.
    pub(super) across: (i128, i128),
    pub(super) label: String,
}
