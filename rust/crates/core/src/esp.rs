//! Brings GRUB and shim on the EFI partition up to date.
//!
//! Their packages keep the files in `/usr/lib/efi` too. While an update is
//! built, the EFI partition is out of its reach; the files are copied once
//! the new system has proved healthy.

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};

const SOURCE: &str = "/usr/lib/efi";
const ESP: &str = "/boot/efi";

/// Returns how many files were replaced.
pub fn update() -> Result<usize> {
    if !Path::new(ESP).join("EFI").is_dir() {
        return Ok(0);
    }
    let mut count = 0;
    // Shim first: a newer shim starts an older GRUB, not always the reverse.
    for part in ["shim", "grub2"] {
        let Ok(versions) = fs::read_dir(Path::new(SOURCE).join(part)) else { continue };
        for version in versions {
            count += copy(&version?.path().join("EFI"), &Path::new(ESP).join("EFI"))?;
        }
    }
    Ok(count)
}

/// Copies files that differ. Only into folders that are there, and never a
/// configuration: that one belongs to this machine.
fn copy(from: &Path, to: &Path) -> Result<usize> {
    let mut count = 0;
    let Ok(entries) = fs::read_dir(from) else { return Ok(0) };
    for entry in entries {
        let entry = entry?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type()?.is_dir() {
            if target.is_dir() {
                count += copy(&source, &target)?;
            }
            continue;
        }
        if source.extension().is_some_and(|e| e == "cfg") {
            continue;
        }
        let new = fs::read(&source)?;
        if fs::read(&target).is_ok_and(|old| old == new) {
            continue;
        }
        // Complete beside the old file first, then take its name.
        let tmp = target.with_extension("new");
        let write = || -> std::io::Result<()> {
            let mut file = File::create(&tmp)?;
            file.write_all(&new)?;
            file.sync_all()?;
            fs::rename(&tmp, &target)
        };
        if let Err(e) = write() {
            let _ = fs::remove_file(&tmp);
            return Err(e).with_context(|| format!("{} yazılamadı", target.display()));
        }
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_only_what_differs_and_never_the_configuration() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a"), dir.path().join("b"));
        for d in [from.join("fedora"), from.join("other"), to.join("fedora")] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(from.join("fedora/grubx64.efi"), "2").unwrap();
        fs::write(from.join("fedora/same.efi"), "s").unwrap();
        fs::write(from.join("fedora/grub.cfg"), "package").unwrap();
        fs::write(from.join("other/x.efi"), "x").unwrap();
        fs::write(to.join("fedora/grubx64.efi"), "1").unwrap();
        fs::write(to.join("fedora/same.efi"), "s").unwrap();
        fs::write(to.join("fedora/grub.cfg"), "mine").unwrap();

        assert_eq!(copy(&from, &to).unwrap(), 1);
        let read = |f: &str| fs::read_to_string(to.join("fedora").join(f)).unwrap();
        assert_eq!((read("grubx64.efi"), read("grub.cfg")), ("2".into(), "mine".into()));
        assert!(!to.join("other").exists() && !to.join("fedora/grubx64.new").exists());
        assert_eq!(copy(&from, &to).unwrap(), 0);
    }
}
