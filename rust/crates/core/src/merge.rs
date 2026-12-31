//! Finds what the user changed in the running root after an update was staged.
//!
//! A Btrfs snapshot keeps inode numbers and ctimes. A file whose inode and
//! ctime are the same on both sides was therefore not touched.

use std::fs::{self, Metadata};
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// Not compared: `/usr` belongs to packages, except `/usr/local`. The others
/// are mounts of their own or empty after every start.
const LEFT_OUT: [&str; 9] = ["usr", "var", "home", "boot", "proc", "sys", "dev", "run", "tmp"];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    /// A new directory (copied whole), or a new or changed file.
    Copy(PathBuf),
    /// A directory on both sides whose owner or mode changed.
    Attributes(PathBuf),
    Delete(PathBuf),
}

impl Change {
    pub fn path(&self) -> &Path {
        match self {
            Change::Copy(p) | Change::Attributes(p) | Change::Delete(p) => p,
        }
    }
}

/// Paths are relative to the two roots.
pub fn changes(base: &Path, live: &Path) -> Result<Vec<Change>> {
    let disk = fs::symlink_metadata(live)?.dev();
    let mut tops = names(base)?;
    tops.extend(names(live)?);
    tops.retain(|t| LEFT_OUT.iter().all(|l| t != l));
    tops.push("usr/local".into());
    tops.sort();
    tops.dedup();
    let mut out = Vec::new();
    for top in tops {
        compare(base, live, Path::new(&top), disk, &mut out)?;
    }
    Ok(out)
}

fn compare(base: &Path, live: &Path, rel: &Path, disk: u64, out: &mut Vec<Change>) -> Result<()> {
    match (stat(&base.join(rel))?, stat(&live.join(rel))?) {
        // A subvolume inside the root is shared through fstab, not copied.
        (_, Some(l)) if l.dev() != disk => {}
        (None, None) => {}
        (None, Some(_)) => out.push(Change::Copy(rel.into())),
        (Some(_), None) => out.push(Change::Delete(rel.into())),
        (Some(b), Some(l)) if b.is_dir() && l.is_dir() => {
            if (b.mode(), b.uid(), b.gid()) != (l.mode(), l.uid(), l.gid()) {
                out.push(Change::Attributes(rel.into()));
            }
            let mut names = names(&base.join(rel))?;
            names.extend(self::names(&live.join(rel))?);
            names.sort();
            names.dedup();
            for name in names {
                compare(base, live, &rel.join(name), disk, out)?;
            }
        }
        (Some(b), Some(l)) => {
            let key = |m: &Metadata| (m.ino(), m.ctime(), m.ctime_nsec());
            if key(&b) != key(&l) {
                out.push(Change::Copy(rel.into()));
            }
        }
    }
    Ok(())
}

fn stat(path: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("{} okunamadı", path.display())),
    }
}

fn names(dir: &Path) -> Result<Vec<std::ffi::OsString>> {
    fs::read_dir(dir)
        .with_context(|| format!("{} okunamadı", dir.display()))?
        .map(|e| Ok(e?.file_name()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// Hard links share inode and ctime, as the two sides of a snapshot do.
    fn pair() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (b, l) = (dir.path().join("b"), dir.path().join("l"));
        for r in [&b, &l] {
            fs::create_dir_all(r.join("etc/sub")).unwrap();
        }
        for f in ["etc/same", "etc/edited", "etc/gone", "etc/sub/deep"] {
            fs::write(b.join(f), f).unwrap();
            fs::hard_link(b.join(f), l.join(f)).unwrap();
        }
        (dir, b, l)
    }

    #[test]
    fn untouched_trees_have_no_changes() {
        let (_d, b, l) = pair();
        assert_eq!(changes(&b, &l).unwrap(), []);
    }

    #[test]
    fn finds_edits_additions_deletions_and_modes() {
        let (_d, b, l) = pair();
        fs::remove_file(l.join("etc/edited")).unwrap();
        fs::write(l.join("etc/edited"), "new").unwrap();
        fs::remove_file(l.join("etc/gone")).unwrap();
        fs::create_dir_all(l.join("etc/added/x")).unwrap();
        fs::create_dir_all(l.join("usr/local")).unwrap();
        fs::create_dir_all(l.join("usr/share")).unwrap();
        fs::create_dir_all(l.join("home/ayse")).unwrap();
        fs::create_dir_all(l.join("data")).unwrap();
        fs::set_permissions(l.join("etc/sub"), fs::Permissions::from_mode(0o700)).unwrap();
        // "gone" lost a link, "same" and "deep" did not change.
        let got = changes(&b, &l).unwrap();
        assert_eq!(
            got,
            [
                Change::Copy("data".into()),
                Change::Copy("etc/added".into()),
                Change::Copy("etc/edited".into()),
                Change::Delete("etc/gone".into()),
                Change::Attributes("etc/sub".into()),
                Change::Copy("usr/local".into()),
            ]
        );
    }
}
