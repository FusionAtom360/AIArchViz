//! What an element type with no model file of its own looks like (T-573): its
//! template, its light fixture, or a box of its declared size, in the stored
//! GLB form the Scene Package writes (Q-146). The app draws its thumbnail
//! from it.

use archviz_core::{ElementType, Fixture, Template, template_model};

use crate::model_glb::{write_model_glb, write_named_model_glb};

/// The stored model of `t`; None when its dimensions make no mesh.
pub fn type_model_glb(t: &ElementType) -> Option<Vec<u8>> {
    if let Some(fixture) = Fixture::from_element_type(t) {
        let model = fixture.model().ok()?;
        return write_named_model_glb(&model.stored(), &model.slot_names()).ok();
    }
    let d = &t.declared_dimensions;
    let template = Template::from_element_type(t).unwrap_or_else(|| Template::MachineBox {
        width: d.width,
        depth: d.depth,
        height: d.height,
        label: "box".to_string(),
    });
    let mesh = template.mesh().ok()?;
    write_model_glb(&template_model(&mesh)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read_model_mesh;
    use archviz_core::{Authority, Length};

    #[test]
    fn a_fixture_and_a_plain_box_each_have_a_stored_model() -> Result<(), String> {
        let feet = |n: i64| Length::from_nanometers(n * 304_800_000);
        let strip = Fixture::fluorescent(2, feet(4), feet(0)).map_err(|e| e.to_string())?;
        let mut t = strip
            .element_type("strip", Authority::ProposedDefault)
            .map_err(|e| e.to_string())?;
        for _ in 0..2 {
            let bytes = type_model_glb(&t).ok_or("no model")?;
            assert!(read_model_mesh(&bytes).is_some_and(|m| !m.is_empty()));
            assert_eq!(type_model_glb(&t), Some(bytes));
            t.source = "a plain box now".to_string();
        }
        Ok(())
    }
}
