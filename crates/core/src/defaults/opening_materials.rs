//! The catalog materials of styled doors and windows (T-557; DEC-67), and
//! which of them each slot of a style's model takes.
//!
//! They are not stored in documents: an export names them by these ids. The
//! values are the owner's, and no opening chooses another.

use crate::document::{Fidelity, Material, OpeningStyle, Properties};
use crate::identity::{PROJECT_NAMESPACE, Uuid};
use crate::proxy::{ProxyValues, Thousandths, Transparency};

/// A catalog material of an opening.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OpeningMaterial {
    ClearGlass,
    WhiteVinylFrame,
    PaintedWoodDoor,
    SteelGaragePanel,
    WeatheredBarnLeaf,
    BlackSteelHardware,
}

/// Name, key of the id, sRGB base color, roughness and metallic.
type Row = (&'static str, &'static str, [u8; 3], u16, u16);

/// Clear glass: its haze, the light it lets through and its roughness.
const GLASS: (u16, [u8; 3], u16) = (0, [235, 245, 245], 20);

impl OpeningMaterial {
    pub const ALL: [OpeningMaterial; 6] = [
        OpeningMaterial::ClearGlass,
        OpeningMaterial::WhiteVinylFrame,
        OpeningMaterial::PaintedWoodDoor,
        OpeningMaterial::SteelGaragePanel,
        OpeningMaterial::WeatheredBarnLeaf,
        OpeningMaterial::BlackSteelHardware,
    ];

    fn row(self) -> Row {
        match self {
            Self::ClearGlass => ("Clear glass", "clear_glass", GLASS.1, GLASS.2, 0),
            Self::WhiteVinylFrame => (
                "White vinyl frame",
                "white_vinyl_frame",
                [240, 240, 236],
                400,
                0,
            ),
            Self::PaintedWoodDoor => (
                "Painted wood door",
                "painted_wood_door",
                [225, 220, 210],
                500,
                0,
            ),
            Self::SteelGaragePanel => (
                "Steel garage panel",
                "steel_garage_panel",
                [200, 202, 204],
                450,
                600,
            ),
            Self::WeatheredBarnLeaf => (
                "Weathered wood barn leaf",
                "weathered_wood_barn_leaf",
                [130, 112, 94],
                850,
                0,
            ),
            Self::BlackSteelHardware => (
                "Black steel hardware",
                "black_steel_hardware",
                [30, 30, 32],
                450,
                900,
            ),
        }
    }

    /// The same in every package.
    pub fn id(self) -> Uuid {
        Uuid::derive(PROJECT_NAMESPACE, "catalog_material", self.row().1)
    }

    pub fn of_id(id: Uuid) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.id() == id)
    }

    /// Its Proxy form; it has no texture set.
    pub fn material(self) -> Material {
        let (name, _, color, roughness, metallic) = self.row();
        // Every value of the table is at most 1000, so the defaults are never
        // taken.
        let proxy = ProxyValues::new(color, roughness, metallic).unwrap_or_default();
        let (opacity, tint, glass_roughness) = GLASS;
        let transparency = (self == Self::ClearGlass)
            .then(|| {
                Some(Transparency {
                    opacity: Thousandths::new(opacity)?,
                    tint,
                    roughness: Thousandths::new(glass_roughness)?,
                })
            })
            .flatten();
        Material {
            name: name.to_string(),
            asset: None,
            tile_size: None,
            fidelity: Fidelity::Proxy,
            proxy,
            transparency,
            properties: Properties::default(),
        }
    }
}

/// The material of the slot `slot` of a model in `style`; None for a slot the
/// style does not have.
pub fn opening_slot_material(style: &OpeningStyle, slot: &str) -> Option<OpeningMaterial> {
    use OpeningMaterial::*;
    Some(match (style, slot) {
        (OpeningStyle::Slider2, "frame" | "sash") => WhiteVinylFrame,
        (OpeningStyle::Slider2, "glass") => ClearGlass,
        (OpeningStyle::Hinged { .. }, "frame" | "leaf") => PaintedWoodDoor,
        (OpeningStyle::Garage { .. }, "panel" | "track") => SteelGaragePanel,
        (OpeningStyle::Barn { .. }, "leaf") => WeatheredBarnLeaf,
        (_, "hardware") => BlackSteelHardware,
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
