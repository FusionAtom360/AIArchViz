//! The catalog materials of styled doors and windows (T-557; DEC-67), and
//! which of them each slot of a style's model takes.
//!
//! They are not stored in documents: an export names them by these ids. The
//! values are the owner's. A door may be given another material (T-627): one
//! of [`OpeningMaterial::DOOR_FINISHES`], whose textures the Scene Package
//! writer makes, or one of the project's.

use crate::document::{Authority, Fidelity, Material, Opening, OpeningStyle, Properties, TileSize};
use crate::identity::{PROJECT_NAMESPACE, Uuid};
use crate::length::Length;
use crate::proxy::{ProxyValues, Thousandths, Transparency};

/// A catalog material of an opening.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OpeningMaterial {
    ClearGlass,
    WhiteVinylFrame,
    PaintedWoodDoor,
    PaintedSteel,
    BrushedSteel,
    WoodVeneerDoor,
    BlackSteelHardware,
    SatinNickel,
}

/// Name, key of the id, sRGB base color, roughness and metallic.
type Row = (&'static str, &'static str, [u8; 3], u16, u16);

/// Clear glass: its haze, the light it lets through and its roughness.
const GLASS: (u16, [u8; 3], u16) = (0, [235, 245, 245], 20);

impl OpeningMaterial {
    pub const ALL: [OpeningMaterial; 8] = [
        OpeningMaterial::ClearGlass,
        OpeningMaterial::WhiteVinylFrame,
        OpeningMaterial::PaintedWoodDoor,
        OpeningMaterial::PaintedSteel,
        OpeningMaterial::BrushedSteel,
        OpeningMaterial::WoodVeneerDoor,
        OpeningMaterial::BlackSteelHardware,
        OpeningMaterial::SatinNickel,
    ];

    /// The textured finishes a door can be given.
    pub const DOOR_FINISHES: [OpeningMaterial; 4] = [
        OpeningMaterial::PaintedWoodDoor,
        OpeningMaterial::WoodVeneerDoor,
        OpeningMaterial::PaintedSteel,
        OpeningMaterial::BrushedSteel,
    ];

    /// The size of one repeat of a finish's texture, in inches; None for a
    /// material without one.
    fn tile_inches(self) -> Option<[i64; 2]> {
        match self {
            Self::PaintedWoodDoor => Some([24, 48]),
            // Wide enough that a knot seldom shows twice on a leaf.
            Self::WoodVeneerDoor => Some([32, 64]),
            Self::PaintedSteel | Self::BrushedSteel => Some([24, 24]),
            _ => None,
        }
    }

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
            Self::PaintedWoodDoor => ("Painted wood", "painted_wood_door", [234, 234, 231], 400, 0),
            Self::PaintedSteel => (
                "White painted steel",
                "painted_steel",
                [232, 233, 232],
                450,
                0,
            ),
            Self::BrushedSteel => ("Brushed steel", "brushed_steel", [200, 202, 204], 450, 600),
            Self::WoodVeneerDoor => ("Wood veneer", "wood_veneer_door", [222, 190, 146], 250, 0),
            Self::BlackSteelHardware => (
                "Black steel hardware",
                "black_steel_hardware",
                [30, 30, 32],
                450,
                900,
            ),
            Self::SatinNickel => ("Satin nickel", "satin_nickel", [208, 202, 190], 350, 600),
        }
    }

    /// The same in every package.
    pub fn id(self) -> Uuid {
        Uuid::derive(PROJECT_NAMESPACE, "catalog_material", self.row().1)
    }

    pub fn of_id(id: Uuid) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.id() == id)
    }

    pub fn name(self) -> &'static str {
        self.row().0
    }

    /// Its values. A finish is a Library material with a tile size; its
    /// texture is not an asset of the project.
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
            tile_size: self.tile_inches().map(|[width, height]| {
                let inches = |n: i64| Length::from_nanometers(n * 25_400_000);
                TileSize {
                    width: inches(width),
                    height: inches(height),
                    authority: Authority::ProposedDefault,
                }
            }),
            fidelity: match self.tile_inches() {
                Some(_) => Fidelity::Library,
                None => Fidelity::Proxy,
            },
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
        (OpeningStyle::Garage { .. }, "panel") => PaintedSteel,
        (OpeningStyle::Garage { .. }, "track") => BrushedSteel,
        (OpeningStyle::Barn { .. }, "leaf") => WoodVeneerDoor,
        // A hinged door's knobs and hinges (DEC-498).
        (OpeningStyle::Hinged { .. }, "hardware") => SatinNickel,
        (_, "hardware") => BlackSteelHardware,
        _ => return None,
    })
}

/// The id of the material of the slot `slot` of `opening`'s model: the
/// door's own material on the part that moves (its leaf or its panels), else
/// the style's [`opening_slot_material`].
pub fn opening_slot_material_id(opening: &Opening, slot: &str) -> Option<Uuid> {
    let style = opening.style.as_ref()?;
    let own = opening_slot_material(style, slot)?.id();
    let moving = matches!(
        (style, slot),
        (
            OpeningStyle::Hinged { .. } | OpeningStyle::Barn { .. },
            "leaf"
        ) | (OpeningStyle::Garage { .. }, "panel")
    );
    Some(opening.material.filter(|_| moving).unwrap_or(own))
}

#[cfg(test)]
mod tests;
