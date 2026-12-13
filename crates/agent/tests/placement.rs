//! T-328 (spec 8.2, 8.6, P2; DEC-36; FEEDBACK-3 item 8): the agent is told to
//! place a floor item by what the user said, with no coordinates of its own.
//! The resolution itself is core's, tested in `archviz-core`.

use archviz_agent::SYSTEM_PROMPT;

#[test]
fn the_prompt_says_to_place_by_surroundings_and_never_by_computed_coordinates() {
    for needed in [
        "against",
        "gap_from",
        "centered_on",
        "anchor",
        "never by coordinates you work out",
        "never nudge it yourself",
    ] {
        assert!(SYSTEM_PROMPT.contains(needed), "prompt lacks {needed:?}");
    }
}

#[test]
fn the_prompt_says_a_row_is_one_call_each_item_placed_from_the_one_before() {
    // T-338 (c).
    for needed in [
        "A row of items is one propose_edit call",
        "each item placed from the one before",
        "the `id` you gave that earlier command",
    ] {
        assert!(SYSTEM_PROMPT.contains(needed), "prompt lacks {needed:?}");
    }
}
