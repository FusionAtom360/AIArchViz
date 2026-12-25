//! The scene.json data model.

use super::*;

/// The unit of every length in scene.json.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Nanometer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Handedness {
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Compass {
    East,
    North,
    Up,
}

/// The world frame (5.4): right-handed, X east, Y north, Z up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CoordinateSystem {
    pub handedness: Handedness,
    pub x: Compass,
    pub y: Compass,
    pub z: Compass,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneProject {
    pub id: Uuid,
    pub name: String,
}

/// The document's site, its values without their sources.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneSite {
    /// Millionths of a degree, south negative.
    pub latitude: Microdegrees,
    /// Millionths of a degree, west negative.
    pub longitude: Microdegrees,
    /// Standard time's offset from UTC in minutes.
    pub utc_offset: UtcOffset,
    pub daylight_saving: DaylightSaving,
    /// Millionths of a degree clockwise from true north to plan +Y.
    pub north_bearing: Microdegrees,
    pub default_date: MonthDay,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneStorey {
    pub id: Uuid,
    pub name: String,
    pub elevation: Length,
    pub floor_to_floor: Length,
    pub default_ceiling_height: Length,
}

/// A Point datum: a labeled fiducial for conformance checks (S-3, Q-54).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fiducial {
    pub id: Uuid,
    pub name: String,
    pub x: Length,
    pub y: Length,
    pub z: Length,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ElementKind {
    Wall,
    Door,
    Window,
    Slab,
    Ceiling,
    Roof,
    Occurrence,
}

/// The way a door's leaves move, in the model frame of its element: x along
/// the wall, y toward its left face, z up from the sill (T-626).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SceneDoorMotion {
    /// About the upright line through `pivot`, `degrees` counterclockwise
    /// seen from above.
    Swing { pivot: [Length; 2], degrees: i32 },
    /// By `by` along x.
    Slide { by: Length },
    /// Up to the height `top` and back toward the face `toward`, on a track
    /// that bends at `radius` above `top` and then runs level.
    Overhead {
        toward: WallSide,
        top: Length,
        radius: Length,
    },
}

/// One moving piece of a door: its model file, placed as its element is, and
/// its collision while closed, a box in the model frame that moves with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneDoorLeaf {
    pub mesh: String,
    pub min: [Length; 3],
    pub max: [Length; 3],
}

/// How a door opens. The element's own `mesh` is then what stays in the wall.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneDoor {
    pub motion: SceneDoorMotion,
    pub leaves: Vec<SceneDoorLeaf>,
}

/// A collision solid: a counterclockwise plan outline between two heights.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CollisionPrism {
    pub outline: Vec<[Length; 2]>,
    pub z_min: Length,
    pub z_max: Length,
}

/// An asset by id and content hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AssetRef {
    pub asset: Uuid,
    pub content_hash: ContentHash,
}

/// What only occurrences carry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OccurrenceInfo {
    pub element_type: Uuid,
    pub fidelity: Fidelity,
    pub fixed: bool,
    /// The type's model; the mesh in the package is still its proxy box
    /// until the asset library resolves models (Q-57).
    pub model: Option<AssetRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneElement {
    pub id: Uuid,
    pub kind: ElementKind,
    /// The human label (W-007, EQ-012) of walls and occurrences.
    pub label: Option<String>,
    pub name: String,
    pub storey: Uuid,
    /// The element's GLB in the package: "assets/<id>.glb", or a model file
    /// named by content hash that other elements may share.
    pub mesh: Option<String>,
    /// Where the mesh's local origin sits in the world: its lowest corner,
    /// or for a model file the footprint center on its bottom.
    pub translation: [Length; 3],
    /// Quarter turns counterclockwise about the origin, only for a model
    /// file (the other GLBs are authored turned).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<u8>,
    /// Solids the runtime builds collision from (12.1). Empty for doors and
    /// windows; a door that opens has its collision on its leaves.
    pub collision: Vec<CollisionPrism>,
    /// Material per named slot.
    pub material_slots: BTreeMap<String, Uuid>,
    pub occurrence: Option<OccurrenceInfo>,
    /// False for a light fixture, whose light sits on its face and would
    /// otherwise be shadowed by it (DEC-40, T-560). Absent for everything
    /// else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub casts_shadow: Option<bool>,
    /// Only for a fixture on a sloped roof (T-608). The element, and its
    /// light, are placed as written above and then turned onto the slope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilt: Option<SceneTilt>,
    /// Only for a door that opens: a styled door drawn as its style says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub door: Option<SceneDoor>,
}

/// A turn about the horizontal line through `about` that lies across the
/// slope: what pointed level toward `toward` then falls `rise` over `run`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneTilt {
    pub toward: Direction,
    pub rise: Length,
    pub run: Length,
    /// The fixture's top center, on the roof's underside.
    pub about: [Length; 3],
}

/// The physical size of one texture repeat, in nanometers (10.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneTileSize {
    pub width: Length,
    pub height: Length,
}

