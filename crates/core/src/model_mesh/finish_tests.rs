use super::*;

const TRIANGLE: &str = "v 0 0 0 0 0 1\nv 1 0 0 0 0 1\nv 0 1 1 0 0 1\n";

fn parse(lines: &str) -> Result<ParsedModel, MeshError> {
    parse_model_text(format!("m 1 1 1 0 0\n{lines}{TRIANGLE}").as_bytes())
}

fn material(lines: &str) -> ModelMaterial {
    let images = [ContentHash::from_digest([7; 32])];
    let (stored, _) = parse(lines).unwrap().store(None, &images).unwrap();
    stored.primitives[0].material.clone()
}

#[test]
fn a_material_is_opaque_and_dark_unless_the_text_says_otherwise() {
    let m = material("");
    assert_eq!(m.emission, None);
    assert_eq!(m.alpha, ModelAlpha::Opaque);
}

#[test]
fn an_emission_keeps_its_color_strength_and_map() {
    let m = material("e 1 0.500000 0 4.500000\nt emissive 0\n");
    assert_eq!(
        m.emission,
        Some(ModelEmission {
            color: [1_000_000, 500_000, 0],
            strength: 4_500_000,
        })
    );
    assert!(m.textures.contains_key(&ModelTextureSlot::Emissive));
}

#[test]
fn an_emission_that_gives_no_light_is_none() {
    assert_eq!(material("e 0 0 0 5\n").emission, None);
    assert_eq!(material("e 1 1 1 0\n").emission, None);
}

#[test]
fn an_emission_stronger_than_the_limit_or_below_zero_is_refused() {
    assert!(parse("e 1 1 1 1000\n").is_ok());
    for line in ["e 1 1 1 1000.000001\n", "e 1 1 1 -1\n", "e 1.1 0 0 1\n"] {
        assert!(
            matches!(parse(line), Err(MeshError::OutOfRange { .. })),
            "{line}"
        );
    }
    assert!(matches!(parse("e 1 1 1\n"), Err(MeshError::BadLine { .. })));
}

#[test]
fn a_cut_out_and_a_blend_keep_their_opacity() {
    assert_eq!(
        material("a mask 0.750000 0.500000\n").alpha,
        ModelAlpha::Mask {
            opacity: 750_000,
            cutoff: 500_000
        }
    );
    assert_eq!(
        material("a blend 0.250000\n").alpha,
        ModelAlpha::Blend { opacity: 250_000 }
    );
}

#[test]
fn an_alpha_line_that_is_not_one_is_refused() {
    for line in ["a mask 1\n", "a blend 1 1\n", "a glass 1\n", "a\n"] {
        assert!(
            matches!(parse(line), Err(MeshError::BadLine { .. })),
            "{line}"
        );
    }
    assert!(matches!(
        parse("a blend 2\n"),
        Err(MeshError::OutOfRange { .. })
    ));
}
