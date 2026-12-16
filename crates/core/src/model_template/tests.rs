use super::*;
use crate::document::Authority;
use crate::items::proxy_box;

fn len(nm: i64) -> Length {
    Length::from_nanometers(nm)
}

const IN: i64 = 25_400_000;

fn every_template() -> Vec<Template> {
    let (width, depth, height) = (len(48 * IN), len(24 * IN), len(36 * IN));
    vec![
        Template::Desk {
            width,
            depth,
            height,
            top_thickness: len(IN),
            leg_side: len(2 * IN),
        },
        Template::ShelvingUnit {
            width,
            depth,
            height,
            panel_thickness: len(IN),
            shelf_count: 4,
        },
        Template::Workbench {
            width,
            depth,
            height,
            top_thickness: len(IN),
            leg_side: len(2 * IN),
            lower_shelf_height: len(6 * IN),
        },
        Template::Toolbox {
            width,
            depth,
            height,
            lid_height: len(4 * IN),
        },
        Template::MachineBox {
            width,
            depth,
            height,
            label: "Mill".into(),
        },
    ]
}

#[test]
fn every_template_is_rebuilt_from_its_element_type() {
    for t in every_template() {
        let ty = t.element_type("x", Authority::UserStatedExact).unwrap();
        assert_eq!(Template::from_element_type(&ty), Some(t));
    }
}

#[test]
fn a_type_that_is_not_a_template_is_not_one() {
    let plain = proxy_box("b", len(IN), len(IN), len(IN), Authority::UserStatedExact);
    assert_eq!(Template::from_element_type(&plain), None);
    let mut modeled = every_template()[0]
        .element_type("x", Authority::UserStatedExact)
        .unwrap();
    modeled.model = Some(crate::identity::Uuid::from_bytes([1; 16]));
    assert_eq!(Template::from_element_type(&modeled), None);
}

#[test]
fn a_template_is_stored_with_flat_normals_and_its_declared_bounds() {
    for t in every_template() {
        let mesh = t.mesh().unwrap();
        let stored = template_model(&mesh);
        assert_eq!(stored.extents(), Some(t.dimensions()), "{}", t.kind_name());
        let [p] = &stored.primitives[..] else {
            panic!("one material")
        };
        assert_eq!(p.indices.len(), mesh.triangles.len() * 3);
        assert!(p.material.textures.is_empty());
        assert!(p.normals.iter().all(|n| {
            n.iter().filter(|v| **v != 0).count() == 1
                && n.iter().map(|v| v.abs()).sum::<i32>() == 1_000_000
        }));
        assert_eq!(p.uvs.len(), p.positions.len());
    }
}
