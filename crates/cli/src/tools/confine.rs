use super::*;

const RESERVED_TOP: [&str; 4] = ["genesis.json", "log.jsonl", "project.lock", "host.json"];
const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "com", "lpt"];

fn is_device(component: &str) -> bool {
    let stem = component
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    // Split before the last character, which need not be one byte long.
    let last = stem.char_indices().next_back().map_or(0, |(at, _)| at);
    let (head, digit) = stem.split_at(last);
    let numbered = !head.is_empty() && digit.chars().all(|c| c.is_ascii_digit());
    DEVICES.contains(&stem.as_str()) || (numbered && DEVICES.contains(&head))
}

fn refuse_path(why: &str) -> CliError {
    CliError::new(
        ErrorCode::BadRequest,
        format!("destination must be a new relative path inside the project folder: {why}"),
    )
}

/// The code points of Unicode's general category Cf (format), which holds
/// every bidirectional control. They are invisible, and some reorder the text
/// around them.
const FORMAT: [(char, char); 21] = [
    ('\u{00ad}', '\u{00ad}'),
    ('\u{0600}', '\u{0605}'),
    ('\u{061c}', '\u{061c}'),
    ('\u{06dd}', '\u{06dd}'),
    ('\u{070f}', '\u{070f}'),
    ('\u{0890}', '\u{0891}'),
    ('\u{08e2}', '\u{08e2}'),
    ('\u{180e}', '\u{180e}'),
    ('\u{200b}', '\u{200f}'),
    ('\u{202a}', '\u{202e}'),
    ('\u{2060}', '\u{2064}'),
    ('\u{2066}', '\u{206f}'),
    ('\u{feff}', '\u{feff}'),
    ('\u{fff9}', '\u{fffb}'),
    ('\u{110bd}', '\u{110bd}'),
    ('\u{110cd}', '\u{110cd}'),
    ('\u{13430}', '\u{1343f}'),
    ('\u{1bca0}', '\u{1bca3}'),
    ('\u{1d173}', '\u{1d17a}'),
    ('\u{e0001}', '\u{e0001}'),
    ('\u{e0020}', '\u{e007f}'),
];

fn is_format(c: char) -> bool {
    FORMAT.iter().any(|&(low, high)| (low..=high).contains(&c))
}

/// `rel` resolved under `dir` (9.6): relative, no `..`, no drive or colon, no
/// empty, dotted or device-named components, no format character, not a
/// project file, and no existing part of it a link that leaves the project
/// folder.
pub(super) fn confine(dir: &Path, rel: &str) -> Result<PathBuf, CliError> {
    if rel.is_empty() || rel.len() > 200 {
        return Err(refuse_path("empty or too long"));
    }
    let mut out = dir.to_path_buf();
    let mut first = true;
    for part in rel.split('/') {
        let bad_part = part.is_empty()
            || part == "."
            || part == ".."
            || part.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
            || part.chars().any(|c| c.is_control() || is_format(c))
            || part.ends_with('.')
            || part.ends_with(' ')
            || is_device(part);
        if bad_part {
            return Err(refuse_path("a component is not allowed"));
        }
        if first && RESERVED_TOP.iter().any(|r| r.eq_ignore_ascii_case(part)) {
            return Err(refuse_path("that is a project file"));
        }
        first = false;
        out.push(part);
    }
    // Only plain names were pushed, but check what is already there.
    if out.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(refuse_path("a component is not allowed"));
    }
    let root = dir
        .canonicalize()
        .map_err(|e| CliError::new(ErrorCode::Io, e.to_string()))?;
    let mut probe = out.clone();
    while !probe.exists() {
        if !probe.pop() {
            break;
        }
    }
    let probe = probe
        .canonicalize()
        .map_err(|e| CliError::new(ErrorCode::Io, e.to_string()))?;
    if !probe.starts_with(&root) {
        return Err(refuse_path("it leaves the project folder"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::is_format;

    /// Unicode 16 has 170 code points of category Cf.
    #[test]
    fn the_format_table_is_category_cf() {
        let all = ('\0'..=char::MAX).filter(|&c| is_format(c)).count();
        assert_eq!(all, 170);
        // The Bidi_Control property.
        for c in ['\u{061c}', '\u{200e}', '\u{200f}']
            .into_iter()
            .chain('\u{202a}'..='\u{202e}')
            .chain('\u{2066}'..='\u{2069}')
        {
            assert!(is_format(c), "{c:?}");
        }
        assert!(!is_format('a') && !is_format('é') && !is_format('\u{2028}'));
    }
}
