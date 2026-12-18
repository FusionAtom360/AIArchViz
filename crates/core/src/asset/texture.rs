//! Materials and texture sets: hashes, problems, package form, and the
//! tile-size decision (10, 10.1, 10.2, 10.4; Q-139).

use super::*;

// ---- Materials and texture sets (10, 10.1, 10.2, 10.4; Q-139) ----

/// The content hash of a texture set: SHA-256 over one line per map, in map
/// kind order, `<kind>:<map content hash>\n` (10).
pub fn texture_set_hash(maps: &BTreeMap<MapKind, TextureMap>) -> ContentHash {
    let mut hasher = Sha256::new();
    for (kind, map) in maps {
        hasher.update(kind.name().as_bytes());
        hasher.update(b":");
        hasher.update(map.content_hash.as_str().as_bytes());
        hasher.update(b"\n");
    }
    ContentHash::from_digest(hasher.finalize().into())
}

/// A texture set the Scene Package cannot carry (10, 10.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureProblem {
    /// The asset is not a texture set, or a model asset holds maps.
    WrongKind,
    /// A texture set has no base color map.
    NoBaseColor,
    /// A map has a zero pixel dimension.
    EmptyMap(MapKind),
    /// A map's pixel size differs from the base color map's.
    PixelSize {
        kind: MapKind,
        expected: [u32; 2],
        found: [u32; 2],
    },
    /// A map's color space is wrong for its kind: base color is sRGB, every
    /// other map is linear.
    ColorSpace { kind: MapKind, found: ColorSpace },
    /// The asset's content hash is not the hash of its maps.
    Hash,
}

/// The color space a map of `kind` must carry (10).
pub fn expected_color_space(kind: MapKind) -> ColorSpace {
    match kind {
        MapKind::BaseColor => ColorSpace::Srgb,
        MapKind::Normal
        | MapKind::Roughness
        | MapKind::Metallic
        | MapKind::AmbientOcclusion
        | MapKind::Height => ColorSpace::Linear,
    }
}

/// Every problem of a texture set: a missing base color map first, then each
/// map in kind order (empty, pixel size, color space), then the hash. Pixel
/// sizes are compared with the base color map's, or with the first map's
/// when there is none.
pub fn texture_set_problems(asset: &Asset) -> Vec<TextureProblem> {
    if asset.kind != AssetKind::TextureSet {
        return vec![TextureProblem::WrongKind];
    }
    let mut out = Vec::new();
    let reference = asset
        .maps
        .get(&MapKind::BaseColor)
        .or_else(|| asset.maps.values().next())
        .map(|m| [m.width_px, m.height_px]);
    if !asset.maps.contains_key(&MapKind::BaseColor) {
        out.push(TextureProblem::NoBaseColor);
    }
    for (kind, map) in &asset.maps {
        let size = [map.width_px, map.height_px];
        if size.contains(&0) {
            out.push(TextureProblem::EmptyMap(*kind));
        } else if let Some(expected) = reference
            && !expected.contains(&0)
            && expected != size
        {
            out.push(TextureProblem::PixelSize {
                kind: *kind,
                expected,
                found: size,
            });
        }
        if map.color_space != expected_color_space(*kind) {
            out.push(TextureProblem::ColorSpace {
                kind: *kind,
                found: map.color_space,
            });
        }
    }
    if asset.content_hash != texture_set_hash(&asset.maps) {
        out.push(TextureProblem::Hash);
    }
    out
}

/// A material the document cannot carry (10.1, 10.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterialProblem {
    UnknownAsset {
        material: Uuid,
        asset: Uuid,
    },
    /// The material's asset is not a texture set.
    NotATextureSet {
        material: Uuid,
        asset: Uuid,
    },
    /// The material's fidelity differs from its asset's, and it is not a
    /// downgrade to Proxy; or it claims a fidelity above Proxy with no
    /// asset.
    Fidelity {
        material: Uuid,
        material_fidelity: Fidelity,
    },
    /// A tile size with a width or height that is not positive.
    TileSizeNotPositive {
        material: Uuid,
    },
}

