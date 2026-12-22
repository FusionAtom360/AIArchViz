//! The catalog's light fixtures (T-560), offered in the type popup before
//! the project has a type for them, as the catalog's materials are. Until
//! one is used it goes by an id of its own, derived from the project.

use archviz_core::{
    Action, Authority, CreateElementType, Document, ElementType, Fixture, Length, Uuid,
};

const INCH: i64 = 25_400_000;

fn inches(n: i64) -> Length {
    Length::from_nanometers(n * INCH)
}

/// The cans, then the surface-mounted strips, with their names.
fn fixtures() -> Vec<(String, Fixture)> {
    let mut out = Vec::new();
    for across in [4, 5, 6] {
        if let Ok(f) = Fixture::can_light(inches(across)) {
            out.push((format!("{across} in can light"), f));
        }
    }
    for feet in [2, 4, 8] {
        for tubes in [1, 2, 4] {
            if let Ok(f) = Fixture::fluorescent(tubes, inches(feet * 12), inches(0)) {
                let s = if tubes == 1 { "" } else { "s" };
                out.push((format!("Fluorescent strip, {tubes} tube{s}, {feet} ft"), f));
            }
        }
    }
    out
}

/// Whether `a` and `b` are the same fixture, whatever each is called.
fn same(a: &ElementType, b: &ElementType) -> bool {
    let size = |t: &ElementType| {
        let d = &t.declared_dimensions;
        (d.width, d.depth, d.height)
    };
    a.source == b.source && a.properties == b.properties && size(a) == size(b)
}

fn all(project: Uuid) -> impl Iterator<Item = (Uuid, ElementType)> {
    fixtures().into_iter().filter_map(move |(name, fixture)| {
        let t = fixture
            .element_type(&name, Authority::ProposedDefault)
            .ok()?;
        Some((Uuid::derive(project, "catalog fixture", &name), t))
    })
}

/// The catalog's fixtures the project has no type for.
pub(crate) fn unmade(doc: &Document) -> Vec<(Uuid, ElementType)> {
    all(doc.project.id)
        .filter(|(_, t)| !doc.element_types.values().any(|own| same(own, t)))
        .collect()
}

/// A type the popup may hand back.
pub(crate) struct Chosen {
    /// The project's id, or the catalog's while the project has no type.
    pub(crate) id: Uuid,
    pub(crate) kind: ElementType,
    /// The project has no type for it yet: using it makes one.
    pub(crate) unmade: bool,
}

/// What `id` names: a type of the project, or a catalog fixture (answered
/// by the project's type for it once there is one).
pub(crate) fn lookup(doc: &Document, id: Uuid) -> Option<Chosen> {
    if let Some(t) = doc.element_types.get(&id) {
        return Some(Chosen {
            id,
            kind: t.clone(),
            unmade: false,
        });
    }
    let (_, listed) = all(doc.project.id).find(|(own, _)| *own == id)?;
    let made = doc.element_types.iter().find(|(_, t)| same(t, &listed));
    Some(match made {
        Some((own, t)) => Chosen {
            id: *own,
            kind: t.clone(),
            unmade: false,
        },
        None => Chosen {
            id,
            kind: listed,
            unmade: true,
        },
    })
}

/// The command that makes the project's type of `t`.
pub(crate) fn create(t: &ElementType) -> Action {
    Action::CreateElementType(CreateElementType {
        name: t.name.clone(),
        declared_dimensions: t.declared_dimensions.clone(),
        fidelity: Some(t.fidelity),
        properties: t.properties.clone(),
        source: t.source.clone(),
        license: t.license.clone(),
    })
}
