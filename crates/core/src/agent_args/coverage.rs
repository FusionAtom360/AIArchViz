//! Which core commands the assistant is offered (spec 9.1, 9.6, P2; T-583,
//! DEC-190). Every command of 8.2 is in exactly one of the two lists, so a
//! new command is not offered until someone decides, and a test fails until
//! they do.

/// The command kinds `propose_edit` accepts. Every one waits for the user's
/// review like any other (8.3, 9.4), and none takes a coordinate the
/// assistant would have to work out (P2).
pub(super) const OFFERED: &[&str] = &[
    "create_node",
    "create_wall",
    "split_wall",
    "merge_walls",
    "set_wall_layers",
    "move_wall",
    "create_opening",
    "move_opening",
    "place_occurrence",
    "move_occurrence",
    "rotate_occurrence",
    "delete_entity",
    "add_constraint",
    "remove_constraint",
    "set_constraint_value",
    "set_storey",
    "apply_operator",
    "remove_operator",
    "set_variant_selection",
    "set_project_units",
    "create_datum",
    "create_material",
    "create_space",
    "create_slab",
    "create_ceiling",
    "create_roof",
    "create_element_type",
    "set_wall_function",
    "set_opening_size",
    "set_opening_style",
    "set_opening_swing",
    "set_space",
    "set_slab",
    "set_ceiling",
    // The floor or ceiling finish (T-585).
    "set_surface_material",
    "set_wall_top",
    "set_roof",
    // Material, lighting, color temperature and model slots (DEC-91).
    "set_variant_slot",
    "create_lighting_preset",
    // The category only: the user states tile sizes (10.2, DEC-68).
    "set_material",
    "set_occurrence_type",
];

/// The command kinds `propose_edit` does not accept, each with the reason.
/// The schema keeps only [`OFFERED`]; this list is the record the test holds
/// every other command to.
#[cfg(test)]
const WITHHELD: &[(&str, &str)] = &[
    (
        "rename_entity",
        "the audit does not offer it: the user names things (T-618, DEC-434)",
    ),
    (
        "set_camera_bookmark",
        "the audit does not offer it: a viewpoint's place is a coordinate (T-639, DEC-190, P2)",
    ),
    (
        "set_walk_start",
        "the audit does not offer it: the user picks where the walk starts (T-639, DEC-190)",
    ),
    (
        "import_material",
        "only the user gives a file, its license and packaging permission (10.4)",
    ),
    ("replace_asset", "only the user gives a file (10.4, T-620)"),
    (
        "set_site",
        "not decided: the owner has not said whether the assistant may set the site (T-603, Q-437)",
    ),
    (
        "import_light_profile",
        "only the user gives a file, its license and packaging permission (10.4)",
    ),
    (
        "import_model",
        "only the user gives a file, its license and packaging permission (10.4)",
    ),
    (
        "acknowledge_violations",
        "only the user marks a violation Acknowledged (7.7)",
    ),
    (
        "create_underlay",
        "the user chooses the image and clicks its calibration points (6.6, P2)",
    ),
    (
        "set_underlay_calibration",
        "the user clicks the calibration points on the image (6.6, P2)",
    ),
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::{Value, json};

    use super::*;
    use crate::agent_args::{agent_commands, agent_propose_schema};
    use crate::command::Command;
    use crate::command::tests::genesis;

    fn kinds(command: &Value) -> Vec<String> {
        command
            .get("oneOf")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|b| b.pointer("/properties/kind/const")?.as_str())
            .map(String::from)
            .collect()
    }

    /// Every command core has, from its own schema.
    fn core_commands() -> Vec<String> {
        let schema = schemars::schema_for!(Command);
        kinds(&serde_json::to_value(schema).unwrap_or_else(|e| panic!("{e}")))
    }

    #[test]
    fn every_core_command_is_offered_or_withheld() {
        let all = core_commands();
        assert!(all.len() >= 45, "{all:?}");
        let listed: Vec<&str> = OFFERED
            .iter()
            .copied()
            .chain(WITHHELD.iter().map(|(k, _)| *k))
            .collect();
        for kind in &all {
            let times = listed.iter().filter(|k| *k == kind).count();
            assert_eq!(
                times, 1,
                "{kind} must be in exactly one of OFFERED and WITHHELD (agent_args/coverage.rs)"
            );
        }
        for kind in &listed {
            assert!(all.iter().any(|a| a == kind), "{kind} is no core command");
        }
        assert!(WITHHELD.iter().all(|(_, why)| !why.is_empty()));
    }

    #[test]
    fn the_agent_schema_offers_exactly_the_offered_list() {
        let schema = agent_propose_schema();
        let offered: BTreeSet<String> = kinds(&schema["$defs"]["Command"]).into_iter().collect();
        let listed: BTreeSet<String> = OFFERED.iter().map(|k| (*k).to_string()).collect();
        assert_eq!(offered, listed);
    }

    #[test]
    fn what_only_the_user_may_do_is_withheld_and_refused() {
        for kind in [
            "import_material",
            "import_model",
            "import_light_profile",
            "acknowledge_violations",
            "create_underlay",
            "set_underlay_calibration",
        ] {
            assert!(WITHHELD.iter().any(|(k, _)| *k == kind), "{kind}");
            let command = json!({"id": "00000000-0000-4000-8000-000000000001",
                "idempotency_key": "00000000-0000-4000-9000-000000000001",
                "kind": kind, "args": {}});
            assert!(agent_commands(&genesis(), &[command]).is_err(), "{kind}");
        }
    }
}
