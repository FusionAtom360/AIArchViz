//! The Proxy form of a material (spec 10.1, Q-140): parametric base color,
//! roughness and metallic values with no textures. Every material has one, so
//! every material slot always resolves.
//!
//! Roughness and metallic are integer thousandths, 0 to 1000, because core
//! holds no floating point; a reader divides by 1000.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

/// A value from 0 to 1000, in thousandths (Q-140). Serialized as a bare
/// integer; anything else does not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub struct Thousandths(u16);

impl Thousandths {
    /// The largest value: 1000, or 1.0.
    pub const MAX: u16 = 1000;

    /// `value` if it is at most 1000.
    pub fn new(value: u16) -> Option<Self> {
        (value <= Self::MAX).then_some(Thousandths(value))
    }
}

impl TryFrom<u16> for Thousandths {
    type Error = String;

    fn try_from(value: u16) -> Result<Self, String> {
        Thousandths::new(value).ok_or_else(|| format!("{value} is above 1000 thousandths"))
    }
}

impl From<Thousandths> for u16 {
    fn from(t: Thousandths) -> u16 {
        t.0
    }
}

impl JsonSchema for Thousandths {
    fn schema_name() -> Cow<'static, str> {
        "Thousandths".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "integer", "minimum": 0, "maximum": 1000 })
    }
}

/// The Proxy values of a material: sRGB base color, roughness and metallic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProxyValues {
    /// sRGB, 0 to 255 per channel.
    pub base_color: [u8; 3],
    pub roughness: Thousandths,
    pub metallic: Thousandths,
}

impl ProxyValues {
    /// Values from a color and thousandths, if both are at most 1000.
    pub fn new(base_color: [u8; 3], roughness: u16, metallic: u16) -> Option<Self> {
        Some(ProxyValues {
            base_color,
            roughness: Thousandths::new(roughness)?,
            metallic: Thousandths::new(metallic)?,
        })
    }

    /// These values with another base color: the downgrade of 10.2 takes the
    /// mean of the base color map and keeps the rest.
    pub fn with_base_color(self, base_color: [u8; 3]) -> Self {
        ProxyValues { base_color, ..self }
    }
}

/// Mid grey, half rough, not metal: a Proxy material created with no values.
impl Default for ProxyValues {
    fn default() -> Self {
        ProxyValues {
            base_color: [128, 128, 128],
            roughness: Thousandths(500),
            metallic: Thousandths(0),
        }
    }
}

/// What makes a Proxy material glass (T-557): how much of it is haze, the
/// light it lets through and how rough its surface is. It has no textures,
/// and its index of refraction is fixed in the runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Transparency {
    /// 0 is perfectly clear and 1000 opaque.
    pub opacity: Thousandths,
    /// sRGB, 0 to 255 per channel.
    pub tint: [u8; 3],
    pub roughness: Thousandths,
}

/// The catalog gypsum board (Q-140).
pub const GYPSUM_BOARD: ProxyValues = ProxyValues {
    base_color: [235, 235, 230],
    roughness: Thousandths(900),
    metallic: Thousandths(0),
};

/// The catalog wood stud (Q-140).
pub const WOOD_STUD: ProxyValues = ProxyValues {
    base_color: [196, 154, 108],
    roughness: Thousandths(800),
    metallic: Thousandths(0),
};

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_thousandths_value_is_0_to_1000() {
        assert_eq!(Thousandths::new(0).map(u16::from), Some(0));
        assert_eq!(Thousandths::new(1000).map(u16::from), Some(1000));
        assert_eq!(Thousandths::new(1001), None);
        assert!(serde_json::from_str::<Thousandths>("1001").is_err());
        assert!(serde_json::from_str::<Thousandths>("-1").is_err());
        assert!(serde_json::from_str::<Thousandths>("0.5").is_err());
    }

    #[test]
    fn the_default_is_mid_grey_half_rough_and_not_metal() {
        let p = ProxyValues::default();
        assert_eq!(p.base_color, [128, 128, 128]);
        assert_eq!(u16::from(p.roughness), 500);
        assert_eq!(u16::from(p.metallic), 0);
    }

    #[test]
    fn the_catalog_values_are_the_declared_ones() {
        assert_eq!(GYPSUM_BOARD.base_color, [235, 235, 230]);
        assert_eq!(u16::from(GYPSUM_BOARD.roughness), 900);
        assert_eq!(u16::from(GYPSUM_BOARD.metallic), 0);
        assert_eq!(WOOD_STUD.base_color, [196, 154, 108]);
        assert_eq!(u16::from(WOOD_STUD.roughness), 800);
        assert_eq!(u16::from(WOOD_STUD.metallic), 0);
    }

    #[test]
    fn values_are_written_as_integers() -> Result<(), serde_json::Error> {
        let text = serde_json::to_string(&GYPSUM_BOARD)?;
        assert_eq!(
            text,
            r#"{"base_color":[235,235,230],"roughness":900,"metallic":0}"#
        );
        Ok(())
    }

    #[test]
    fn values_out_of_range_or_fractional_are_refused() {
        for bad in [
            r#"{"base_color":[1,2,3],"roughness":1001,"metallic":0}"#,
            r#"{"base_color":[1,2,256],"roughness":1,"metallic":0}"#,
            r#"{"base_color":[1,2,3],"roughness":0.5,"metallic":0}"#,
            r#"{"base_color":[1,2,3],"roughness":1,"metallic":0,"extra":1}"#,
        ] {
            assert!(serde_json::from_str::<ProxyValues>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_downgrade_takes_the_mean_base_color_and_keeps_the_rest() {
        let mut p = WOOD_STUD;
        p = p.with_base_color([1, 2, 3]);
        assert_eq!(p.base_color, [1, 2, 3]);
        assert_eq!(p.roughness, WOOD_STUD.roughness);
        assert_eq!(p.metallic, WOOD_STUD.metallic);
    }

    proptest! {
        #[test]
        fn values_round_trip_through_json(
            c in any::<[u8; 3]>(), r in 0u16..=1000, m in 0u16..=1000,
        ) {
            let p = ProxyValues::new(c, r, m).ok_or(TestCaseError::fail("in range"))?;
            let text = serde_json::to_string(&p).map_err(|e| TestCaseError::fail(e.to_string()))?;
            let back: ProxyValues =
                serde_json::from_str(&text).map_err(|e| TestCaseError::fail(e.to_string()))?;
            prop_assert_eq!(back, p);
        }

        #[test]
        fn a_value_above_1000_is_never_built(v in 1001u16..) {
            prop_assert_eq!(Thousandths::new(v), None);
            prop_assert!(ProxyValues::new([0; 3], v, 0).is_none());
            prop_assert!(ProxyValues::new([0; 3], 0, v).is_none());
        }
    }
}
