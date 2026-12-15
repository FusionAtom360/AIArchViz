//! Bounded text (T-287, spec 9.6, 9.8; REVIEW-2 M-3).
//!
//! A command may give no name or other free text longer than
//! [`MAX_TEXT_CHARS`] characters, and an error message quotes at most that
//! many characters of what it was given and is at most [`MAX_MESSAGE_BYTES`]
//! long. The limit is on what is given, not on what is stored: a project that
//! holds a longer name still opens and replays, as with the coordinate limit.
//! Text is found by walking the serialized command, so a new argument is
//! limited without being listed here.

use serde_json::Value;

use crate::command::{Action, CommandError};

/// The most characters a name or other free text may have.
pub const MAX_TEXT_CHARS: usize = 200;

/// The most bytes an error message may have.
pub const MAX_MESSAGE_BYTES: usize = 8 * 1024;

/// Refuses a command that gives a string, or a map key, longer than the limit.
pub(crate) fn check_command_text(action: &Action) -> Result<(), CommandError> {
    let value = serde_json::to_value(action)
        .map_err(|e| CommandError::InvalidArguments(format!("cannot check the text: {e}")))?;
    walk(&value, "").map_err(CommandError::InvalidArguments)
}

fn too_long(what: &str, n: usize) -> String {
    format!("{what} is {n} characters; a name or other text may be at most {MAX_TEXT_CHARS}")
}

