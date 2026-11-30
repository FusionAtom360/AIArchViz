//! Recent projects (T-233; spec 3.1; Q-94 (18)).
//!
//! The last five project folders opened, newest first, kept in a small JSON
//! file in the user's app data folder, never inside a project. The same list
//! always gives the same bytes. The app computes no geometry here.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// How many projects the Recent menu keeps.
pub const LIMIT: usize = 5;

/// The recent project folders, newest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recent {
    entries: Vec<String>,
}

impl Recent {
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Records that `dir` was opened: it becomes the newest entry, an
    /// earlier entry for the same folder is dropped, and only `LIMIT` stay.
    pub fn opened(&mut self, dir: &Path) {
        let entry = dir.to_string_lossy().into_owned();
        self.entries.retain(|e| *e != entry);
        self.entries.insert(0, entry);
        self.entries.truncate(LIMIT);
    }

    /// The file's bytes: `{"recent":[...]}` and a newline, the same for the
    /// same list.
    pub fn to_bytes(&self) -> Vec<u8> {
        let list = self.entries.iter().cloned().map(Value::String).collect();
        let mut object = Map::new();
        object.insert("recent".to_string(), Value::Array(list));
        let mut bytes = Value::Object(object).to_string().into_bytes();
        bytes.push(b'\n');
        bytes
    }

    /// The list in `bytes`; an unreadable file is an empty list, since
    /// losing the Recent menu must never stop the app starting.
    pub fn from_bytes(bytes: &[u8]) -> Recent {
        let Ok(Value::Object(object)) = serde_json::from_slice::<Value>(bytes) else {
            return Recent::default();
        };
        let mut entries: Vec<String> = Vec::new();
        if let Some(Value::Array(list)) = object.get("recent") {
            for entry in list {
                if let Value::String(s) = entry
                    && !entries.contains(s)
                    && entries.len() < LIMIT
                {
                    entries.push(s.clone());
                }
            }
        }
        Recent { entries }
    }

    /// The list stored in `file`; empty when there is none.
    pub fn load(file: &Path) -> Recent {
        std::fs::read(file)
            .map(|b| Recent::from_bytes(&b))
            .unwrap_or_default()
    }

    /// Writes the list to `file`, creating its folder.
    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(file, self.to_bytes())
    }
}

/// Where the list lives: `ArchViz/recent.json` in the user's app data
/// folder (`APPDATA` on Windows, else `XDG_CONFIG_HOME` or `~/.config`).
/// None when the machine names none.
pub fn settings_file() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("ArchViz").join("recent.json"))
}

/// Why `dir` cannot be opened, or Ok when it is a folder that exists.
pub fn availability(dir: &Path) -> Result<(), String> {
    if dir.is_dir() {
        Ok(())
    } else if dir.exists() {
        Err("not a folder".to_string())
    } else {
        Err("folder not found".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("archviz-recent-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn three_projects_list_newest_first_after_a_restart() {
        let dir = temp("restart");
        let file = dir.join("data").join("recent.json");
        let mut recent = Recent::load(&file);
        assert!(recent.entries().is_empty());
        for name in ["a", "b", "c"] {
            recent.opened(&dir.join(name));
            recent.save(&file).unwrap();
        }
        let restarted = Recent::load(&file);
        let names: Vec<_> = restarted
            .entries()
            .iter()
            .map(|e| {
                Path::new(e)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(names, ["c", "b", "a"]);
        assert!(!dir.join("a").exists(), "nothing written in a project");
    }

    #[test]
    fn reopening_moves_to_the_front_and_only_five_stay() {
        let mut recent = Recent::default();
        for n in 0..7 {
            recent.opened(Path::new(&format!("p{n}")));
        }
        assert_eq!(recent.entries(), ["p6", "p5", "p4", "p3", "p2"]);
        recent.opened(Path::new("p3"));
        assert_eq!(recent.entries(), ["p3", "p6", "p5", "p4", "p2"]);
    }

    #[test]
    fn a_missing_folder_is_unavailable_with_the_reason() {
        let dir = temp("missing");
        assert_eq!(availability(&dir), Ok(()));
        assert_eq!(
            availability(&dir.join("gone")),
            Err("folder not found".to_string())
        );
        std::fs::write(dir.join("f"), b"x").unwrap();
        assert_eq!(
            availability(&dir.join("f")),
            Err("not a folder".to_string())
        );
    }

    #[test]
    fn the_same_list_is_the_same_bytes() {
        let mut a = Recent::default();
        a.opened(Path::new("x"));
        a.opened(Path::new("y\"\\z"));
        let bytes = a.to_bytes();
        assert_eq!(bytes, a.clone().to_bytes());
        assert_eq!(bytes, b"{\"recent\":[\"y\\\"\\\\z\",\"x\"]}\n");
        let back = Recent::from_bytes(&bytes);
        assert_eq!(back, a);
        assert_eq!(back.to_bytes(), bytes);
    }

    #[test]
    fn an_unreadable_file_is_an_empty_list() {
        assert!(Recent::from_bytes(b"not json").entries().is_empty());
        assert!(Recent::from_bytes(b"[1]").entries().is_empty());
        assert!(Recent::from_bytes(b"{\"recent\":3}").entries().is_empty());
    }
}
