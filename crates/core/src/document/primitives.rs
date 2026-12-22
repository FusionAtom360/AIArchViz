//! Values every entity is made of: sources, rotations, hashes and points.

use super::*;

/// The schema version this build reads and writes.
pub const SCHEMA_VERSION: u32 = 1;

/// Where a value came from (spec 7.2).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    UserStated,
    Measured,
    Derived,
    Proposed,
    Imported,
}

/// A value together with its source (Q-4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sourced<T> {
    pub value: T,
    pub source: Source,
}

/// A rotation in plan: a whole number of quarter turns counterclockwise
/// (D-5, Q-5). Serialized as the integer 0, 1, 2 or 3.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct QuarterTurns(u8);

impl QuarterTurns {
    /// `turns` quarter turns counterclockwise, if `turns` is 0 to 3.
    pub const fn new(turns: u8) -> Option<Self> {
        if turns < 4 {
            Some(QuarterTurns(turns))
        } else {
            None
        }
    }

    pub const fn turns(self) -> u8 {
        self.0
    }

    pub(crate) fn is_zero(&self) -> bool {
        self.0 == 0
    }
}

impl TryFrom<u8> for QuarterTurns {
    type Error = String;

    fn try_from(turns: u8) -> Result<Self, String> {
        QuarterTurns::new(turns).ok_or_else(|| format!("{turns} quarter turns is not 0 to 3"))
    }
}

impl From<QuarterTurns> for u8 {
    fn from(q: QuarterTurns) -> u8 {
        q.0
    }
}

impl JsonSchema for QuarterTurns {
    fn schema_name() -> Cow<'static, str> {
        "QuarterTurns".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "integer", "minimum": 0, "maximum": 3 })
    }
}

/// A heading in plan in thousandths of a degree, 0 = +X (east),
/// counterclockwise, in [0, 360000) (Q-5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct Millidegrees(u32);

impl Millidegrees {
    /// One full turn.
    pub const TURN: u32 = 360_000;

    /// `value` millidegrees, if it is below one full turn.
    pub const fn new(value: u32) -> Option<Self> {
        if value < Self::TURN {
            Some(Millidegrees(value))
        } else {
            None
        }
    }

    pub const fn value(self) -> u32 {
        self.0
    }

    /// The heading of an axis direction: 0, 90,000, 180,000 or 270,000.
    pub const fn of_direction(direction: Direction) -> Self {
        Millidegrees(match direction {
            Direction::PosX => 0,
            Direction::PosY => 90_000,
            Direction::NegX => 180_000,
            Direction::NegY => 270_000,
        })
    }
}

impl TryFrom<u32> for Millidegrees {
    type Error = String;

    fn try_from(value: u32) -> Result<Self, String> {
        Millidegrees::new(value).ok_or_else(|| format!("{value} millidegrees is not below 360000"))
    }
}

impl From<Millidegrees> for u32 {
    fn from(m: Millidegrees) -> u32 {
        m.0
    }
}

impl JsonSchema for Millidegrees {
    fn schema_name() -> Cow<'static, str> {
        "Millidegrees".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "integer", "minimum": 0, "maximum": 359_999 })
    }
}

/// A SHA-256 content hash written `sha256:` plus 64 lowercase hex digits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ContentHash(String);

impl ContentHash {
    /// The hash in its written form, if `text` is in that form.
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text.strip_prefix("sha256:")?;
        let ok = hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        ok.then(|| ContentHash(text.to_string()))
    }

    /// The hash of a 32-byte SHA-256 digest.
    pub fn from_digest(digest: [u8; 32]) -> Self {
        let mut text = String::from("sha256:");
        for byte in digest {
            text.push_str(&format!("{byte:02x}"));
        }
        ContentHash(text)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ContentHash {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        ContentHash::parse(&text).ok_or_else(|| format!("{text:?} is not sha256:<64 hex digits>"))
    }
}

impl From<ContentHash> for String {
    fn from(h: ContentHash) -> String {
        h.0
    }
}

impl JsonSchema for ContentHash {
    fn schema_name() -> Cow<'static, str> {
        "ContentHash".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "string", "pattern": "^sha256:[0-9a-f]{64}$" })
    }
}

/// A point in plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub x: Length,
    pub y: Length,
}

/// A pixel position in an underlay image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PixelPoint {
    pub x: i64,
    pub y: i64,
}
