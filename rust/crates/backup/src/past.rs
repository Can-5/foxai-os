//! Looking into the snapshots of `/home` and bringing files back. Everything
//! here runs with the rights of the user: a snapshot shows each user what the
//! files themselves would.

use std::fs::{self, DirBuilder, Metadata};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, bail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Deleted,
    Changed,
    Same,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// From the home folder on.
    pub path: PathBuf,
    pub name: String,
    pub folder: bool,
    pub size: u64,
    pub modified: u64,
    pub change: Change,
}

/// A home folder as it was, beside the one of today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Past {
    pub old: PathBuf,
    pub now: PathBuf,
}

impl Past {
    fn entry(&self, path: PathBuf, old: &Metadata) -> Entry {
        let change = match fs::symlink_metadata(self.now.join(&path)) {
            Err(_) => Change::Deleted,
            Ok(m) if m.file_type() != old.file_type() => Change::Changed,
            Ok(m) if !old.is_dir() && (m.len(), m.mtime(), m.mtime_nsec()) != (old.len(), old.mtime(), old.mtime_nsec()) => Change::Changed,
            Ok(_) => Change::Same,
        };
        Entry {
            name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            folder: old.is_dir(),
            size: old.len(),
            modified: old.mtime().max(0) as u64,
            change,
            path,
        }
    }

    /// A folder as it was: folders first, each part by name.
    pub fn list(&self, folder: &Path) -> Result<Vec<Entry>> {
        let dir = self.old.join(folder);
        let read = fs::read_dir(&dir).with_context(|| format!("{} okunamadı", folder.display()))?;
        let mut all: Vec<Entry> =
            read.flatten().filter_map(|e| Some(self.entry(folder.join(e.file_name()), &e.metadata().ok()?))).collect();
        all.sort_by_cached_key(|e| (!e.folder, e.name.to_lowercase()));
        Ok(all)
    }

    /// What was there and is gone, without hidden folders of programs. Of a
    /// deleted folder only the folder itself.
    pub fn deleted(&self, limit: usize, stop: &AtomicBool) -> Vec<Entry> {
        let (mut found, mut open) = (vec![], vec![PathBuf::new()]);
        while let Some(folder) = open.pop() {
            for e in fs::read_dir(self.old.join(&folder)).into_iter().flatten().flatten() {
                if stop.load(Ordering::Relaxed) || found.len() >= limit {
                    return found;
                }
                let hidden = e.file_name().as_encoded_bytes().first() == Some(&b'.');
                let Ok(meta) = e.metadata() else { continue };
                if hidden {
                    continue;
                }
                let entry = self.entry(folder.join(e.file_name()), &meta);
                match entry.change {
                    Change::Deleted => found.push(entry),
                    Change::Same if entry.folder => open.push(entry.path),
                    _ => {}
                }
            }
        }
        found
    }

    /// Copies back what was. Never replaces anything: when the place is taken,
    /// the old one is put beside it with its date in the name.
    pub fn restore(&self, path: &Path, date: &str) -> Result<PathBuf> {
        if path.as_os_str().is_empty() || !path.components().all(|c| matches!(c, Component::Normal(_))) {
            bail!("Geçersiz yol: {}", path.display());
        }
        let from = self.old.join(path);
        fs::symlink_metadata(&from).with_context(|| format!("{} kayıtta yok", path.display()))?;
        let to = free_name(&self.now.join(path), date);
        // Folders around it that are gone as well. Nobody else looks into them
        // until they have the rights they had.
        let mut made = vec![];
        for folder in path.ancestors().skip(1).collect::<Vec<_>>().into_iter().rev() {
            let (was, is) = (self.old.join(folder), self.now.join(folder));
            if !is.exists() {
                DirBuilder::new().mode(0o700).create(&is).with_context(|| format!("{} açılamadı", folder.display()))?;
                made.push((is, fs::metadata(was)?.permissions()));
            }
        }
        let out = Command::new("cp").args(["-a", "--reflink=auto", "--update=none-fail", "-T", "--"]).arg(&from).arg(&to).env("LC_ALL", "C.UTF-8").output()?;
        for (folder, rights) in made.into_iter().rev() {
            fs::set_permissions(folder, rights)?;
        }
        if !out.status.success() {
            let why = String::from_utf8_lossy(&out.stderr);
            bail!("{} tam olarak geri getirilemedi: {}", path.display(), why.lines().next().unwrap_or_default());
        }
        Ok(to)
    }
}

