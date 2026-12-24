//! Fitting a tool's result to the bound of 9.8 (T-654): whole entries go
//! first, then text, on a character boundary, and the result says how many
//! entries went and how to see more. The dispatcher measures every result
//! too, so a new tool cannot pass the bound unnoticed.

use std::collections::BTreeMap;

use archviz_core::query::MAX_RESULT_BYTES;
use serde_json::{Value, json};

use crate::{CliError, ErrorCode};

const CUT: char = '…';

/// The size of `value` as a tool sends it.
fn size(value: &Value) -> usize {
    value.to_string().len()
}

/// The list at `pointer`, if it has an entry to give up.
fn list<'a>(out: &'a Value, pointer: &str) -> Option<&'a Vec<Value>> {
    out.pointer(pointer)
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
}

/// Makes `out` fit. While it does not, the last entry of whichever of
/// `lists` (JSON pointers) takes the most bytes is dropped, so no list is
/// emptied to keep another whole. `left_out` then counts them by the list's
/// name, and `see_more` says how to see more.
pub(crate) fn fit(out: &mut Value, lists: &[&str], see_more: &str) {
    if size(out) <= MAX_RESULT_BYTES {
        return;
    }
    out["see_more"] = json!(see_more);
    let mut left_out: BTreeMap<&str, usize> = BTreeMap::new();
    while size(out) > MAX_RESULT_BYTES {
        // The first of equals, in the order given.
        let largest = lists
            .iter()
            .filter_map(|p| Some((*p, json!(list(out, p)?).to_string().len())))
            .reduce(|a, b| if b.1 > a.1 { b } else { a });
        let Some((pointer, _)) = largest else {
            if cut_longest_text(out, size(out) - MAX_RESULT_BYTES) {
                continue;
            }
            return;
        };
        if let Some(entries) = out.pointer_mut(pointer).and_then(Value::as_array_mut) {
            entries.pop();
        }
        let name = pointer.rsplit('/').next().unwrap_or(pointer);
        *left_out.entry(name).or_default() += 1;
        out["left_out"] = json!(left_out);
    }
}

/// The longer of two strings, the first of equals.
fn longer<'a>(a: &'a mut String, b: &'a mut String) -> &'a mut String {
    if b.len() > a.len() { b } else { a }
}

fn longest_text(value: &mut Value) -> Option<&mut String> {
    match value {
        Value::String(s) => Some(s),
        Value::Array(items) => items.iter_mut().filter_map(longest_text).reduce(longer),
        Value::Object(map) => map
            .iter_mut()
            .filter(|(key, _)| *key != "see_more")
            .filter_map(|(_, v)| longest_text(v))
            .reduce(longer),
        _ => None,
    }
}

/// Cuts at least `excess` bytes off the longest string, if there is one long
/// enough to be worth cutting.
fn cut_longest_text(out: &mut Value, excess: usize) -> bool {
    let Some(text) = longest_text(out).filter(|t| t.len() > CUT.len_utf8()) else {
        return false;
    };
    let mut end = text.len().saturating_sub(excess + CUT.len_utf8());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text.push(CUT);
    true
}

/// Fits what `propose_edit` returns.
///
/// The core fills `details` up to the bound, so what a proposal's result
/// gains afterwards has to be made room for: the last details go first, which
/// `get_proposal` gives from `next`; then entries of `created`, counted in
/// `created_more`; and only if the echo alone leaves no room, the additions.
pub(crate) fn fit_proposal(out: &mut Value) {
    while size(out) > MAX_RESULT_BYTES {
        let Some(details) = out.get_mut("details").and_then(Value::as_array_mut) else {
            break;
        };
        if details.pop().is_none() {
            break;
        }
        let shown = details.len();
        out["next"] = json!(shown);
    }
    while size(out) > MAX_RESULT_BYTES {
        let Some(created) = out.get_mut("created").and_then(Value::as_array_mut) else {
            break;
        };
        if created.pop().is_none() {
            break;
        }
        let more = out["created_more"].as_u64().unwrap_or(0);
        out["created_more"] = json!(more + 1);
    }
    for added in ["hint", "created", "created_more"] {
        if size(out) <= MAX_RESULT_BYTES {
            return;
        }
        if let Some(map) = out.as_object_mut() {
            map.remove(added);
        }
    }
}