fn walk(value: &Value, path: &str) -> Result<(), String> {
    match value {
        Value::String(s) => {
            let n = s.chars().count();
            if n > MAX_TEXT_CHARS {
                return Err(too_long(path, n));
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                walk(item, &format!("{path}/{i}"))?;
            }
        }
        Value::Object(map) => {
            for (key, item) in map {
                let n = key.chars().count();
                if n > MAX_TEXT_CHARS {
                    return Err(too_long(&format!("a key of {path}"), n));
                }
                walk(item, &format!("{path}/{key}"))?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// `text` with every quoted run (between backticks or double quotes) cut to
/// [`MAX_TEXT_CHARS`] characters and the whole cut to [`MAX_MESSAGE_BYTES`].
pub fn bound_message(text: &str) -> String {
    let mut out = String::with_capacity(text.len().min(MAX_MESSAGE_BYTES + 4));
    let mut quote: Option<char> = None;
    let mut run = 0usize;
    let mut escaped = false;
    for c in text.chars() {
        match quote {
            None => {
                out.push(c);
                if c == '`' || c == '"' {
                    quote = Some(c);
                    run = 0;
                    escaped = false;
                }
            }
            Some(close) => {
                if !escaped && c == close {
                    out.push(c);
                    quote = None;
                    continue;
                }
                escaped = !escaped && c == '\\';
                run += 1;
                if run <= MAX_TEXT_CHARS {
                    out.push(c);
                } else if run == MAX_TEXT_CHARS + 1 {
                    out.push('…');
                }
            }
        }
        if out.len() > MAX_MESSAGE_BYTES {
            break;
        }
    }
    if out.len() > MAX_MESSAGE_BYTES {
        let mut end = MAX_MESSAGE_BYTES - '…'.len_utf8();
        while !out.is_char_boundary(end) {
            end -= 1;
        }
        out.truncate(end);
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use super::*;
    use crate::canonical::{from_canonical_json, to_canonical_json};
    use crate::command::tests::{cmd, genesis, set_storey, uid};
    use crate::create::{CreateDatum, CreateElementType, CreateMaterial, CreateSpace};
    use crate::document::{
        Authority, DatumGeometry, DeclaredDimensions, Point, Properties, PropertyValue,
    };
    use crate::length::Length;
    use crate::log::History;
    use crate::proposal::{ProposeError, ProposedAction, propose};
    use crate::room_edit::SetSpace;

    fn text(n: usize) -> String {
        "n".repeat(n)
    }

    fn origin() -> Point {
        Point {
            x: Length::from_nanometers(0),
            y: Length::from_nanometers(0),
        }
    }

    fn props(key: &str, value: &str) -> Properties {
        BTreeMap::from([(key.to_string(), PropertyValue::String(value.to_string()))])
    }

    fn element_type(name: &str, source: &str, license: &str, properties: Properties) -> Action {
        Action::CreateElementType(CreateElementType {
            name: name.into(),
            declared_dimensions: DeclaredDimensions {
                width: Length::from_nanometers(1),
                depth: Length::from_nanometers(1),
                height: Length::from_nanometers(1),
                authority: Authority::UserStatedExact,
            },
            fidelity: None,
            properties,
            source: source.into(),
            license: license.into(),
        })
    }

    fn from_json(value: serde_json::Value) -> Action {
        serde_json::from_value(value).unwrap_or_else(|e| panic!("{e}"))
    }

    fn underlay(name: &str) -> Action {
        from_json(json!({"kind": "create_underlay", "args": {
            "name": name, "storey": uid(3), "image": format!("sha256:{}", "0".repeat(64)),
            "calibration": {"pixel_a": {"x": 0, "y": 0}, "pixel_b": {"x": 100, "y": 0},
                "distance": {"value": 25_400_000, "source": "user_stated"}},
            "origin": {"x": 0, "y": 0}, "heading": "pos_x"}}))
    }

    fn roof(slot: &str) -> Action {
        from_json(json!({"kind": "create_roof", "args": {
            "storey": uid(3), "footprint": {"kind": "explicit", "points": []},
            "material_slots": {slot: uid(4)}}}))
    }

    /// Every command that takes free text: how to build it with `t` in each
    /// place, and the pointer its refusal must name.
    type Row = (&'static str, fn(&str) -> Action, &'static str);

    fn table() -> Vec<Row> {
        vec![
            ("set_storey", |t| set_storey(None, t), "/args/name"),
            (
                "create_datum",
                |t| {
                    Action::CreateDatum(CreateDatum {
                        name: t.into(),
                        geometry: DatumGeometry::Point {
                            x: Length::from_nanometers(0),
                            y: Length::from_nanometers(0),
                        },
                    })
                },
                "/args/name",
            ),
            (
                "create_material",
                |t| {
                    Action::CreateMaterial(CreateMaterial {
                        name: t.into(),
                        tile_size: None,
                        proxy: None,
                        properties: Properties::new(),
                    })
                },
                "/args/name",
            ),
            (
                "create_material property key",
                |t| {
                    Action::CreateMaterial(CreateMaterial {
                        name: "Oak".into(),
                        tile_size: None,
                        proxy: None,
                        properties: props(t, "x"),
                    })
                },
                "/args/properties",
            ),
            (
                "create_material property value",
                |t| {
                    Action::CreateMaterial(CreateMaterial {
                        name: "Oak".into(),
                        tile_size: None,
                        proxy: None,
                        properties: props("finish", t),
                    })
                },
                "/args/properties/finish",
            ),
            (
                "create_space",
                |t| {
                    Action::CreateSpace(CreateSpace {
                        storey: uid(3),
                        name: t.into(),
                        seed: origin(),
                        finishes: None,
                    })
                },
                "/args/name",
            ),
            (
                "set_space",
                |t| {
                    Action::SetSpace(SetSpace {
                        space: uid(5),
                        name: Some(t.into()),
                        seed: None,
                        finishes: None,
                    })
                },
                "/args/name",
            ),
            (
                "create_element_type name",
                |t| element_type(t, "s", "l", Properties::new()),
                "/args/name",
            ),
            (
                "create_element_type source",
                |t| element_type("n", t, "l", Properties::new()),
                "/args/source",
            ),
            (
                "create_element_type license",
                |t| element_type("n", "s", t, Properties::new()),
                "/args/license",
            ),
            (
                "create_element_type property",
                |t| element_type("n", "s", "l", props("k", t)),
                "/args/properties/k",
            ),
            ("create_underlay", underlay, "/args/name"),
            ("create_roof material slot", roof, "/args/material_slots"),
        ]
    }

    /// Done when: a 201-character name is refused and 200 accepted for every
    /// command with free text.
    #[test]
    fn two_hundred_characters_are_accepted_and_two_hundred_and_one_refused() {
        for (what, build, pointer) in table() {
            assert_eq!(
                check_command_text(&build(&text(MAX_TEXT_CHARS))),
                Ok(()),
                "{what}: 200 characters"
            );
            let refused = check_command_text(&build(&text(MAX_TEXT_CHARS + 1)));
            match refused {
                Err(CommandError::InvalidArguments(message)) => {
                    assert!(message.contains(pointer), "{what}: {message}");
                    assert!(message.contains("200"), "{what}: {message}");
                    assert!(message.len() < 400, "{what}: the message quotes the text");
                }
                other => panic!("{what}: 201 characters gave {other:?}"),
            }
        }
    }

    /// The same refusal reaches the user through a proposal, whatever else
    /// is wrong with the command, and nothing is stored.
    #[test]
    fn a_proposal_with_long_text_is_refused_naming_the_argument() {
        for (what, build, pointer) in table() {
            let history = History::new(genesis());
            let action = ProposedAction::Commands {
                commands: vec![cmd(1, build(&text(MAX_TEXT_CHARS + 1)))],
            };
            match propose(&history, &action) {
                Err(ProposeError::Command {
                    index: 0,
                    error: CommandError::InvalidArguments(message),
                }) => assert!(message.contains(pointer), "{what}: {message}"),
                other => panic!("{what}: {:?}", other.map(|_| ())),
            }
            assert_eq!(history.version(), 0);
        }
    }

    /// Characters, not bytes: 200 two-byte characters are 400 bytes.
    #[test]
    fn the_limit_counts_characters() {
        let accented = "é".repeat(MAX_TEXT_CHARS);
        assert_eq!(check_command_text(&set_storey(None, &accented)), Ok(()));
        let one_more = "é".repeat(MAX_TEXT_CHARS + 1);
        assert!(check_command_text(&set_storey(None, &one_more)).is_err());
    }

    /// Done when: a project holding a longer name still opens. `apply` and
    /// the document parser do not check, so a log written before the limit
    /// replays.
    #[test]
    fn a_longer_name_already_in_a_project_still_opens() -> Result<(), String> {
        let long = text(5_000);
        let doc = crate::command::apply(&genesis(), &cmd(1, set_storey(None, &long)))
            .map_err(|e| e.to_string())?;
        let json = to_canonical_json(&doc).map_err(|e| e.to_string())?;
        let back = from_canonical_json(&json).map_err(|e| e.to_string())?;
        assert_eq!(back, doc);
        Ok(())
    }

    #[test]
    fn a_short_message_is_unchanged() {
        let message = "command 0: invalid arguments: /args/name is bad";
        assert_eq!(bound_message(message), message);
        let quoted = format!("unknown variant `{}`, expected `a`", text(MAX_TEXT_CHARS));
        assert_eq!(bound_message(&quoted), quoted);
    }

    #[test]
    fn a_quoted_run_is_cut_to_the_limit() {
        let long = text(200_000);
        for open_close in ['`', '"'] {
            let message = format!("unknown variant {open_close}{long}{open_close}, expected one");
            let bounded = bound_message(&message);
            assert!(bounded.len() < 400, "{}", bounded.len());
            assert!(bounded.starts_with(&format!("unknown variant {open_close}nnn")));
            assert!(bounded.ends_with(&format!("{open_close}, expected one")));
            assert_eq!(
                bounded.matches('n').count(),
                MAX_TEXT_CHARS + "unknown variant expected one".matches('n').count()
            );
        }
    }

    #[test]
    fn a_message_is_cut_to_8_kb_on_a_character_boundary() {
        let long = "é".repeat(20_000);
        let bounded = bound_message(&long);
        assert!(bounded.len() <= MAX_MESSAGE_BYTES, "{}", bounded.len());
        assert!(bounded.len() > MAX_MESSAGE_BYTES - 8);
        assert!(bounded.ends_with('…'));
        let many = "a b ".repeat(20_000);
        assert!(bound_message(&many).len() <= MAX_MESSAGE_BYTES);
    }
}
