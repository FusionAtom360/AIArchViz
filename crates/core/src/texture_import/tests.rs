use super::*;
use crate::document::{ColorSpace, MapKind};
use proptest::prelude::*;
use sha2::{Digest, Sha256};

/// The signature and IHDR chunk of a PNG (the CRC is not read here).
fn png_head(width: u32, height: u32, depth: u8, color_type: u8) -> Vec<u8> {
    let mut b = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    b.extend_from_slice(&13u32.to_be_bytes());
    b.extend_from_slice(b"IHDR");
    b.extend_from_slice(&width.to_be_bytes());
    b.extend_from_slice(&height.to_be_bytes());
    b.extend_from_slice(&[depth, color_type, 0, 0, 0]);
    b.extend_from_slice(&[0, 0, 0, 0]);
    b
}

fn report(kind: MapKind, source: [u32; 2], output: [u32; 2]) -> TextureReport {
    TextureReport {
        kind,
        source,
        output,
        mean: (kind == MapKind::BaseColor).then_some([120, 90, 60]),
        seam_ppm: 25_000,
        normal_converted: false,
    }
}

#[test]
fn sides_become_the_nearest_power_of_two_within_the_budget() {
    let cases = [
        (0, 1),
        (1, 1),
        (3, 4),
        (1000, 1024),
        (1024, 1024),
        (1536, 2048),
        (3000, 2048),
        (3100, 4096),
        (5000, 4096),
        (8192, 4096),
        (u32::MAX, 4096),
    ];
    for (side, expected) in cases {
        assert_eq!(power_of_two_side(side), expected, "side {side}");
    }
}

#[test]
fn the_pixel_and_decoded_size_caps() {
    assert_eq!(check_source_size(0, 10, 4), Err(SourceLimit::Empty));
    assert_eq!(check_source_size(10, 0, 4), Err(SourceLimit::Empty));
    assert_eq!(check_source_size(4096, 4096, 4), Ok(()));
    assert_eq!(check_source_size(8192, 8192, 4), Ok(()));
    assert_eq!(
        check_source_size(8193, 8192, 1),
        Err(SourceLimit::TooManyPixels)
    );
    assert_eq!(
        check_source_size(100_000, 100_000, 1),
        Err(SourceLimit::TooManyPixels)
    );
    assert_eq!(
        check_source_size(6000, 6000, 16),
        Err(SourceLimit::DecodedTooLarge)
    );
    assert_eq!(
        check_source_size(u32::MAX, u32::MAX, u32::MAX),
        Err(SourceLimit::TooManyPixels)
    );
}

#[test]
fn a_directx_normal_map_flips_its_green_channel() {
    let mut px = [10, 20, 30, 0, 255, 128, 255, 0, 255];
    directx_to_opengl(&mut px);
    assert_eq!(px, [10, 235, 30, 0, 0, 128, 255, 255, 255]);
}

#[test]
fn the_mean_color_is_per_channel_and_rounds_half_up() {
    assert_eq!(mean_srgb(&[10, 20, 30, 20, 40, 60]), Some([15, 30, 45]));
    assert_eq!(mean_srgb(&[0, 0, 0, 0, 0, 1]), Some([0, 0, 1]));
    assert_eq!(mean_srgb(&[255, 255, 255]), Some([255, 255, 255]));
    assert_eq!(mean_srgb(&[]), None);
    assert_eq!(mean_srgb(&[1, 2, 3, 4]), None);
}

