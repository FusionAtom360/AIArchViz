use super::*;
use crate::document::*;
use crate::identity::{LabelAllocator, Uuid};
use crate::length::Length;
use proptest::prelude::*;
use serde_json::json;
use std::collections::BTreeMap;

const IN: i64 = 25_400_000;
const FT: i64 = 12 * IN;

fn len(nm: i64) -> Length {
    Length::from_nanometers(nm)
}

fn src<T>(value: T, source: Source) -> Sourced<T> {
    Sourced { value, source }
}

fn user(nm: i64) -> Sourced<Length> {
    src(len(nm), Source::UserStated)
}

fn proposed(nm: i64) -> Sourced<Length> {
    src(len(nm), Source::Proposed)
}

/// Deterministic ids for the fixture: UUIDv5 of a fixed root.
fn id(kind: &str, n: u32) -> Uuid {
    let root = Uuid::from_bytes([0x11; 16]);
    Uuid::derive(root, kind, &n.to_string())
}

fn quarter(turns: u8) -> QuarterTurns {
    QuarterTurns::new(turns).unwrap_or_else(|| unreachable!())
}

fn heading(md: u32) -> Millidegrees {
    Millidegrees::new(md).unwrap_or_else(|| unreachable!())
}

fn hash(byte: char) -> ContentHash {
    ContentHash::parse(&format!("sha256:{}", byte.to_string().repeat(64)))
        .unwrap_or_else(|| unreachable!())
}

/// A small document touching every entity kind: one 20 ft wall with a
mod fixture;

use fixture::small_document;

fn canonical(v: &Value) -> Result<String, CanonicalError> {
    let mut out = String::new();
    write_value(v, None, 0, &mut out)?;
    Ok(out)
}

#[test]
fn small_document_golden() -> Result<(), CanonicalError> {
    let text = to_canonical_json(&small_document())?;
    insta::assert_binary_snapshot!("small_document.json", text.into_bytes());
    Ok(())
}

