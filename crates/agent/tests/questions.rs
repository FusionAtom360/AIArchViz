//! T-336 (spec 9.2, P6; USABILITY-1 F-3, F-4, F-6, F-7; USABILITY-2 G-2,
//! G-4): the prompt asks only what the user's words leave open, in words the
//! user can answer, and leaves floor items determined. One test per rule.

use crate::common;

use archviz_agent::{HostTools, SYSTEM_PROMPT, Tools};

fn needs(rule: &str, phrases: &[&str]) {
    for p in phrases {
        assert!(SYSTEM_PROMPT.contains(p), "rule {rule}: prompt lacks {p:?}");
    }
}

#[test]
fn a_question_names_a_compass_direction_or_a_wall_label_never_an_unseen_dimension() {
    needs(
        "F-3",
        &[
            "Ask which wall or which way by its compass direction or its label",
            "never by a dimension the user has not seen",
        ],
    );
}

#[test]
fn against_a_wall_is_centered_unless_the_user_says_otherwise() {
    needs(
        "F-4 centered",
        &["An item against a wall is centered along it unless the user says otherwise"],
    );
}

#[test]
fn a_question_is_asked_only_about_what_the_words_leave_open_and_never_while_a_proposal_depends_on_it()
 {
    needs(
        "F-4 open",
        &[
            "Ask only about what the user's words leave open",
            "never while a proposal that depends on the answer is pending",
        ],
    );
}

#[test]
fn a_size_side_or_spacing_the_user_gave_is_never_asked_again() {
    needs(
        "G-4",
        &["Never ask again for a size, side, direction or spacing the user already gave"],
    );
}

#[test]
fn a_floor_item_gets_the_dimension_step_and_propose_edit_says_so() {
    needs(
        "F-6 prompt",
        &["After you place a floor item (a bed, a bench, a table), call determining_dimensions"],
    );
    let shared = common::project(&common::temp("t336-items"), "blank", None);
    let tools = HostTools::new(&shared).definitions();
    let propose = tools
        .iter()
        .find(|t| t.name == "propose_edit")
        .unwrap_or_else(|| panic!("propose_edit missing"));
    assert!(
        propose
            .description
            .contains("After place_occurrence, as after geometry, call determining_dimensions"),
        "{}",
        propose.description
    );
}

#[test]
fn the_closing_message_gives_feet_and_walls_and_leaves_defaults_to_the_panel() {
    needs(
        "F-7",
        &[
            "Close with the result in feet and walls",
            "leave Proposed defaults to the Required parameters panel",
            "no tool names",
        ],
    );
}

/// T-339 (a): a source says who gave the length.
#[test]
fn user_stated_is_only_for_a_length_the_user_said() {
    needs(
        "T-339 a",
        &[
            "Use source \"user_stated\" only for a length the user said",
            "never for one core works out",
        ],
    );
}

/// T-339 (d): a shop's openings are asked about by wall, never by size.
#[test]
fn a_door_or_window_size_is_proposed_and_never_asked() {
    needs(
        "T-339 d",
        &["Never ask for the width or height of a door or window: leave them null"],
    );
}

/// T-339 (b): the prompt and the tool agree on how a question is asked.
#[test]
fn a_question_by_wall_is_what_ask_user_accepts() {
    needs(
        "T-339 b",
        &["question that names a dimension of the room (\"the 12-foot side\") is refused"],
    );
}

/// T-339 (usability rerun of 2026-12-13): the row scenario asked which face
/// and which way a bench runs, which its goal and the plan already settle.
#[test]
fn an_item_against_a_wall_has_its_width_along_it_and_its_room_face_is_not_asked() {
    needs(
        "T-339 e",
        &[
            "its width runs along that wall unless the user says otherwise",
            "`rotation` 0 for a north or south wall and 1 for an east or west wall",
            "The room face of a wall is the side toward the inside of the room",
        ],
    );
}
