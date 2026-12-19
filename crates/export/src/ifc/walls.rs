//! Walls and the openings, doors and windows in them.

use super::*;

pub(super) fn walls(
    s: &mut Step,
    document: &Document,
    sp: &Spatial,
    geometry: &BTreeMap<Uuid, WallGeometry>,
    profiles: &BTreeMap<Uuid, WallProfile>,
    layer_sets: &BTreeMap<Uuid, Ref>,
    contained: &mut BTreeMap<Uuid, Vec<Ref>>,
) -> Result<BTreeMap<Uuid, WallInfo>, IfcError> {
    let (body_context, axis_context) = (sp.body_context, sp.axis_context);
    let storey_of = |id, owner| sp.storey_of(id, owner);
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
    Ok(walls)
}

pub(super) fn openings(
    s: &mut Step,
    document: &Document,
    sp: &Spatial,
    profiles: &BTreeMap<Uuid, WallProfile>,
    walls: &BTreeMap<Uuid, WallInfo>,
    contained: &mut BTreeMap<Uuid, Vec<Ref>>,
) -> Result<(), IfcError> {
    let body_context = sp.body_context;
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
    Ok(())
}
