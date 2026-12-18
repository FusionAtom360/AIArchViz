use super::*;

// Counterpart: equal_ratios_are_a_free_uniform_scale and the normalization
// tests after it.

fn tile(w: i64, h: i64) -> TileSize {
    TileSize {
        width: len(w),
        height: len(h),
        authority: Authority::ManufacturerSpec,
    }
}

const MEAN: [u8; 3] = [120, 80, 40];

#[test]
fn equal_aspects_are_a_free_uniform_scale() {
    // 1024 x 512 over a 4 ft x 2 ft tile, and a square over a square.
    for (px, t) in [
        ([1024, 512], tile(48 * IN, 24 * IN)),
        ([512, 512], tile(IN, IN)),
        ([1024, 128], tile(48 * IN, 6 * IN)),
    ] {
        let d = decide_texture(px, &t, Some(MEAN));
        assert_eq!(
            d,
            TextureDecision::Normalized(TextureScale::Exact),
            "{px:?}"
        );
    }
    assert_eq!(TextureScale::Exact.log_entry([1, 1], &tile(IN, IN)), None);
}

#[test]
fn an_aspect_difference_of_exactly_two_percent_is_permitted_and_logged() {
    // Pixels 1_020_000 x 1_000_000 over a square tile: 1.02 over 1.
    let px = [1_020_000, 1_000_000];
    let t = tile(IN, IN);
    let d = decide_texture(px, &t, Some(MEAN));
    let scale = TextureScale::Logged {
        deviation_ppm: 20_000,
    };
    assert_eq!(d, TextureDecision::Normalized(scale));
    let log = scale.log_entry(px, &t).unwrap_or_default();
    assert!(
        log.contains("aspect") && log.contains("2.0000%") && log.contains("1020000 x 1000000"),
        "{log}"
    );
    // Either axis may be the larger.
    let d = decide_texture([1_000_000, 1_020_000], &t, None);
    assert_eq!(d, TextureDecision::Normalized(scale));
}

#[test]
fn an_aspect_difference_just_beyond_two_percent_downgrades_with_a_base_color_map() {
    let d = decide_texture([1_020_001, 1_000_000], &tile(IN, IN), Some(MEAN));
    assert_eq!(
        d,
        TextureDecision::Downgraded {
            base_color: MEAN,
            deviation_ppm: 20_001
        }
    );
}

#[test]
fn an_aspect_difference_beyond_two_percent_is_rejected_without_a_base_color_map() {
    let d = decide_texture([1_020_001, 1_000_000], &tile(IN, IN), None);
    assert_eq!(
        d,
        TextureDecision::Rejected(TextureError::BeyondTolerance {
            deviation_ppm: 20_001
        })
    );
}

#[test]
fn a_wildly_different_aspect_is_not_normalized() {
    // A square texture on a 2:1 tile.
    let d = decide_texture([512, 512], &tile(2 * IN, IN), Some(MEAN));
    assert!(matches!(d, TextureDecision::Downgraded { .. }), "{d:?}");
}

#[test]
fn a_zero_or_negative_size_is_rejected_even_with_a_base_color_map() {
    let ok = tile(IN, IN);
    for (px, t) in [
        ([0, 512], ok),
        ([512, 0], ok),
        ([512, 512], tile(0, IN)),
        ([512, 512], tile(IN, -1)),
    ] {
        assert_eq!(
            decide_texture(px, &t, Some(MEAN)),
            TextureDecision::Rejected(TextureError::NotPositive),
            "{px:?} {t:?}"
        );
    }
}

#[test]
fn sizes_at_the_integer_limits_are_an_answer_not_a_panic() {
    let t = tile(i64::MAX, i64::MAX - 1);
    let d = decide_texture([u32::MAX, u32::MAX], &t, Some(MEAN));
    assert!(
        matches!(
            d,
            TextureDecision::Normalized(_)
                | TextureDecision::Downgraded { .. }
                | TextureDecision::Rejected(_)
        ),
        "{d:?}"
    );
}