/// A material (10.1, 11.3, Q-140). The Proxy values are always written, as
/// the form a runtime falls back to; `textures` is present only when the
/// material is packaged with its texture set, and then `fidelity` is its own.
/// A material exported in its Proxy form has fidelity Proxy and no textures.
/// Roughness and metallic are integer thousandths, 0 to 1000.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneMaterial {
    pub id: Uuid,
    pub name: String,
    pub fidelity: Fidelity,
    /// sRGB.
    pub base_color: [u8; 3],
    pub roughness: Thousandths,
    pub metallic: Thousandths,
    /// One texture repeat, when the material has a tile size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile_size: Option<SceneTileSize>,
    /// Package paths of the texture files by map kind, e.g.
    /// "assets/textures/<sha256 hex>.png".
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub textures: BTreeMap<MapKind, String>,
    /// Glass (T-557): a runtime draws this in place of the base color,
    /// roughness and metallic values. Absent for an opaque material.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transparency: Option<Transparency>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneVariantSlot {
    pub id: Uuid,
    pub owner: Uuid,
    pub kind: VariantKind,
    /// The face of the owner wall a material slot is on (T-584); the
    /// wall's mesh has a primitive naming the same face.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<WallSide>,
    pub options: Vec<Uuid>,
    pub selected: Uuid,
    /// The file each option draws, for a model slot.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub models: BTreeMap<Uuid, String>,
    /// The slabs and ceilings of the owner space, for a lighting slot: the
    /// elements the player looks at to cycle it (12.3, Q-147). Sorted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reach: Vec<Uuid>,
    /// The owner space's name, for a lighting slot: it tells the rows of
    /// the host's menu apart (T-602).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_name: Option<String>,
    /// The color temperature in kelvin of each option, for a color
    /// temperature slot (DEC-85).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub kelvins: BTreeMap<Uuid, u32>,
    /// The fixtures with a color temperature slot that change together with
    /// the owner, the owner among them, for such a slot. Sorted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub group: Vec<Uuid>,
}

/// What one fixture's light shows while a preset is selected (12.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneLightingEntry {
    /// The fixture occurrence, which is also the id of its light.
    pub fixture: Uuid,
    pub lumens: u32,
    pub kelvin: u32,
    pub on: bool,
}

/// An option of a lighting slot (12.3, 12.4; Q-147). A light the preset
/// does not list keeps the values `lights` gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneLightingPreset {
    pub id: Uuid,
    pub name: String,
    /// Sorted by fixture.
    pub entries: Vec<SceneLightingEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LightDirection {
    Down,
}

/// A physical light (12.4) at its fixture's footprint center and bottom.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneLight {
    /// The fixture occurrence.
    pub id: Uuid,
    pub kind: LightKind,
    pub lumens: u32,
    pub kelvin: u32,
    pub ies: Option<AssetRef>,
    pub position: [Length; 3],
    /// Down for spot and rect lights; none for point lights.
    pub direction: Option<LightDirection>,
    /// The full beam angle of a spot light, when the document gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cone_degrees: Option<u32>,
    /// The extent of a fluorescent fixture's tube array along world X and Y:
    /// the size of its rect light.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[Length; 2]>,
    /// Quarter turns counterclockwise of a fixture with a profile, 1 to 3;
    /// absent when it is not turned. It turns the profile's 0 degree plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quarter_turns: Option<u8>,
}

/// A named viewpoint (12.6); `z` is the absolute eye height.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SceneBookmark {
    pub id: Uuid,
    pub name: String,
    pub storey: Uuid,
    pub x: Length,
    pub y: Length,
    pub z: Length,
    /// Plan heading in thousandths of a degree, 0 = east, counterclockwise.
    pub heading_millidegrees: u32,
    /// Whether the eye height is still the Proposed default.
    pub eye_height_proposed: bool,
}

/// The content of scene.json (11.3, Q-59).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub schema_version: u32,
    pub unit: Unit,
    pub coordinate_system: CoordinateSystem,
    pub project: SceneProject,
    /// Where the building stands, for the sun by date and time (T-603);
    /// absent while the document has no site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<SceneSite>,
    pub storeys: Vec<SceneStorey>,
    pub fiducials: Vec<Fiducial>,
    pub elements: Vec<SceneElement>,
    /// Every material, by id; every material slot of an element names one.
    pub materials: Vec<SceneMaterial>,
    pub variant_slots: Vec<SceneVariantSlot>,
    /// The options of the lighting slots, by id; absent while there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lighting_presets: Vec<SceneLightingPreset>,
    pub lights: Vec<SceneLight>,
    /// Every value still at its Proposed default (7.4, 12.4).
    pub proposed_items: Vec<RequiredParameter>,
    pub camera_bookmarks: Vec<SceneBookmark>,
    pub default_walk_start: Option<Uuid>,
}

/// The JSON Schema of scene.json, pretty-printed with sorted keys and a
/// trailing newline: the content of schemas/scene.schema.json.
pub fn scene_schema_json() -> Result<String, CanonicalError> {
    to_pretty_json(&schemars::schema_for!(Scene))
}
