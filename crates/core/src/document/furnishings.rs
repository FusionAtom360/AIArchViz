//! Materials, element types, occurrences, features and coverings.

use super::*;

/// A material (Q-6, Q-139).
///
/// Its license class, packaging permission and provenance are those of the
/// texture-set Asset it names (`asset`), as for a model (T-501); a material
/// with no asset is a Proxy and always packages (10.1, 10.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub name: String,
    /// The texture-set Asset (`texture_set_ref`), if any.
    pub asset: Option<Uuid>,
    /// Real-world size of one texture repeat, with its authority (10.2,
    /// 12.4).
    pub tile_size: Option<TileSize>,
    /// Absent from the stored form while Proxy, so a document without
    /// textures is byte for byte what it was before T-509.
    #[serde(default = "proxy_fidelity", skip_serializing_if = "is_proxy")]
    pub fidelity: Fidelity,
    /// The Proxy form (10.1, Q-140): always stored, so every slot resolves.
    /// A document from before T-510 reads with the default values.
    #[serde(default)]
    pub proxy: ProxyValues,
    /// Glass (T-557). Only catalog materials have it; no command sets it.
    /// Absent from the stored form when the material is opaque.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transparency: Option<Transparency>,
    pub properties: Properties,
}

impl Material {
    /// Downgrades to Proxy (10.2): the fidelity becomes Proxy and the base
    /// color the mean of the base color map. The asset stays on record.
    pub fn downgrade_to_proxy(&mut self, mean_base_color: [u8; 3]) {
        self.fidelity = Fidelity::Proxy;
        self.proxy = self.proxy.with_base_color(mean_base_color);
    }
}

fn proxy_fidelity() -> Fidelity {
    Fidelity::Proxy
}

fn is_proxy(f: &Fidelity) -> bool {
    *f == Fidelity::Proxy
}

/// The physical width and height of one texture repeat, with its D-11
/// authority (10.2).
///
/// A single length in the old form `{value, source}` reads as a square tile
/// whose authority follows the source (Q-139): user_stated is
/// UserStatedExact, measured and imported (a library-published size ranks as
/// measured) are MeasuredWithTolerance, proposed is ProposedDefault and
/// derived is MeshDerived.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "TileSizeRepr")]
pub struct TileSize {
    pub width: Length,
    pub height: Length,
    pub authority: Authority,
}

impl TileSize {
    /// A square tile.
    pub fn square(side: Length, authority: Authority) -> Self {
        TileSize {
            width: side,
            height: side,
            authority,
        }
    }
}

/// The two forms a tile size is read from.
#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
enum TileSizeRepr {
    Full(TileFields),
    /// The form before T-509: one length, so a square tile.
    Square(Sourced<Length>),
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TileFields {
    width: Length,
    height: Length,
    authority: Authority,
}

impl From<TileSizeRepr> for TileSize {
    fn from(r: TileSizeRepr) -> Self {
        match r {
            TileSizeRepr::Full(f) => TileSize {
                width: f.width,
                height: f.height,
                authority: f.authority,
            },
            TileSizeRepr::Square(s) => TileSize::square(
                s.value,
                match s.source {
                    Source::UserStated => Authority::UserStatedExact,
                    Source::Measured | Source::Imported => Authority::MeasuredWithTolerance,
                    Source::Proposed => Authority::ProposedDefault,
                    Source::Derived => Authority::MeshDerived,
                },
            ),
        }
    }
}

impl JsonSchema for TileSize {
    fn schema_name() -> Cow<'static, str> {
        "TileSize".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        TileSizeRepr::json_schema(generator)
    }
}

/// Asset fidelity tiers (10.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Fidelity {
    Exact,
    Library,
    Generated,
    Proxy,
}

/// Dimension authority, highest first (D-11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Authority {
    UserStatedExact,
    ManufacturerSpec,
    CadDerived,
    MeasuredWithTolerance,
    ProposedDefault,
    MeshDerived,
}

/// Declared footprint and height of an element type (10.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeclaredDimensions {
    pub width: Length,
    pub depth: Length,
    pub height: Length,
    pub authority: Authority,
}

/// A type of placed object (IfcTypeObject).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ElementType {
    pub name: String,
    pub declared_dimensions: DeclaredDimensions,
    pub fidelity: Fidelity,
    pub model: Option<Uuid>,
    pub properties: Properties,
    /// Where the dimensions came from, e.g. a manufacturer URL.
    pub source: String,
    pub license: String,
}