#[test]
fn the_seam_score_compares_opposite_edges() {
    // Uniform: no seam.
    assert_eq!(seam_score_ppm(&[7; 16], 4, 4, 1), Some(0));
    // 2 x 2 gray, left column 0 and right column 255: the two column
    // samples differ by 255, the two row samples by 0.
    assert_eq!(seam_score_ppm(&[0, 255, 0, 255], 2, 2, 1), Some(500_000));
    // Black and white edges in both directions.
    assert_eq!(seam_score_ppm(&[0, 255, 255, 0], 2, 2, 1), Some(1_000_000));
    // A single pixel's edges are the same pixel.
    assert_eq!(seam_score_ppm(&[9, 9, 9], 1, 1, 3), Some(0));
    // Interior pixels do not count.
    let mut px = vec![50u8; 25];
    px[12] = 0;
    assert_eq!(seam_score_ppm(&px, 5, 5, 1), Some(0));
    assert_eq!(seam_score_ppm(&[0; 15], 4, 4, 1), None);
    assert_eq!(seam_score_ppm(&[], 0, 4, 1), None);
    assert_eq!(seam_score_ppm(&[0; 4], 2, 2, 0), None);
}

#[test]
fn a_report_round_trips() {
    let r = report(MapKind::BaseColor, [4096, 4096], [4096, 4096]);
    let text = render_texture_report(&r);
    assert_eq!(parse_texture_report(&text), Ok(r));
    let mut n = report(MapKind::Normal, [3000, 3000], [2048, 2048]);
    n.normal_converted = true;
    assert_eq!(parse_texture_report(&render_texture_report(&n)), Ok(n));
}