proptest! {
    /// A texture whose pixels are a whole multiple of any rational tile
    /// aspect is always an exact fit, and every decision agrees with an
    /// exact cross-multiplied oracle for the 2% rule.
    #[test]
    fn the_decision_matches_an_exact_oracle(
        pw in 1u32..100_000,
        ph in 1u32..100_000,
        tw in 1i64..1_000_000_000_000,
        th in 1i64..1_000_000_000_000,
    ) {
        let t = tile(tw, th);
        let d = decide_texture([pw, ph], &t, Some(MEAN));
        let a = i128::from(pw) * i128::from(th);
        let b = i128::from(ph) * i128::from(tw);
        let (lo, hi) = (a.min(b), a.max(b));
        let within = (hi - lo) * 100 <= lo * 2;
        match d {
            TextureDecision::Normalized(TextureScale::Exact) => prop_assert_eq!(a, b),
            TextureDecision::Normalized(TextureScale::Logged { deviation_ppm }) => {
                prop_assert!(within && a != b);
                prop_assert_eq!(i128::from(deviation_ppm), (hi - lo) * 1_000_000 / lo);
            }
            TextureDecision::Downgraded { base_color, .. } => {
                prop_assert!(!within);
                prop_assert_eq!(base_color, MEAN);
            }
            TextureDecision::Rejected(e) => prop_assert!(false, "{:?}", e),
        }
    }

    /// A tile whose sides are the pixel counts times one length has the
    /// texture's aspect exactly.
    #[test]
    fn a_tile_in_proportion_to_the_pixels_is_an_exact_fit(
        pw in 1u32..100_000,
        ph in 1u32..100_000,
        unit in 1i64..1_000_000,
    ) {
        let t = tile(i64::from(pw) * unit, i64::from(ph) * unit);
        prop_assert_eq!(
            decide_texture([pw, ph], &t, None),
            TextureDecision::Normalized(TextureScale::Exact)
        );
    }
}

// Counterpart: the Scene Package validator rejecting a bad Model variant
// (a_model_option_with_another_footprint_is_a_problem).

#[test]
fn a_consistent_texture_set_has_no_problems() {
    assert_eq!(texture_set_problems(&texture_set()), vec![]);
    // Optional height, linear.
    let with_height = with_maps(|m| {
        m.insert(MapKind::Height, map('f', 1024, 512, ColorSpace::Linear));
        m.insert(MapKind::Roughness, map('a', 1024, 512, ColorSpace::Linear));
        m.insert(MapKind::Metallic, map('b', 1024, 512, ColorSpace::Linear));
        m.insert(
            MapKind::AmbientOcclusion,
            map('9', 1024, 512, ColorSpace::Linear),
        );
    });
    assert_eq!(texture_set_problems(&with_height), vec![]);
}

#[test]
fn maps_of_different_pixel_sizes_are_a_problem_naming_the_map() {
    let a = with_maps(|m| {
        m.insert(MapKind::Normal, map('d', 512, 512, ColorSpace::Linear));
    });
    assert_eq!(
        texture_set_problems(&a),
        vec![TextureProblem::PixelSize {
            kind: MapKind::Normal,
            expected: [1024, 512],
            found: [512, 512],
        }]
    );
}

#[test]
fn a_map_in_the_wrong_color_space_for_its_kind_is_a_problem() {
    let a = with_maps(|m| {
        m.insert(MapKind::BaseColor, map('c', 1024, 512, ColorSpace::Linear));
        m.insert(MapKind::Normal, map('d', 1024, 512, ColorSpace::Srgb));
        m.insert(MapKind::Roughness, map('a', 1024, 512, ColorSpace::Srgb));
    });
    assert_eq!(
        texture_set_problems(&a),
        vec![
            TextureProblem::ColorSpace {
                kind: MapKind::BaseColor,
                found: ColorSpace::Linear
            },
            TextureProblem::ColorSpace {
                kind: MapKind::Normal,
                found: ColorSpace::Srgb
            },
            TextureProblem::ColorSpace {
                kind: MapKind::Roughness,
                found: ColorSpace::Srgb
            },
        ]
    );
}