/// `Rapor.odt`, or `Rapor (31 Aralık 14.05).odt` when that is taken.
pub fn free_name(wish: &Path, date: &str) -> PathBuf {
    if fs::symlink_metadata(wish).is_err() {
        return wish.to_path_buf();
    }
    let part = |p: Option<&std::ffi::OsStr>| p.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    // A folder "v1.2" has no extension.
    let (stem, end) = match wish.extension() {
        Some(e) if !wish.is_dir() => (part(wish.file_stem()), format!(".{}", e.to_string_lossy())),
        _ => (part(wish.file_name()), String::new()),
    };
    (1..)
        .map(|n| if n == 1 { format!("{stem} ({date}){end}") } else { format!("{stem} ({date}) {n}{end}") })
        .map(|name| wish.with_file_name(name))
        .find(|p| fs::symlink_metadata(p).is_err())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn homes() -> (tempfile::TempDir, Past) {
        let dir = tempfile::tempdir().unwrap();
        let past = Past { old: dir.path().join("old"), now: dir.path().join("now") };
        for base in [&past.old, &past.now] {
            fs::create_dir_all(base.join("Belgeler")).unwrap();
            fs::write(base.join("Belgeler/ayni.txt"), "a").unwrap();
        }
        let time = fs::metadata(past.old.join("Belgeler/ayni.txt")).unwrap().modified().unwrap();
        fs::File::options().write(true).open(past.now.join("Belgeler/ayni.txt")).unwrap().set_modified(time).unwrap();
        fs::write(past.old.join("Belgeler/rapor.odt"), "eski metin").unwrap();
        fs::write(past.now.join("Belgeler/rapor.odt"), "yeni").unwrap();
        fs::create_dir_all(past.old.join("Tatil/2026")).unwrap();
        fs::write(past.old.join("Tatil/2026/deniz.jpg"), "resim").unwrap();
        fs::create_dir(past.old.join(".cache")).unwrap();
        (dir, past)
    }

    #[test]
    fn a_folder_shows_what_became_of_its_files() {
        let (_d, past) = homes();
        let seen: Vec<_> = past.list(Path::new("Belgeler")).unwrap().into_iter().map(|e| (e.name, e.change)).collect();
        assert_eq!(seen, [("ayni.txt".into(), Change::Same), ("rapor.odt".into(), Change::Changed)]);
        assert!(past.list(Path::new("yok")).is_err());
    }

    #[test]
    fn deleted_things_are_found_once_and_without_program_folders() {
        let (_d, past) = homes();
        let found = past.deleted(10, &AtomicBool::new(false));
        assert_eq!(found.iter().map(|e| e.path.as_path()).collect::<Vec<_>>(), [Path::new("Tatil")]);
        assert!(past.deleted(10, &AtomicBool::new(true)).is_empty());
    }

    #[test]
    fn restoring_replaces_nothing() {
        let (_d, past) = homes();
        let to = past.restore(Path::new("Belgeler/rapor.odt"), "1 Ocak 10.00").unwrap();
        assert_eq!(to, past.now.join("Belgeler/rapor (1 Ocak 10.00).odt"));
        assert_eq!(fs::read_to_string(&to).unwrap(), "eski metin");
        assert_eq!(fs::read_to_string(past.now.join("Belgeler/rapor.odt")).unwrap(), "yeni");
        let again = past.restore(Path::new("Belgeler/rapor.odt"), "1 Ocak 10.00").unwrap();
        assert_eq!(again, past.now.join("Belgeler/rapor (1 Ocak 10.00) 2.odt"));
        // The folder around it is gone as well.
        past.restore(Path::new("Tatil/2026/deniz.jpg"), "x").unwrap();
        assert_eq!(fs::read_to_string(past.now.join("Tatil/2026/deniz.jpg")).unwrap(), "resim");
    }

    #[test]
    fn a_private_folder_comes_back_private_and_odd_names_come_back() {
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::PermissionsExt;
        let (_d, past) = homes();
        let rights = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        fs::create_dir_all(past.old.join("Ozel/alt")).unwrap();
        fs::write(past.old.join("Ozel/alt/gizli.txt"), "g").unwrap();
        fs::set_permissions(past.old.join("Ozel/alt"), fs::Permissions::from_mode(0o750)).unwrap();
        fs::set_permissions(past.old.join("Ozel"), fs::Permissions::from_mode(0o700)).unwrap();
        past.restore(Path::new("Ozel/alt/gizli.txt"), "x").unwrap();
        assert_eq!((rights(&past.now.join("Ozel")), rights(&past.now.join("Ozel/alt"))), (0o700, 0o750));
        let odd = Path::new(std::ffi::OsStr::from_bytes(b"resim\xfe.jpg"));
        fs::write(past.old.join(odd), "r").unwrap();
        assert_eq!(fs::read_to_string(past.restore(odd, "x").unwrap()).unwrap(), "r");
    }

    #[test]
    fn restoring_stays_in_the_home_folder() {
        let (_d, past) = homes();
        for bad in ["", "..", "../now/x", "/etc/passwd", "a/../../b"] {
            assert!(past.restore(Path::new(bad), "x").is_err(), "{bad}");
        }
    }

    #[test]
    fn links_come_back_as_links() {
        let (_d, past) = homes();
        symlink("/etc/passwd", past.old.join("bag")).unwrap();
        fs::write(past.old.join("-rf"), "ad").unwrap();
        let to = past.restore(Path::new("bag"), "x").unwrap();
        assert_eq!(fs::read_link(to).unwrap(), Path::new("/etc/passwd"));
        assert!(past.restore(Path::new("-rf"), "x").is_ok());
        // A dangling link also takes its place.
        symlink("/yok", past.now.join("dolu")).unwrap();
        assert_ne!(free_name(&past.now.join("dolu"), "x"), past.now.join("dolu"));
    }
}
