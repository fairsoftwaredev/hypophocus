//! Saving files that hold the user's work: never half-written, and never
//! over one that could not be read.

use anyhow::{bail, Context, Result};
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Write `text` to `path` in one go: first in full to a new file beside it,
/// which then takes its place. Stopped halfway [a crash, a full disk], the
/// file is still the old one.
pub fn replace(path: &Path, text: &str) -> Result<()> {
    // A link stays one: the file it leads to is replaced
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let name = path.file_name().context("no file name")?.to_string_lossy();
    let new = path.with_file_name(format!(".{name}.{}.new", std::process::id()));
    let written = std::fs::File::create(&new)
        .and_then(|mut f| {
            f.write_all(text.as_bytes())?;
            f.sync_all()
        })
        .and_then(|()| {
            // Another program may hold the file for a moment [on Windows:
            // a virus scanner, OneDrive]
            let mut done = std::fs::rename(&new, &path);
            for _ in 0..5 {
                if done.is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(40));
                done = std::fs::rename(&new, &path);
            }
            done
        });
    if written.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    written.with_context(|| format!("could not write {}", path.display()))
}

/// Rename a file whose content makes no sense to e.g.
/// `cut_corrections.unreadable.json`, to start a new one without losing it;
/// returns its new path. An error, and nothing renamed, when it can't be
/// read at all [e.g. a network drive that is gone]: it may be fine.
pub fn set_aside(path: &Path) -> Result<PathBuf> {
    std::fs::read(path).with_context(|| format!("could not read {}", path.display()))?;
    let part = |s: Option<&std::ffi::OsStr>| s.unwrap_or_default().to_string_lossy().into_owned();
    let (stem, ext) = (part(path.file_stem()), part(path.extension()));
    for k in 1..1000 {
        let n = if k == 1 { String::new() } else { format!("_{k}") };
        let to = path.with_file_name(format!("{stem}.unreadable{n}.{ext}"));
        if !to.exists() {
            std::fs::rename(path, &to)
                .with_context(|| format!("could not rename {}", path.display()))?;
            return Ok(to);
        }
    }
    bail!("too many unreadable files beside {}", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaced_and_set_aside() {
        let dir = std::env::temp_dir().join(format!("hypophocus-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.json");
        let read = |p: &Path| std::fs::read_to_string(p).unwrap();
        replace(&f, "one").unwrap();
        replace(&f, "two").unwrap();
        assert_eq!(read(&f), "two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing left over");
        // A file that can't be written: an error, and nothing left over
        assert!(replace(&dir.join("gone").join("a.json"), "x").is_err());

        let first = set_aside(&f).unwrap();
        assert_eq!(first, dir.join("a.unreadable.json"));
        assert!(!f.exists());
        replace(&f, "three").unwrap();
        let second = set_aside(&f).unwrap();
        assert_eq!((read(&first), read(&second)), ("two".into(), "three".into()));
        assert!(set_aside(&f).is_err(), "no such file");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
