//! Reading a texture archive (T-574; spec 9.6, 10.3). The archive is
//! untrusted: only entries with a plain name ending in a known map suffix
//! are read, each under a size limit counted while reading (never the
//! header's word), and each is written under a name of ours, so no name in
//! the archive is ever a path.

use std::io::{Cursor, Read};
use std::path::Path;

use zip::ZipArchive;

use super::{SourceError, is_image, write};

/// The most entries an archive may hold.
const MAX_ENTRIES: usize = 64;

/// The limits on what is read out of one archive.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    pub per_file: u64,
    pub in_all: u64,
}

pub(crate) const LIMITS: Limits = Limits {
    per_file: 64 * 1024 * 1024,
    in_all: 192 * 1024 * 1024,
};

/// Writes into `folder` the entries `wanted` maps to a name of ours: for
/// each `(suffix, kept)`, the entry whose name ends in `suffix` before its
/// `.jpg` or `.png`. Gives the suffixes found, in `wanted`'s order.
pub(crate) fn extract_maps(
    archive: &[u8],
    wanted: &[(&'static str, &str)],
    folder: &Path,
    limits: Limits,
) -> Result<Vec<&'static str>, SourceError> {
    let bad = |why: &str| SourceError::Malformed(format!("the archive {why}"));
    let mut zip = ZipArchive::new(Cursor::new(archive)).map_err(|_| bad("cannot be read"))?;
    if zip.len() > MAX_ENTRIES {
        return Err(bad("holds too many files"));
    }
    // An entry whose name is not text is not one of the maps.
    let names: Vec<String> = zip
        .file_names()
        .filter_map(Result::ok)
        .map(|name| name.into_owned())
        .collect();
    let mut found = Vec::new();
    let mut in_all = 0u64;
    for (suffix, kept) in wanted {
        let entry = names.iter().find_map(|name| {
            let (stem, extension) = name.rsplit_once('.')?;
            let extension = extension.to_ascii_lowercase();
            let plain = !name.contains(['/', '\\', ':']) && !name.contains("..");
            (plain && stem.ends_with(suffix) && matches!(extension.as_str(), "jpg" | "png"))
                .then_some((name, extension))
        });
        let Some((name, extension)) = entry else {
            continue;
        };
        let file = zip.by_name(name).map_err(|_| bad("cannot be read"))?;
        let mut body = Vec::new();
        file.take(limits.per_file + 1)
            .read_to_end(&mut body)
            .map_err(|_| bad("cannot be read"))?;
        in_all = in_all.saturating_add(body.len() as u64);
        if body.len() as u64 > limits.per_file || in_all > limits.in_all {
            return Err(bad("unpacks to more than the limit"));
        }
        if !is_image(&body) {
            return Err(bad("holds a map that is not an image"));
        }
        write(folder, &format!("{kept}.{extension}"), &body)?;
        found.push(*suffix);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nxx";

    fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, body) in entries {
            zip.start_file(*name, options)
                .unwrap_or_else(|e| panic!("{e}"));
            zip.write_all(body).unwrap_or_else(|e| panic!("{e}"));
        }
        zip.finish().unwrap_or_else(|e| panic!("{e}")).into_inner()
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("archviz-unzip-{name}-{}", std::process::id()))
            .join("in");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        dir
    }

    const WANTED: [(&str, &str); 2] = [("_Color", "map_diff"), ("_Roughness", "map_rough")];

    fn names(dir: &Path) -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("{e}"))
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        out.sort();
        out
    }

    #[test]
    fn only_the_maps_are_written_and_under_our_names() {
        let dir = folder("maps");
        let zip = archive(&[
            ("Brick_1K_Color.png", PNG),
            ("Brick_1K_Displacement.png", PNG),
            ("run.exe", b"MZ"),
        ]);
        let found = extract_maps(&zip, &WANTED, &dir, LIMITS);
        assert_eq!(found, Ok(vec!["_Color"]));
        assert_eq!(names(&dir), ["map_diff.png"]);
    }

    #[test]
    fn a_path_in_an_entry_name_is_never_followed() {
        let dir = folder("paths");
        let zip = archive(&[
            ("../evil_Color.png", PNG),
            ("..\\evil_Color.png", PNG),
            ("sub/evil_Color.png", PNG),
            ("C:evil_Color.png", PNG),
            ("/evil_Color.png", PNG),
        ]);
        assert_eq!(extract_maps(&zip, &WANTED, &dir, LIMITS), Ok(Vec::new()));
        assert!(names(&dir).is_empty());
        let parent = dir.parent().unwrap_or_else(|| panic!("no parent"));
        assert_eq!(names(parent), ["in"]);
    }

    #[test]
    fn a_map_over_the_limit_or_not_an_image_is_refused() {
        let dir = folder("limit");
        let zip = archive(&[("a_Color.png", PNG)]);
        let small = Limits {
            per_file: 4,
            in_all: 100,
        };
        let refused = extract_maps(&zip, &WANTED, &dir, small);
        assert!(matches!(refused, Err(SourceError::Malformed(_))));
        let zip = archive(&[("a_Color.png", PNG), ("a_Roughness.png", PNG)]);
        let both = Limits {
            per_file: 100,
            in_all: 12,
        };
        assert!(extract_maps(&zip, &WANTED, &dir, both).is_err());
        let text = archive(&[("a_Color.png", b"<html>")]);
        assert!(extract_maps(&text, &WANTED, &dir, LIMITS).is_err());
        assert!(extract_maps(b"not a zip", &WANTED, &dir, LIMITS).is_err());
    }
}
