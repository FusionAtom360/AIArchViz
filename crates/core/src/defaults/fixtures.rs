//! Catalog version 11: the sizes and light values of the procedural light
//! fixtures (T-560; DEC-65). Every value is Proposed when applied. Version 13
//! adds the color temperatures a fixture can offer (T-562; DEC-85).

use crate::length::Length;

const IN: i64 = 25_400_000;

const fn inches(sixteenths: i64) -> Length {
    Length::from_nanometers(IN / 16 * sixteenths)
}

/// The apertures of a recessed can light, and the lumens of each.
pub const CAN_APERTURES: [(Length, u32); 3] = [
    (inches(4 * 16), 600),
    (inches(5 * 16), 700),
    (inches(6 * 16), 800),
];
/// Color temperature of a can light.
pub const CAN_KELVIN: u32 = 3000;
/// The full beam angle of a can light, whole degrees.
pub const CAN_CONE: u32 = 90;
/// How much wider than its aperture the trim ring is.
pub const CAN_TRIM_EXTRA: Length = inches(20);
/// How far the trim stands below the ceiling underside.
pub const CAN_DEPTH: Length = inches(4);
/// How far the baffle's lower edge is above the trim's face.
pub const CAN_BAFFLE_RECESS: Length = inches(1);
/// The lens face above the trim's face: 1/16 in below the ceiling.
pub const CAN_LENS_RECESS: Length = inches(3);
/// Width of the baffle ring inside the aperture.
pub const CAN_BAFFLE_WIDTH: Length = inches(4);

/// Tube counts of a fluorescent strip.
pub const TUBE_COUNTS: [u32; 3] = [1, 2, 4];
/// Overall lengths of a fluorescent strip: the nominal 2, 4 and 8 ft.
pub const STRIP_LENGTHS: [Length; 3] = [inches(24 * 16), inches(48 * 16), inches(96 * 16)];
/// Lumens of one tube for each 2 ft of nominal length.
pub const TUBE_LUMENS_PER_2FT: u32 = 1250;
/// Color temperature of a fluorescent strip.
pub const STRIP_KELVIN: u32 = 4000;
/// The color temperatures a fixture can offer in the viewer, ascending.
pub const COLOR_TEMPERATURES: [u32; 5] = [2700, 3000, 3500, 4000, 5000];
/// Tube diameter.
pub const TUBE_DIAMETER: Length = inches(16);
/// Center to center across the tubes; the strip is one diameter wider than
/// its tubes at this pitch.
pub const TUBE_PITCH: Length = inches(2 * 16);
/// Length of the socket at each end of the tubes.
pub const SOCKET_LENGTH: Length = inches(8);
/// Height of the housing above the tubes.
pub const HOUSING_HEIGHT: Length = inches(24);
/// Side of the square stem of a hung strip.
pub const STEM_SIDE: Length = inches(8);
