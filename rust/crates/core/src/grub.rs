//! Tells GRUB what to do when the kernel of a trial cannot even be loaded.
//! Without this it waits at its menu for somebody to choose.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::state::write_atomic;

const CONFIG: &str = "/boot/grub2/grub.cfg";
/// Read by grub.cfg and never written by grub2-mkconfig.
const CUSTOM: &str = "/boot/grub2/custom.cfg";
const LINES: &str = "# foxai-update: a kernel that cannot be loaded leads back to the saved system\nset fallback=\"${saved_entry}\"\n";

pub fn ensure_fallback() -> Result<()> {
    if !fs::read_to_string(CONFIG).context(CONFIG)?.contains("custom.cfg") {
        bail!("{CONFIG} custom.cfg dosyasını okumuyor, açılış hatasında geri dönüş kurulamaz");
    }
    let old = match fs::read_to_string(CUSTOM) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).context(CUSTOM),
    };
    match with_fallback(&old) {
        Some(new) => write_atomic(Path::new(CUSTOM), new.as_bytes()),
        None => Ok(()),
    }
}

/// The file with our lines at the end, or nothing if they are there.
fn with_fallback(old: &str) -> Option<String> {
    if old.contains(LINES) {
        return None;
    }
    let gap = if old.is_empty() || old.ends_with('\n') { "" } else { "\n" };
    Some(format!("{old}{gap}{LINES}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_is_there_and_adds_once() {
        let new = with_fallback("set timeout=9").unwrap();
        assert!(new.starts_with("set timeout=9\n# foxai-update"));
        assert_eq!(with_fallback(&new), None);
        assert_eq!(with_fallback("").unwrap(), LINES);
    }
}
