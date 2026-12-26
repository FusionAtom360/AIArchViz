//! The building: storeys, datums, nodes, walls, openings and spaces.

use super::*;

/// A plan axis.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    X,
    Y,
}

/// A compass direction along a plan axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    PosX,
    NegX,
    PosY,
    NegY,
}

/// A side of a wall, looking from node_a to node_b (6.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WallSide {
    Left,
    Right,
}

/// An edge or the center of an opening along its host wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OpeningEdge {
    Start,
    End,
    Center,
}

/// A side of an occurrence footprint, in the occurrence's own frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ItemSide {
    Front,
    Back,
    Left,
    Right,
}

/// A geometric reference that dimensions and constraints name (6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Reference {
    Node {
        node: Uuid,
    },
    /// `boundary` counts layer boundaries from the `side` finish face
    /// inward: 0 is that face, the number of layers is the opposite face (Q-16).
    WallFace {
        wall: Uuid,
        side: WallSide,
        boundary: u32,
    },
    WallCenter {
        wall: Uuid,
    },
    OpeningEdge {
        opening: Uuid,
        edge: OpeningEdge,
    },
    ItemEdge {
        item: Uuid,
        side: ItemSide,
    },
    ItemCenter {
        item: Uuid,
    },
    Datum {
        datum: Uuid,
    },
}

/// Free-form property values: no decimals (Q-8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PropertyValue {
    String(String),
    Integer(i64),
    Boolean(bool),
    Length(Length),
}

/// Named properties, sorted by name.
pub type Properties = BTreeMap<String, PropertyValue>;

/// The project (IfcProject).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub id: Uuid,
    pub name: String,
    /// The unit of a bare number typed by the user (5.2, Q-9).
    pub default_unit: ProjectUnit,
}

/// The building (IfcBuilding).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Building {
    pub id: Uuid,
    pub name: String,
}

/// A storey (IfcBuildingStorey).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Storey {
    pub name: String,
    pub elevation: Sourced<Length>,
    pub floor_to_floor: Sourced<Length>,
    pub default_ceiling_height: Sourced<Length>,
}

/// The shape of a datum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DatumGeometry {
    /// A point; anchors both axes.
    Point { x: Length, y: Length },
    /// The line x = constant; anchors the X axis.
    XLine { x: Length },
    /// The line y = constant; anchors the Y axis.
    YLine { y: Length },
}

/// A named point or line anchoring an axis (IfcGrid).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Datum {
    pub name: String,
    pub geometry: DatumGeometry,
}

/// How walls meet at a node (6.1). Derived.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JoinType {
    /// No wall ends here.
    Isolated,
    /// One wall ends here, square.
    FreeEnd,
    /// Two collinear walls meet end to end, square (Q-19).
    Straight,
    /// Two walls, mitered.
    L,
    /// Three walls; the lowest join_priority runs through.
    T,
    /// Four walls; the lowest join_priority runs through.
    X,
}

/// A polyline vertex. Position and join type are solved and stored (Q-7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub x: Length,
    pub y: Length,
    pub join: JoinType,
    /// Proposed while an approximate move set `x` and nothing has stated it
    /// since; otherwise absent (DEC-34 (1)).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_source: Option<Source>,
    /// As `x_source`, for `y`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_source: Option<Source>,
}

/// Whether an element exists, is new work, or is to be removed (6.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Function {
    Existing,
    New,
    Demolished,
}

/// Where a wall's top is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WallTop {
    /// The storey's floor-to-floor height.
    Storey,
    /// An explicit height above the wall's base.
    Height { height: Sourced<Length> },
    /// The underside of this roof: sloped along the slope, level at the
    /// underside on the higher face across it (DEC-6). Derived.
    Roof { roof: Uuid },
}

/// A wall (IfcWall).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Wall {
    pub label: Label,
    pub storey: Uuid,
    pub node_a: Uuid,
    pub node_b: Uuid,
    /// From node_a to node_b; set at creation, never changed by solving (Q-12).
    pub direction: Direction,
    pub layer_set: Uuid,
    /// From the reference line to the left face (6.1).
    pub left_extent: Sourced<Length>,
    pub base_offset: Sourced<Length>,
    pub top: WallTop,
    pub join_priority: u32,
    pub function: Function,
}

/// One material layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub material: Uuid,
    pub thickness: Sourced<Length>,
    pub core: bool,
}

/// Layers ordered left to right (IfcMaterialLayerSet).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayerSet {
    pub name: String,
    pub layers: Vec<Layer>,
}

/// What fills an opening.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OpeningKind {
    Opening,
    Door,
    Window,
}

/// An opening, door or window in a host wall (IfcOpeningElement, IfcDoor, IfcWindow).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Opening {
    pub kind: OpeningKind,
    pub host: Uuid,
    /// The along-wall reference the opening is positioned from.
    pub reference: Reference,
    /// Which edge of the opening sits `offset` from `reference`.
    pub anchor: OpeningEdge,
    /// From the reference to the anchor edge, positive toward the host's
    /// node_b (Q-20).
    pub offset: Sourced<Length>,
    /// Solved coordinate of the start edge (the one nearer the host's
    /// node_a) on the host's along axis. Derived and stored (Q-7, Q-20).
    pub start: Length,
    pub width: Sourced<Length>,
    pub height: Sourced<Length>,
    pub sill: Sourced<Length>,
    /// The opening is centered on its host (Q-126): core derives `offset` as
    /// half the host's length and keeps it so when the host is resized. An
    /// explicit offset clears it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub centered: bool,
    /// How a door or window is built and works (DEC-61); a plain opening
    /// has none, and so does a document made before styles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<OpeningStyle>,
    /// A door's own material (T-627): a built-in door finish or one of the
    /// project's. Without one the style's finish is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<Uuid>,
}

pub(crate) fn is_false(b: &bool) -> bool {
    !*b
}

/// A rectilinear boundary given explicitly or taken from spaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Boundary {
    Explicit {
        points: Vec<Point>,
    },
    /// The space's outline: its walls' inner faces.
    FromSpace {
        space: Uuid,
    },
    /// The union of the spaces and the walls bounding them, out to each
    /// bounding wall's far face (DEC-5).
    FromSpaces {
        spaces: Vec<Uuid>,
    },
}

/// A floor slab (IfcSlab).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Slab {
    pub storey: Uuid,
    pub boundary: Boundary,
    pub thickness: Sourced<Length>,
    pub elevation: Sourced<Length>,
    /// The floor's finish on a slab drawn from its own polygon (DEC-210).
    /// One made from rooms takes theirs, and this is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<Uuid>,
}

/// A ceiling (IfcCovering).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ceiling {
    pub storey: Uuid,
    pub boundary: Boundary,
    pub thickness: Sourced<Length>,
    /// None means the storey's default ceiling height (DEC-21).
    pub elevation: Option<Sourced<Length>>,
    /// The finish on a ceiling that is not made from one room (DEC-210).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<Uuid>,
}

/// Finish materials of a space.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Finishes {
    pub floor: Option<Uuid>,
    pub walls: Option<Uuid>,
    pub ceiling: Option<Uuid>,
}

/// A space (IfcSpace). The boundary is derived and stored (Q-7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Space {
    pub storey: Uuid,
    pub name: String,
    /// A point inside the room; the boundary is the region around it that
    /// the storey's walls enclose (Q-24).
    pub seed: Point,
    pub boundary: Vec<Point>,
    pub finishes: Finishes,
}
