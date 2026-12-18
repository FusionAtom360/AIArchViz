//! Material slots and purity of a roof edit.

use super::*;

/// T-510b, DEC-50: the roof's materials alone are replaced.
#[test]
fn material_slots_alone_change_only_the_materials() -> Result<(), String> {
    let doc = under_a_roof()?;
    let [(gypsum, _), _] = crate::create::catalog_materials(doc.project.id);
    let slots = std::collections::BTreeMap::from([("roof".to_string(), gypsum)]);
    let after = apply(
        &doc,
        &cmd(
            1,
            Action::SetRoof(SetRoof {
                material_slots: Some(slots.clone()),
                ..none()
            }),
        ),
    )
    .map_err(|e| format!("{e:?}"))?;
    assert!(after.materials.contains_key(&gypsum));
    let mut expect = doc.roofs[&ROOF].clone();
    expect.material_slots = slots;
    assert_eq!(after.roofs[&ROOF], expect);
    let unknown = std::collections::BTreeMap::from([("roof".to_string(), ROOF)]);
    assert_eq!(
        apply(
            &doc,
            &cmd(
                1,
                Action::SetRoof(SetRoof {
                    material_slots: Some(unknown),
                    ..none()
                }),
            ),
        )
        .err(),
        Some(crate::command::CommandError::UnknownEntity(ROOF))
    );
    Ok(())
}

#[test]
fn apply_alone_is_pure() -> Result<(), String> {
    let doc = under_a_roof()?;
    let a = apply(
        &doc,
        &cmd(
            1,
            Action::SetRoof(SetRoof {
                thickness: Some(inches(9)),
                ..none()
            }),
        ),
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_ne!(bytes(&a), bytes(&doc));
    Ok(())
}
