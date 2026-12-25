//! Constraints, variant slots, assets, roofs, underlays and bookmarks.

use super::*;

/// Driving or Reference (7.2).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintStatus {
    Driving,
    Reference,
}

/// How a value entered beyond its source (6.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Provenance {
    /// Read from the underlay of the paper plan.
    Transcribed,
}

/// Constraint kinds (7.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConstraintKind {
    /// coordinate(b) - coordinate(a) = value along `axis` (signed, Q-13).
    Distance {
        a: Reference,
        b: Reference,
        axis: Axis,
        value: Length,
        tolerance: Option<Length>,
    },
    Align {
        a: Reference,
        b: Reference,
        axis: Axis,
    },
    /// Two Distance constraints, by id, have equal values.
    Equal { first: Uuid, second: Uuid },
    /// The reference's coordinate on `axis` equals `value` (Q-13).
    Fixed {
        reference: Reference,
        axis: Axis,
        value: Length,
    },
    /// Checked after solving, not solved (7.1).
    MinClearance {
        object: Uuid,
        other: Uuid,
        value: Length,
    },
    /// The straight-line distance between two points of the plan, always
    /// Reference status: it reports a residual and constrains nothing (7.8,
    /// DEC-diagonal). `tolerance` absent means the solver default.
    /// `true_faces` is the user's answer to which wall faces are true.
    Diagonal {
        a: PointRef,
        b: PointRef,
        value: Length,
        tolerance: Option<Length>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        true_faces: Vec<Reference>,
    },
}

/// A point of the plan as the meeting of an X-axis and a Y-axis reference,
/// such as the inside corner where two wall faces cross (7.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PointRef {
    pub x: Reference,
    pub y: Reference,
}

/// A constraint (IfcConstraint, weak).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Constraint {
    pub kind: ConstraintKind,
    pub status: ConstraintStatus,
    pub source: Source,
    pub provenance: Option<Provenance>,
}

/// What a variant slot swaps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VariantKind {
    Material,
    Model,
    Lighting,
    ColorTemperature,
}

/// A set of interchangeable options on an owner entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VariantSlot {
    pub owner: Uuid,
    pub kind: VariantKind,
    /// A wall's material slot: the face it is on (T-584). Absent from the
    /// stored form for any other slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<WallSide>,
    pub options: Vec<Uuid>,
    pub selected: Uuid,
}

/// An external file (IfcDocumentReference).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub content_hash: ContentHash,
    pub source_url: Option<String>,
    /// The license's name or text as the source gives it.
    pub license: String,
    pub fidelity: Fidelity,
    pub converter_log: Vec<String>,
    /// The license class (10.4). Unknown blocks use of a model.
    #[serde(default)]
    pub license_class: LicenseClass,
    /// The user's recorded note that overrides a blocked Unknown class (10.4).
    #[serde(default)]
    pub license_override_note: Option<String>,
    /// Whether the license lets the file go into a delivered Scene Package
    /// (10.4); None means unknown, which exports like a refusal.
    #[serde(default)]
    pub may_package: Option<bool>,
    /// Where the file came from and, for a generated one, how (10.6).
    #[serde(default)]
    pub provenance: AssetProvenance,
    /// What the asset is (10). Absent from the stored form for a model.
    #[serde(default, skip_serializing_if = "is_model")]
    pub kind: AssetKind,
    /// The maps of a texture set, by kind (10); empty for a model. The
    /// asset's own `content_hash` is `asset::texture_set_hash` of them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub maps: BTreeMap<MapKind, TextureMap>,
}

fn is_model(k: &AssetKind) -> bool {
    *k == AssetKind::Model
}

/// The kinds of asset (10).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    /// A mesh an element type references.
    #[default]
    Model,
    /// The image maps a material references.
    TextureSet,
    /// An IES light profile a light references (11.3, 12.4).
    LightProfile,
}

/// The kind of a texture map (10).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MapKind {
    BaseColor,
    Normal,
    Roughness,
    Metallic,
    AmbientOcclusion,
    Height,
}

impl MapKind {
    /// The name the kind is written under.
    pub fn name(self) -> &'static str {
        match self {
            MapKind::BaseColor => "base_color",
            MapKind::Normal => "normal",
            MapKind::Roughness => "roughness",
            MapKind::Metallic => "metallic",
            MapKind::AmbientOcclusion => "ambient_occlusion",
            MapKind::Height => "height",
        }
    }
}

/// How a map's pixel values are read (10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ColorSpace {
    Srgb,
    Linear,
}

/// One image of a texture set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextureMap {
    pub content_hash: ContentHash,
    pub width_px: u32,
    pub height_px: u32,
    pub color_space: ColorSpace,
}

/// License classes (10.4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LicenseClass {
    PublicDomainCc0,
    Attribution,
    /// Purchased.
    Commercial,
    Restricted,
    #[default]
    Unknown,
}

/// Where an asset came from (10.4, 10.6).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AssetProvenance {
    pub source_urls: Vec<String>,
    /// The generator's model id and version, for a Generated asset.
    pub generator: Option<String>,
    pub seed: Option<u64>,
    /// Hash of the generator's input.
    pub input_hash: Option<ContentHash>,
}

/// Roof pitch as rise over run, e.g. 3:12.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pitch {
    pub rise: u32,
    pub run: u32,
}

/// Eave overhang per compass side, applied to every footprint edge facing
/// that way (Q-8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Overhang {
    pub pos_x: Sourced<Length>,
    pub neg_x: Sourced<Length>,
    pub pos_y: Sourced<Length>,
    pub neg_y: Sourced<Length>,
}

/// A shed roof (6.5). With a pitch, the derived height is stored with
/// source Derived (Q-7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Roof {
    pub storey: Uuid,
    pub footprint: Boundary,
    /// The direction the roof slopes down; derived when a ledger is named.
    pub slope_direction: Sourced<Direction>,
    /// The underside above the storey elevation at the high edge (Q-44,
    /// Q-68); derived from the low edge and the pitch when not given.
    pub high_edge_height: Sourced<Length>,
    /// The underside above the storey elevation at the footprint's low side;
    /// derived from the pitch when the high edge is given (Q-44, Q-68).
    pub low_edge_height: Option<Sourced<Length>>,
    pub pitch: Option<Sourced<Pitch>>,
    /// A face of an existing wall where the high edge ends.
    pub ledger: Option<Reference>,
    pub overhang: Overhang,
    pub thickness: Sourced<Length>,
    pub fascia_depth: Sourced<Length>,
    /// Material per named slot, e.g. "roofing", "fascia", "soffit".
    pub material_slots: BTreeMap<String, Uuid>,
}

/// Two image points and the real distance between them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KnownDistance {
    pub pixel_a: PixelPoint,
    pub pixel_b: PixelPoint,
    pub distance: Sourced<Length>,
}

/// A second known distance and how far the calibration misses it. The
/// residual is derived and stored (Q-7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalibrationCheck {
    pub known: KnownDistance,
    pub residual: Length,
}

/// A calibrated raster underlay of the paper plan (6.6). Display only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Underlay {
    pub name: String,
    pub storey: Uuid,
    pub image: Uuid,
    /// Sets the scale.
    pub calibration: KnownDistance,
    /// Where `calibration.pixel_a` lies in the world.
    pub origin: Point,
    /// World heading of the direction from `pixel_a` to `pixel_b`.
    pub heading: Millidegrees,
    pub check: Option<CalibrationCheck>,
}
