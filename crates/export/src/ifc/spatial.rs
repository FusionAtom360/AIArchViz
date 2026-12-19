//! The context, units, spatial structure, materials and layer sets.

use super::*;

/// What every later section needs from the context and the storeys.
pub(super) struct Spatial {
    pub(super) project: Ref,
    pub(super) project_id: Uuid,
    pub(super) body_context: Ref,
    pub(super) axis_context: Ref,
    pub(super) storeys: BTreeMap<Uuid, (Ref, Ref, i128)>,
}

impl Spatial {
    pub(super) fn storey_of(&self, id: Uuid, owner: Uuid) -> Result<(Ref, Ref, i128), IfcError> {
        self.storeys
            .get(&id)
            .copied()
            .ok_or(IfcError::UnknownEntity(owner))
    }
}

pub(super) fn spatial(s: &mut Step, document: &Document) -> Spatial {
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
    Spatial {
        project,
        project_id,
        body_context,
        axis_context,
        storeys,
    }
}

pub(super) fn layer_sets(
    s: &mut Step,
    document: &Document,
) -> Result<BTreeMap<Uuid, Ref>, IfcError> {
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
    Ok(layer_sets)
}