#[test]
fn writer_sorts_keys_and_drops_whitespace() {
    let v = json!({"b": [1, {"z": null, "a": true}], "a": "x", "A": -2, "é": 0});
    assert_eq!(
        canonical(&v),
        Ok(r#"{"A":-2,"a":"x","b":[1,{"a":true,"z":null}],"é":0}"#.to_string())
    );
}

#[test]
fn writer_escapes_strings_like_serde_json() {
    let v = json!({"s": "quote \" backslash \\ tab \t nul \u{0} é ☃"});
    assert_eq!(
        canonical(&v),
        Ok(r#"{"s":"quote \" backslash \\ tab \t nul \u0000 é ☃"}"#.to_string())
    );
}

#[test]
fn writer_rejects_non_integers() -> Result<(), String> {
    // Parsed from text: core source holds no float literals (T-199).
    for text in ["1.5", r#"{"a": [0.25]}"#, "1e3"] {
        let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        assert!(
            matches!(canonical(&v), Err(CanonicalError::NonInteger(_))),
            "{v}"
        );
    }
    assert_eq!(canonical(&json!(i64::MIN)), Ok(i64::MIN.to_string()));
    assert_eq!(canonical(&json!(u64::MAX)), Ok(u64::MAX.to_string()));
    Ok(())
}

#[test]
fn pretty_writer_indents_and_sorts() {
    let v = json!({"b": [1, 2], "a": {}, "c": []});
    let mut out = String::new();
    assert_eq!(write_value(&v, Some(2), 0, &mut out), Ok(()));
    assert_eq!(
        out,
        "{\n  \"a\": {},\n  \"b\": [\n    1,\n    2\n  ],\n  \"c\": []\n}"
    );
}

const GOLDEN: &str =
    include_str!("snapshots/archviz_core__canonical__tests__small_document.snap.json");

#[test]
fn parse_then_write_is_byte_identical() -> Result<(), CanonicalError> {
    let doc = from_canonical_json(GOLDEN)?;
    assert_eq!(doc, small_document());
    assert_eq!(to_canonical_json(&doc)?, GOLDEN);
    Ok(())
}

const SCHEMA_FILE: &str = include_str!("../../../../schemas/document.schema.json");

#[test]
fn schema_file_is_current() -> Result<(), CanonicalError> {
    // Regenerate with `cargo xtask golden` when the model changes.
    assert_eq!(document_schema_json()?, SCHEMA_FILE);
    Ok(())
}

#[test]
fn schema_validates_golden_file() -> Result<(), serde_json::Error> {
    let schema: Value = serde_json::from_str(SCHEMA_FILE)?;
    let golden: Value = serde_json::from_str(GOLDEN)?;
    let validator = jsonschema::validator_for(&schema);
    assert!(
        validator.is_ok(),
        "schema does not compile: {:?}",
        validator.err()
    );
    if let Ok(validator) = validator {
        let errors: Vec<String> = validator
            .iter_errors(&golden)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{errors:#?}");
        // The schema also rejects what the parser rejects.
        let mut bad = golden.clone();
        bad["surprise"] = json!(1);
        assert!(!validator.is_valid(&bad));
    }
    Ok(())
}

/// Replaces `from` with `to` once in the golden text and parses it.
fn parse_edited(from: &str, to: &str) -> Result<Document, CanonicalError> {
    assert!(GOLDEN.contains(from), "{from}");
    from_canonical_json(&GOLDEN.replacen(from, to, 1))
}

#[test]
fn parser_rejects_invalid_documents() {
    let json_err = |r: Result<Document, CanonicalError>| matches!(r, Err(CanonicalError::Json(_)));
    assert!(json_err(parse_edited(
        "\"schema_version\":1",
        "\"schema_version\":1,\"extra\":0"
    )));
    assert!(json_err(parse_edited(
        "\"label\":\"W-001\"",
        "\"label\":\"W-1\""
    )));
    assert!(json_err(parse_edited("\"rotation\":2", "\"rotation\":4")));
    assert!(json_err(parse_edited(
        "\"heading\":90000",
        "\"heading\":360000"
    )));
    assert!(json_err(parse_edited("sha256:aaaa", "sha256:AAAA")));
    assert!(json_err(parse_edited(
        "\"join_priority\":0",
        "\"join_priority\":0.5"
    )));
    assert!(json_err(parse_edited(
        "\"kind\":\"door\"",
        "\"kind\":\"hatch\""
    )));
    assert!(json_err(from_canonical_json("not json")));
    assert_eq!(
        parse_edited("\"schema_version\":1", "\"schema_version\":2").err(),
        Some(CanonicalError::UnsupportedVersion(Some(2)))
    );
    assert_eq!(
        from_canonical_json("{}").err(),
        Some(CanonicalError::UnsupportedVersion(None))
    );
}

#[test]
fn labels_survive_save_and_load() -> Result<(), CanonicalError> {
    let mut doc = from_canonical_json(GOLDEN)?;
    // The fixture issued EQ-001 and EQ-002; deleting both must not free them.
    doc.occurrences.retain(|_, o| o.label.prefix() != "EQ");
    let mut reloaded = from_canonical_json(&to_canonical_json(&doc)?)?;
    let next = reloaded.labels.allocate("EQ").map(|l| l.to_string());
    assert_eq!(next, Ok("EQ-003".to_string()));
    Ok(())
}

fn json_tree() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<i64>().prop_map(|n| json!(n)),
        ".{0,6}".prop_map(Value::String),
    ];
    leaf.prop_recursive(4, 32, 6, |inner| {
        prop_oneof![
            proptest::collection::vec(inner.clone(), 0..5).prop_map(Value::Array),
            proptest::collection::vec((".{0,4}", inner), 0..5)
                .prop_map(|kv| { Value::Object(kv.into_iter().collect()) }),
        ]
    })
}

/// Rebuilds every object with its keys inserted in reverse order.
fn reversed(v: &Value) -> Value {
    match v {
        Value::Array(a) => Value::Array(a.iter().map(reversed).collect()),
        Value::Object(m) => {
            let mut out = serde_json::Map::new();
            for (k, v) in m.iter().rev() {
                out.insert(k.clone(), reversed(v));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

proptest! {
    /// Output depends only on content, not on key insertion order, and
    /// reads back to the same value.
    #[test]
    fn canonical_output_is_order_independent(v in json_tree()) {
        let a = canonical(&v);
        prop_assert_eq!(&a, &canonical(&reversed(&v)));
        let text = a.map_err(|e| TestCaseError::fail(e.to_string()))?;
        let back: Value = serde_json::from_str(&text).map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert_eq!(back, v);
    }
}