/// How an occurrence is placed (6.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Placement {
    Floor {
        x: Sourced<Length>,
        y: Sourced<Length>,
        rotation: QuarterTurns,
        elevation: Sourced<Length>,
    },
    WallMounted {
        wall: Uuid,
        side: WallSide,
        reference: Reference,
        offset: Sourced<Length>,
        elevation: Sourced<Length>,
    },
    CeilingMounted {
        x: Sourced<Length>,
        y: Sourced<Length>,
        /// Turns the item in plan (T-560). Absent while 0.
        #[serde(default, skip_serializing_if = "QuarterTurns::is_zero")]
        rotation: QuarterTurns,
    },
}

/// Clearance zone extents around a footprint (Q-8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Clearance {
    pub front: Sourced<Length>,
    pub back: Sourced<Length>,
    pub left: Sourced<Length>,
    pub right: Sourced<Length>,
}

/// Light emitter kinds (11.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LightKind {
    Point,
    Spot,
    Rect,
}

/// Light data of a light-fixture occurrence (Q-6, 11.3, 12.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Light {
    pub kind: LightKind,
    pub lumens: Sourced<u32>,
    pub kelvin: Sourced<u32>,
    /// The full beam angle of a Spot, whole degrees from 1 to 180 (T-560).
    /// Absent for other kinds and in documents from before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cone: Option<Sourced<u32>>,
    pub ies: Option<Uuid>,
}

/// What one light fixture shows while a lighting preset is selected
/// (spec 12.4; Q-147).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LightingEntry {
    /// An occurrence that has a light.
    pub fixture: Uuid,
    pub lumens: Sourced<u32>,
    pub kelvin: Sourced<u32>,
    pub on: bool,
}

/// A named set of light values: the option of a lighting variant slot. A
/// fixture it does not list keeps the values of its own light (Q-147).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LightingPreset {
    pub name: String,
    /// Sorted by fixture, one entry for each.
    pub entries: Vec<LightingEntry>,
}

/// A placed object (IfcFurniture, IfcBuildingElementProxy, IfcLightFixture).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Occurrence {
    pub label: Label,
    /// Its own name, which overrides its type's (T-618). Absent without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub storey: Uuid,
    pub element_type: Uuid,
    pub placement: Placement,
    pub clearance: Clearance,
    /// Never moves as a consequence of another edit (6.3).
    pub fixed: bool,
    /// May overlap walls and other occurrences without a violation (7.7, Q-32).
    pub overlap_allowed: bool,
    pub light: Option<Light>,
    /// Solved footprint center in plan. Derived and stored (Q-7, Q-31).
    pub center: Point,
}

/// An operator instance and the children it derived (8.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Feature {
    pub operator: String,
    pub version: u32,
    /// The parameters as resolved: every one the operator declares a
    /// default for is here, whether the command gave it or not.
    pub parameters: Properties,
    pub targets: Vec<Uuid>,
    pub children: Vec<Uuid>,
    /// The names of the parameters that took the operator's default (9.2).
    /// Sorted; absent when the command gave every one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proposed: Vec<String>,
}

/// What a covering is (IfcCovering).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CoveringKind {
    Baseboard,
    WallFinish,
    FloorFinish,
}

/// What a covering lies on, with the extent derived from it and stored
/// (Q-7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CoveringHost {
    /// A stretch of one finished face of a wall. `face` is the face's
    /// coordinate across the wall's axis, and `start` and `end` (start
    /// below end) are the stretch's coordinates along it, both in plan.
    Wall {
        wall: Uuid,
        side: WallSide,
        face: Length,
        start: Length,
        end: Length,
    },
    /// The top of a slab, over its whole boundary.
    Slab { slab: Uuid },
}

/// A strip or layer that an operator derives onto a wall face or a slab
/// (Q-137). Only a Feature creates one, and regenerates it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Covering {
    /// The Feature that derives this covering.
    pub feature: Uuid,
    pub kind: CoveringKind,
    pub storey: Uuid,
    pub host: CoveringHost,
    /// Absolute elevation of the covering's underside.
    pub bottom: Length,
    /// Its extent upward from `bottom`; a floor finish's is its thickness.
    pub height: Length,
    /// How far it stands out from its host's face, or for a floor finish
    /// how thick it is.
    pub thickness: Length,
    pub material: Option<Uuid>,
}
