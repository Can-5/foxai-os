//! What the system itself leaves on the disk and can do without.

use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::system::{lock, mount_points, require_root, run};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Junk {
    /// Packages that were downloaded and installed.
    Packages,
    Journal,
    Crashes,
}

const JOURNAL: &str = "/var/log/journal";
const CRASHES: &str = "/var/lib/systemd/coredump";
const PACKAGES: &str = "/var/cache/libdnf5";
/// What stays of the journal: enough to look into a fault of last week.
const JOURNAL_KEPT: u64 = 100 << 20;

impl Junk {
    pub const ALL: [(Junk, &str); 3] = [(Junk::Packages, "paketler"), (Junk::Journal, "gunluk"), (Junk::Crashes, "cokme")];

    pub fn parse(name: &str) -> Result<Junk> {
        match Junk::ALL.iter().find(|(_, n)| *n == name) {
            Some((junk, _)) => Ok(*junk),
            None => bail!("'{name}' diye bir temizlik yok (paketler, gunluk, cokme)"),
        }
    }

    pub fn name(self) -> &'static str {
        Junk::ALL.iter().find(|(j, _)| *j == self).map_or("", |(_, n)| n)
    }

    /// About how much would be freed.
    pub fn size(self) -> u64 {
        match self {
            Junk::Packages => packages(Path::new(PACKAGES)).iter().filter_map(|p| fs::metadata(p).ok()).map(|m| m.blocks() * 512).sum(),
            Junk::Journal => size_of(Path::new(JOURNAL)).saturating_sub(JOURNAL_KEPT),
            Junk::Crashes => size_of(Path::new(CRASHES)),
        }
    }

    pub fn remove(self) -> Result<u64> {
        require_root()?;
        let before = self.size();
        match self {
            Junk::Packages => {
                // An update that is being prepared needs its downloads.
                let _lock = lock()?;
                run("dnf5", &["clean", "packages"])?;
            }
            Junk::Journal => {
                // Only closed files can go.
                run("journalctl", &["--rotate"])?;
                run("journalctl", &[&format!("--vacuum-size={JOURNAL_KEPT}")])?;
            }
            Junk::Crashes => {
                for e in fs::read_dir(CRASHES).into_iter().flatten().flatten() {
                    if e.file_type().is_ok_and(|t| t.is_file()) {
                        fs::remove_file(e.path()).with_context(|| e.path().display().to_string())?;
                    }
                }
            }
        }
        Ok(before.saturating_sub(self.size()))
    }
}

/// Package files below the cache, without the lists of the repositories.
fn packages(cache: &Path) -> Vec<PathBuf> {
    let repos = fs::read_dir(cache).into_iter().flatten().flatten().map(|r| r.path().join("packages"));
    repos.flat_map(|p| fs::read_dir(p).into_iter().flatten().flatten()).map(|f| f.path()).collect()
}

/// A Btrfs subvolume inside another one. It looks like another filesystem, but
/// for a person it is a folder like any other.
fn is_nested(path: &Path, meta: &fs::Metadata, around: u64, mounts: &HashSet<PathBuf>) -> bool {
    meta.is_dir() && meta.dev() != around && meta.ino() == 256 && !mounts.contains(path)
}

/// All of them below a folder, without snapshots and containers.
pub fn nested(top: &Path) -> Vec<PathBuf> {
    let mounts = mount_points();
    let Ok(meta) = fs::symlink_metadata(top) else { return vec![] };
    let (mut found, mut open) = (vec![], vec![(top.to_path_buf(), meta.dev())]);
    while let Some((dir, dev)) = open.pop() {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            if !e.file_type().is_ok_and(|t| t.is_dir()) || e.file_name() == ".snapshots" || e.path().ends_with(".local/share/containers") {
                continue;
            }
            let (path, Ok(m)) = (e.path(), e.metadata()) else { continue };
            if m.dev() == dev {
                open.push((path, dev));
            } else if is_nested(&path, &m, dev, &mounts) {
                open.push((path.clone(), m.dev()));
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// Is there a file anywhere in this folder?
pub fn any_file(folder: &Path) -> bool {
    fs::read_dir(folder).into_iter().flatten().flatten().any(|e| !e.file_type().is_ok_and(|t| t.is_dir()) || any_file(&e.path()))
}

/// Space a folder takes on the disk. Does not follow links or enter other
/// filesystems, and counts a file with several names once.
pub fn size_of(path: &Path) -> u64 {
    let Ok(top) = fs::symlink_metadata(path) else { return 0 };
    let mounts = mount_points();
    let (mut sum, mut seen, mut open) = (top.blocks() * 512, HashSet::new(), vec![]);
    if top.is_dir() {
        open.push((path.to_path_buf(), top.dev()));
    }
    while let Some((dir, dev)) = open.pop() {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            if (m.dev() != dev && !is_nested(&e.path(), &m, dev, &mounts)) || (!m.is_dir() && m.nlink() > 1 && !seen.insert((m.dev(), m.ino()))) {
                continue;
            }
            sum += m.blocks() * 512;
            if m.is_dir() {
                open.push((e.path(), m.dev()));
            }
        }
    }
    sum
}

/// "1,4 GB", as file managers write it.
pub fn human(bytes: u64) -> String {
    let (mut v, mut unit) = (bytes as f64, "B");
    for next in ["KB", "MB", "GB", "TB"] {
        // What would be written as "1000" belongs to the next unit.
        if v < 999.5 {
            break;
        }
        v /= 1000.0;
        unit = next;
    }
    if unit == "B" || v >= 99.95 { format!("{v:.0} {unit}") } else { format!("{v:.1} {unit}").replace('.', ",") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for (j, n) in Junk::ALL {
            assert_eq!((Junk::parse(n).unwrap(), j.name()), (j, n));
        }
        assert!(Junk::parse("../etc").is_err());
    }

    #[test]
    fn sizes_count_links_once_and_follow_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (a, other) = (dir.path().join("a"), tempfile::tempdir().unwrap());
        fs::create_dir(&a).unwrap();
        fs::write(other.path().join("big"), vec![1; 4 << 20]).unwrap();
        fs::write(a.join("x"), vec![1; 1 << 20]).unwrap();
        fs::hard_link(a.join("x"), a.join("y")).unwrap();
        std::os::unix::fs::symlink(other.path(), a.join("link")).unwrap();
        let size = size_of(&a);
        assert!((1 << 20..3 << 20).contains(&size), "{size}");
        assert_eq!(size_of(&a.join("missing")), 0);
    }

    #[test]
    fn sizes_are_readable() {
        assert_eq!(["0 B", "999 B", "1,0 KB", "1,0 MB", "1,4 GB", "250 GB"], [0, 999, 1000, 999_700, 1_440_000_000, 250_000_000_000].map(human).each_ref().map(String::as_str));
    }
}