#[test]
fn a_texture_set_needs_a_base_color_map_and_non_empty_maps() {
    let no_base = with_maps(|m| {
        m.remove(&MapKind::BaseColor);
    });
    assert_eq!(
        texture_set_problems(&no_base),
        vec![TextureProblem::NoBaseColor]
    );
    let empty = with_maps(|m| m.clear());
    assert_eq!(
        texture_set_problems(&empty),
        vec![TextureProblem::NoBaseColor]
    );
    let zero = with_maps(|m| {
        m.insert(MapKind::Normal, map('d', 0, 512, ColorSpace::Linear));
    });
    assert!(texture_set_problems(&zero).contains(&TextureProblem::EmptyMap(MapKind::Normal)));
}

#[test]
fn a_texture_set_whose_hash_is_not_the_hash_of_its_maps_is_a_problem() {
    let mut a = texture_set();
    a.content_hash = hash_of('0');
    assert_eq!(texture_set_problems(&a), vec![TextureProblem::Hash]);
}

#[test]
fn a_model_with_maps_or_a_set_called_a_model_is_the_wrong_kind() {
    let mut model = texture_set();
    model.kind = AssetKind::Model;
    assert_eq!(
        texture_set_problems(&model),
        vec![TextureProblem::WrongKind]
    );
}

#[test]
fn a_material_that_names_a_consistent_texture_set_has_no_problems() {
    let doc = tex_doc(material(Fidelity::Library, Some(tex_id())), texture_set());
    assert_eq!(material_problems(&doc), vec![]);
}

#[test]
fn a_material_naming_a_missing_asset_or_a_model_is_a_problem() {
    let doc = tex_doc(material(Fidelity::Library, Some(uid(99))), texture_set());
    assert_eq!(
        material_problems(&doc),
        vec![MaterialProblem::UnknownAsset {
            material: mat_id(),
            asset: uid(99)
        }]
    );
    let mut model = texture_set();
    model.kind = AssetKind::Model;
    model.maps.clear();
    let doc = tex_doc(material(Fidelity::Library, Some(tex_id())), model);
    assert_eq!(
        material_problems(&doc),
        vec![MaterialProblem::NotATextureSet {
            material: mat_id(),
            asset: tex_id()
        }]
    );
}

#[test]
fn a_material_fidelity_must_match_its_asset_unless_it_was_downgraded_to_proxy() {
    // The asset is Library; Exact claims more than it has.
    let doc = tex_doc(material(Fidelity::Exact, Some(tex_id())), texture_set());
    assert_eq!(
        material_problems(&doc),
        vec![MaterialProblem::Fidelity {
            material: mat_id(),
            material_fidelity: Fidelity::Exact
        }]
    );
    // A downgrade keeps its asset on record.
    let doc = tex_doc(material(Fidelity::Proxy, Some(tex_id())), texture_set());
    assert_eq!(material_problems(&doc), vec![]);
    // A textured fidelity needs a texture set.
    let doc = tex_doc(material(Fidelity::Generated, None), texture_set());
    assert_eq!(
        material_problems(&doc),
        vec![MaterialProblem::Fidelity {
            material: mat_id(),
            material_fidelity: Fidelity::Generated
        }]
    );
}

#[test]
fn a_tile_size_that_is_not_positive_is_a_problem() {
    let mut m = material(Fidelity::Library, Some(tex_id()));
    m.tile_size = Some(tile(0, IN));
    let doc = tex_doc(m, texture_set());
    assert_eq!(
        material_problems(&doc),
        vec![MaterialProblem::TileSizeNotPositive { material: mat_id() }]
    );
}
