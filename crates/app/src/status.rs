//! The status line (T-204b, Q-81 (a)): the one place the app shows its
//! messages, in the bottom bar. The current mode's instruction comes first,
//! then the last message (a commit, a discard, a refusal or an error), then
//! the pointer coordinates.

/// Separates the three parts of the status line.
pub const SEPARATOR: &str = "   |   ";

/// The status row's height, the same in every mode and view (T-235).
pub const ROW_HEIGHT: f32 = 22.0;

/// The width of the slot at the right of the row that holds the pointer
/// coordinates (T-235).
pub const COORDINATE_SLOT: f32 = 440.0;

/// The most the scene package's state takes of the coordinate slot (T-666).
pub const PACKAGE_SLOT: f32 = 200.0;

/// The words for a package that is up to date.
pub const PACKAGE_CURRENT: &str = "Package up to date";

/// The space between the instruction and message and the coordinate slot.
pub const GAP: f32 = 12.0;

/// The width the instruction and message have in a window `window` px wide
/// (the bar's side margins are 8 px each).
#[cfg(test)]
pub fn text_width(window: f32) -> f32 {
    window - 16.0 - COORDINATE_SLOT - GAP
}

/// The status line: the parts that are not empty, in the order instruction,
/// message, coordinates.
pub fn line(instruction: &str, message: &str, coordinates: &str) -> String {
    [instruction, message, coordinates]
        .into_iter()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(SEPARATOR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instruction_then_message_then_coordinates() {
        assert_eq!(
            line(
                "pick the first reference",
                "Walls: discarded.",
                "x 0'-1\"  y 0'-2\""
            ),
            "pick the first reference   |   Walls: discarded.   |   x 0'-1\"  y 0'-2\""
        );
    }

    #[test]
    fn empty_parts_are_left_out() {
        assert_eq!(line("Select", "", "x 0'-0\""), "Select   |   x 0'-0\"");
        assert_eq!(line("Select", " ", ""), "Select");
        assert_eq!(line("", "", ""), "");
    }
}