/// Every problem of every material, in material id order.
pub fn material_problems(doc: &Document) -> Vec<MaterialProblem> {
    let mut out = Vec::new();
    for (id, m) in &doc.materials {
        let material = *id;
        if let Some(t) = &m.tile_size
            && (t.width.nanometers() <= 0 || t.height.nanometers() <= 0)
        {
            out.push(MaterialProblem::TileSizeNotPositive { material });
        }
        let claims = m.fidelity != Fidelity::Proxy;
        let bad_fidelity = MaterialProblem::Fidelity {
            material,
            material_fidelity: m.fidelity,
        };
        match m.asset {
            None => {
                if claims {
                    out.push(bad_fidelity);
                }
            }
            Some(asset) => match doc.assets.get(&asset) {
                None => out.push(MaterialProblem::UnknownAsset { material, asset }),
                Some(a) if a.kind != AssetKind::TextureSet => {
                    out.push(MaterialProblem::NotATextureSet { material, asset });
                }
                Some(a) => {
                    if claims && m.fidelity != a.fidelity {
                        out.push(bad_fidelity);
                    }
                }
            },
        }
    }
    out
}

/// What a material exports as, given its asset if it has one (10.4). A
/// material at fidelity Proxy exports its Proxy values whatever its asset;
/// any other follows the same rules as a model (`package_form`).
pub fn material_package_form(material: &Material, asset: Option<&Asset>) -> PackageForm {
    if material.fidelity == Fidelity::Proxy {
        return PackageForm::Proxy(None);
    }
    package_form(asset)
}

/// How a texture's pixel aspect compares with its tile's aspect (10.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureScale {
    /// The aspects are equal: a free uniform scale.
    Exact,
    /// The aspects differ by at most the tolerance: permitted and logged.
    Logged { deviation_ppm: u32 },
}

impl TextureScale {
    /// The converter-log line of a permitted aspect difference.
    pub fn log_entry(&self, pixels: [u32; 2], tile: &TileSize) -> Option<String> {
        match self {
            TextureScale::Exact => None,
            TextureScale::Logged { deviation_ppm } => Some(format!(
                "texture aspect differs from the tile aspect by {}.{:04}% (pixels {} x {}, tile {} x {})",
                deviation_ppm / 10_000,
                deviation_ppm % 10_000,
                pixels[0],
                pixels[1],
                format_length(tile.width),
                format_length(tile.height)
            )),
        }
    }
}

/// Why a texture set cannot be normalized to a tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureError {
    /// A pixel or tile dimension is zero or negative.
    NotPositive,
    /// The pixel aspect differs from the tile aspect by more than the
    /// tolerance.
    BeyondTolerance {
        deviation_ppm: u64,
    },
    Overflow,
}

/// What to do with an imported texture set (10.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureDecision {
    Normalized(TextureScale),
    /// Beyond the tolerance, with a base color map: the material becomes a
    /// Proxy whose base color is the mean of that map.
    Downgraded {
        base_color: [u8; 3],
        deviation_ppm: u64,
    },
    Rejected(TextureError),
}

/// Whether a texture set of `pixels` (width, height) spans `tile` (10.2).
/// `base_color_mean` is the mean sRGB color of the base color map, computed
/// by the texture converter (T-511); None means there is no such map.
pub fn decide_texture(
    pixels: [u32; 2],
    tile: &TileSize,
    base_color_mean: Option<[u8; 3]>,
) -> TextureDecision {
    let [width_px, height_px] = pixels;
    let (tile_w, tile_h) = (tile.width.nanometers(), tile.height.nanometers());
    if width_px == 0 || height_px == 0 || tile_w <= 0 || tile_h <= 0 {
        return TextureDecision::Rejected(TextureError::NotPositive);
    }
    // The pixel aspect is width_px / height_px and the tile's is tile_w /
    // tile_h; cross-multiplied they are a and b. Each product of a u32 and
    // an i64 fits an i128.
    let a = i128::from(width_px) * i128::from(tile_h);
    let b = i128::from(height_px) * i128::from(tile_w);
    if a == b {
        return TextureDecision::Normalized(TextureScale::Exact);
    }
    let (low, high) = (a.min(b), a.max(b));
    let excess = high - low;
    let (Some(ppm), Some(scaled), Some(limit)) = (
        excess.checked_mul(1_000_000).map(|e| e / low),
        excess.checked_mul(100),
        low.checked_mul(i128::from(TOLERANCE_PERCENT)),
    ) else {
        return TextureDecision::Rejected(TextureError::Overflow);
    };
    if scaled <= limit {
        return match u32::try_from(ppm) {
            Ok(deviation_ppm) => {
                TextureDecision::Normalized(TextureScale::Logged { deviation_ppm })
            }
            Err(_) => TextureDecision::Rejected(TextureError::Overflow),
        };
    }
    let deviation_ppm = u64::try_from(ppm).unwrap_or(u64::MAX);
    match base_color_mean {
        Some(base_color) => TextureDecision::Downgraded {
            base_color,
            deviation_ppm,
        },
        None => TextureDecision::Rejected(TextureError::BeyondTolerance { deviation_ppm }),
    }
}
