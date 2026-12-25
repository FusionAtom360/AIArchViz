//! Spaces, element types, occurrences, containment and the Proposed items.

use super::*;

pub(super) fn spaces(s: &mut Step, document: &Document, sp: &Spatial) -> Result<(), IfcError> {
    let body_context = sp.body_context;
    let storey_of = |id, owner| sp.storey_of(id, owner);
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
    Ok(())
}

pub(super) fn occurrences(
    s: &mut Step,
    document: &Document,
    sp: &Spatial,
    contained: &mut BTreeMap<Uuid, Vec<Ref>>,
) -> Result<(), IfcError> {
    let body_context = sp.body_context;
    let storey_of = |id, owner| sp.storey_of(id, owner);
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
                string(o.name.as_deref().unwrap_or(&kind.name))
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
    Ok(())
}

pub(super) fn containment(
    s: &mut Step,
    sp: &Spatial,
    contained: &BTreeMap<Uuid, Vec<Ref>>,
) -> Result<(), IfcError> {
    let storey_of = |id, owner| sp.storey_of(id, owner);
    for (storey, list) in contained {
        let (r, _, _) = storey_of(*storey, *storey)?;
        s.relation(
            "IFCRELCONTAINEDINSPATIALSTRUCTURE",
            *storey,
            "contains",
            &format!("{},{r}", refs(list)),
        );
    }
    Ok(())
}

/// Spec 7.4: a provisional model lists its Proposed items.
pub(super) fn proposed_set(s: &mut Step, sp: &Spatial, proposed: &[RequiredParameter]) {
    let (project, project_id) = (sp.project, sp.project_id);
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
}