#[test]
fn a_malformed_report_is_an_error() {
    let good = render_texture_report(&report(MapKind::Roughness, [64, 64], [64, 64]));
    assert!(parse_texture_report(&good).is_ok());
    for bad in [
        "",
        "garbage",
        &good.replace("roughness", "shininess"),
        &good.replace("source 64 64", "source -64 64"),
        &good.replace("source 64 64", "source 64"),
        &good.replace("seam_ppm 25000", "seam_ppm 25000 1"),
        &format!("{good}extra 1\n"),
        &good.replace("archviz-texture-report 1", "archviz-texture-report 2"),
        &good.replace("source 64 64", "source 99999999999 64"),
    ] {
        assert!(parse_texture_report(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_valid_output_becomes_a_texture_map() {
    let png = png_head(2048, 2048, 8, 2);
    let r = report(MapKind::BaseColor, [3000, 3000], [2048, 2048]);
    let map = validate_texture_map(&r, &png).unwrap();
    assert_eq!((map.width_px, map.height_px), (2048, 2048));
    assert_eq!(map.color_space, ColorSpace::Srgb);
    assert_eq!(
        map.content_hash,
        crate::document::ContentHash::from_digest(Sha256::digest(&png).into())
    );
    let gray = png_head(64, 64, 8, 0);
    let r = report(MapKind::Roughness, [64, 64], [64, 64]);
    assert_eq!(
        validate_texture_map(&r, &gray).unwrap().color_space,
        ColorSpace::Linear
    );
}

#[test]
fn an_output_that_does_not_match_its_report_is_rejected() {
    let ok = report(MapKind::BaseColor, [4096, 4096], [4096, 4096]);
    let head = png_head(4096, 4096, 8, 2);
    assert!(validate_texture_map(&ok, &head).is_ok());
    let cases: Vec<(TextureReport, Vec<u8>)> = vec![
        (ok.clone(), png_head(2048, 4096, 8, 2)),
        (ok.clone(), png_head(4096, 4096, 16, 2)),
        (ok.clone(), png_head(4096, 4096, 8, 0)),
        (ok.clone(), png_head(4096, 4096, 8, 6)),
        (ok.clone(), head[..20].to_vec()),
        (ok.clone(), Vec::new()),
        (ok.clone(), b"not a png at all, but long enough".to_vec()),
        (
            report(MapKind::Roughness, [64, 64], [64, 64]),
            png_head(64, 64, 8, 2),
        ),
        // Not a power of two, over the budget, or not what the source gives.
        (
            report(MapKind::BaseColor, [3000, 3000], [3000, 3000]),
            png_head(3000, 3000, 8, 2),
        ),
        (
            report(MapKind::BaseColor, [8192, 8192], [8192, 8192]),
            png_head(8192, 8192, 8, 2),
        ),
        (
            report(MapKind::BaseColor, [3000, 3000], [4096, 4096]),
            png_head(4096, 4096, 8, 2),
        ),
        // A mean on a map that has none, no mean on base color, a seam over 100%.
        (
            {
                let mut r = report(MapKind::Roughness, [64, 64], [64, 64]);
                r.mean = Some([1, 2, 3]);
                r
            },
            png_head(64, 64, 8, 0),
        ),
        (
            {
                let mut r = ok.clone();
                r.mean = None;
                r
            },
            head.clone(),
        ),
        (
            {
                let mut r = ok.clone();
                r.seam_ppm = 1_000_001;
                r
            },
            head.clone(),
        ),
        // A conversion logged for a map that is not a normal map.
        (
            {
                let mut r = ok.clone();
                r.normal_converted = true;
                r
            },
            head.clone(),
        ),
    ];
    for (i, (r, png)) in cases.iter().enumerate() {
        assert!(validate_texture_map(r, png).is_err(), "case {i}");
    }
}

proptest! {
    #[test]
    fn a_side_is_a_power_of_two_in_budget_and_never_shrinks_with_the_source(a in 0u32..20_000, b in 0u32..20_000) {
        let (x, y) = (power_of_two_side(a), power_of_two_side(b));
        prop_assert!(x.is_power_of_two() && x <= MAX_TEXTURE_SIDE);
        if a <= b {
            prop_assert!(x <= y);
        }
    }

    #[test]
    fn the_green_flip_is_its_own_inverse(px in proptest::collection::vec(any::<u8>(), 0..300)) {
        let mut v: Vec<u8> = px.iter().take(px.len() / 3 * 3).copied().collect();
        let before = v.clone();
        directx_to_opengl(&mut v);
        directx_to_opengl(&mut v);
        prop_assert_eq!(v, before);
    }

    #[test]
    fn the_mean_lies_between_the_smallest_and_largest_value_of_each_channel(
        px in proptest::collection::vec(any::<[u8; 3]>(), 1..200)
    ) {
        let flat: Vec<u8> = px.iter().flatten().copied().collect();
        let mean = mean_srgb(&flat).unwrap();
        for c in 0..3 {
            let lo = px.iter().map(|p| p[c]).min().unwrap();
            let hi = px.iter().map(|p| p[c]).max().unwrap();
            prop_assert!(lo <= mean[c] && mean[c] <= hi);
        }
    }

    #[test]
    fn a_seam_score_is_at_most_one_million_ppm(
        w in 1u32..12, h in 1u32..12, c in 1u32..4, seed in any::<u64>()
    ) {
        let n = (w * h * c) as usize;
        let px: Vec<u8> = (0..n).map(|i| (seed.wrapping_mul(i as u64 + 1) >> 7) as u8).collect();
        prop_assert!(seam_score_ppm(&px, w, h, c).unwrap() <= 1_000_000);
    }

    #[test]
    fn parsing_arbitrary_text_never_panics(text in ".{0,200}") {
        let _ = parse_texture_report(&text);
    }

    #[test]
    fn validating_arbitrary_bytes_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..80)) {
        let r = report(MapKind::BaseColor, [64, 64], [64, 64]);
        let _ = validate_texture_map(&r, &bytes);
    }
}

#[test]
fn a_cut_out_map_keeps_its_alpha_and_only_a_base_color_may() {
    let base = report(MapKind::BaseColor, [64, 64], [64, 64]);
    let rgba = png_head(64, 64, 8, 6);
    let map = validate_alpha_map(&base, &rgba).unwrap();
    assert_eq!(map.color_space, ColorSpace::Srgb);
    // The opaque map of the same pixels is not accepted in its place.
    assert!(validate_alpha_map(&base, &png_head(64, 64, 8, 2)).is_err());
    assert!(validate_texture_map(&base, &rgba).is_err());
    let normal = report(MapKind::Normal, [64, 64], [64, 64]);
    assert!(validate_alpha_map(&normal, &rgba).is_err());
}
