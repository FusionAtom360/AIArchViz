//! Writing a file that is named by its hash (T-658; spec 10.3, REVIEW-5 M-8):
//! the one way models, textures and downloads reach the project library. A
//! file is written under a temporary name, flushed and only then renamed, so
//! a crash leaves no short file under a hash name, and a file already there
//! is hashed and replaced if it is wrong.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

fn hex(digest: impl AsRef<[u8]>) -> String {
    digest.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// The SHA-256 of the file at `path`, lower-case hex, read in pieces.
pub fn hash_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut piece = vec![0; 64 * 1024];
    loop {
        match file.read(&mut piece) {
            Ok(0) => return Ok(hex(hasher.finalize())),
            Ok(n) => hasher.update(piece.get(..n).unwrap_or_default()),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// Puts `bytes` at `dir/<sha256>.<extension>`, making `dir` if it is not
/// there. Gives the hash, lower-case hex, and the path.
pub fn put_file(dir: &Path, extension: &str, bytes: &[u8]) -> io::Result<(String, PathBuf)> {
    let hash = hex(Sha256::digest(bytes));
    let path = dir.join(format!("{hash}.{extension}"));
    if hash_file(&path).is_ok_and(|there| there == hash) {
        return Ok((hash, path));
    }
    fs::create_dir_all(dir)?;
    let partial = dir.join(format!("{hash}.{extension}.{}.partial", std::process::id()));
    let written = File::create(&partial)
        .and_then(|mut out| {
            out.write_all(bytes)?;
            out.sync_all()
        })
        .and_then(|()| fs::rename(&partial, &path));
    if let Err(e) = written {
        let _ = fs::remove_file(&partial);
        return Err(e);
    }
    Ok((hash, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn fresh(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("archviz-put-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut out: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        out.sort();
        out
    }

    #[test]
    fn a_file_is_named_by_its_hash_and_nothing_else_is_left() {
        let dir = fresh("new");
        let (hash, path) = put_file(&dir, "png", b"abc").unwrap();
        assert_eq!(hash, ABC);
        assert_eq!(fs::read(&path).unwrap(), b"abc");
        assert_eq!(hash_file(&path).unwrap(), ABC);
        assert_eq!(names(&dir), [format!("{ABC}.png")]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_short_or_wrong_file_already_there_is_replaced() {
        let dir = fresh("short");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{ABC}.png"));
        for wrong in [&b""[..], b"ab", b"abd", b"abcd"] {
            fs::write(&path, wrong).unwrap();
            put_file(&dir, "png", b"abc").unwrap();
            assert_eq!(fs::read(&path).unwrap(), b"abc");
        }
        assert_eq!(names(&dir), [format!("{ABC}.png")]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_cannot_be_put_leaves_no_partial_one() {
        let dir = fresh("blocked");
        // A folder in the file's place cannot be replaced by it.
        fs::create_dir_all(dir.join(format!("{ABC}.png")).join("in")).unwrap();
        assert!(put_file(&dir, "png", b"abc").is_err());
        assert_eq!(names(&dir), [format!("{ABC}.png")]);
        let _ = fs::remove_dir_all(&dir);
    }
}