/// What the dispatcher lets out. A result over the bound is not sent: it
/// cannot be cut without knowing what may go, so the caller is told, and that
/// the call may have been carried out. An error's message is cut.
pub(crate) fn measured(name: &str, result: Result<Value, CliError>) -> Result<Value, CliError> {
    match result {
        Ok(out) if size(&out) > MAX_RESULT_BYTES => Err(CliError::new(
            ErrorCode::CommandFailed,
            format!(
                "the result of {name} was {} bytes, over the limit of {MAX_RESULT_BYTES}, and \
                 is not shown. The call may have been carried out: check before repeating it, \
                 and ask for less.",
                size(&out)
            ),
        )),
        Ok(out) => Ok(out),
        Err(mut e) => {
            if e.message.len() > MAX_RESULT_BYTES {
                e.message = archviz_core::bound_message(&e.message);
            }
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_within_the_bound_is_left_as_it_is() {
        let mut out = json!({"results": [1, 2, 3]});
        fit(&mut out, &["/results"], "more");
        assert_eq!(out, json!({"results": [1, 2, 3]}));
    }

    #[test]
    fn whole_entries_go_from_the_larger_list_and_are_counted() {
        let entry = "é".repeat(500);
        let mut out = json!({"a": vec![entry.clone(); 12], "b": ["x", "y"]});
        fit(&mut out, &["/b", "/a"], "more");
        assert!(size(&out) <= MAX_RESULT_BYTES);
        let kept = out["a"].as_array().map_or(0, Vec::len);
        assert_eq!(out["left_out"], json!({"a": 12 - kept}));
        assert_eq!(out["b"], json!(["x", "y"]));
        assert_eq!(out["see_more"], "more");
        assert!(
            out["a"]
                .as_array()
                .is_some_and(|a| a.iter().all(|e| e == &json!(entry)))
        );
    }

    /// Four-byte characters, and ones JSON escapes: the cut falls between
    /// characters, and the size is that of the JSON.
    #[test]
    fn text_is_cut_on_a_character_boundary_when_no_entry_can_go() {
        for piece in ["𝔅", "\"\\\n", "漢a"] {
            let mut out = json!({"title": {"untrusted": piece.repeat(5000)}, "rows": []});
            fit(&mut out, &["/rows"], "more");
            assert!(size(&out) <= MAX_RESULT_BYTES, "{piece}: {}", size(&out));
            let kept = out["title"]["untrusted"].as_str().unwrap_or_default();
            assert!(kept.ends_with(CUT), "{piece}");
            assert!(piece.repeat(5000).starts_with(kept.trim_end_matches(CUT)));
            assert!(out.get("left_out").is_none());
        }
    }

    #[test]
    fn the_dispatcher_keeps_back_a_result_over_the_bound() {
        let at = "x".repeat(MAX_RESULT_BYTES - 2);
        assert!(measured("t", Ok(json!(at))).is_ok());
        let over = "x".repeat(MAX_RESULT_BYTES - 1);
        let refused = measured("t", Ok(json!(over)));
        assert!(matches!(
            refused,
            Err(CliError { code: ErrorCode::CommandFailed, ref message, .. })
                if message.starts_with("the result of t was 8193 bytes")
                    && message.len() < 300
        ));
        let long = CliError::new(ErrorCode::Io, "é".repeat(MAX_RESULT_BYTES));
        let cut = measured("t", Err(long));
        assert!(cut.is_err_and(|e| e.message.len() <= MAX_RESULT_BYTES));
    }
}
