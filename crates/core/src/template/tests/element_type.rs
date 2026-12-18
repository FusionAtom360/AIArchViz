//! The element type a template produces.

use super::*;

#[test]
fn the_element_type_carries_the_declared_dimensions_and_the_parameters() {
    for (name, t) in all() {
        let e = t.element_type("Thing", Authority::UserStatedExact).unwrap();
        let [w, d, h] = t.dimensions();
        assert_eq!(e.declared_dimensions.width, w);
        assert_eq!(e.declared_dimensions.depth, d);
        assert_eq!(e.declared_dimensions.height, h);
        assert_eq!(e.declared_dimensions.authority, Authority::UserStatedExact);
        assert_eq!(e.fidelity, Fidelity::Proxy);
        assert_eq!(e.model, None);
        assert_eq!(e.source, format!("parametric template: {name}"));
        assert_eq!(e.license, "n/a");
        assert_eq!(e.name, "Thing");
        assert_eq!(
            e.properties.get("template"),
            Some(&PropertyValue::String(name.to_string()))
        );
    }
    let e = desk()
        .element_type("Desk", Authority::ProposedDefault)
        .unwrap();
    assert_eq!(
        e.properties.get("top_thickness"),
        Some(&PropertyValue::Length(inches(1)))
    );
    assert_eq!(
        e.properties.get("leg_side"),
        Some(&PropertyValue::Length(inches(2)))
    );
    let e = shelving()
        .element_type("S", Authority::ProposedDefault)
        .unwrap();
    assert_eq!(
        e.properties.get("shelf_count"),
        Some(&PropertyValue::Integer(5))
    );
    let e = machine()
        .element_type("M", Authority::ProposedDefault)
        .unwrap();
    assert_eq!(
        e.properties.get("label"),
        Some(&PropertyValue::String("Press 1".into()))
    );
}
