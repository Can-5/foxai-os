//! The signed list of kernels that FoxAI OS tried or holds back. It lies next
//! to the package repository and is signed with the same key.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::channel::newest_first;
use crate::state::write_atomic;
use crate::system::{run, run_dir, text};

const ADDRESS: &str = "https://can-5.github.io/foxai-os/kernels.json";
const KEYRING: &str = "/usr/share/foxai-release/foxai-os.gpg";
const KEPT: &str = "/var/lib/foxai-update/kernels.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tested {
    pub kernel: String,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub kernel: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Approvals {
    /// Grows with every edition, so an old list cannot be served again.
    pub serial: u64,
    /// Updated, started and rolled back in a virtual machine.
    #[serde(default)]
    pub tested: Vec<Tested>,
    /// Not offered in the stable and LTS channels.
    #[serde(default)]
    pub held: Vec<Held>,
}

impl Approvals {
    /// The list that was last fetched. It was verified before it was kept.
    pub fn load() -> Approvals {
        fs::read(KEPT).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn is_held(&self, kernel: &str) -> bool {
        self.held.iter().any(|h| h.kernel == kernel)
    }

    /// The date a kernel was tested on, `kernel` being a release or a version.
    pub fn tested_on(&self, kernel: &str) -> Option<&str> {
        let version = kernel.trim_end_matches(".x86_64");
        self.tested.iter().find(|t| t.kernel == version).map(|t| t.date.as_str())
    }
}

/// Fetches the list. The one at hand stays in use when that fails: no list may
/// ever stand between a computer and its security updates.
pub fn refresh() -> Result<Approvals> {
    if !Path::new(KEYRING).exists() {
        bail!("FoxAI OS imza anahtarı kurulu değil");
    }
    fs::create_dir_all(run_dir())?;
    let (list, signature) = (run_dir().join("kernels.json"), run_dir().join("kernels.json.sig"));
    for (from, to) in [(ADDRESS.to_string(), &list), (format!("{ADDRESS}.sig"), &signature)] {
        run("curl", &["-fsS", "--proto", "=https", "--max-time", "20", "--max-filesize", "1000000", "-o", &text(to), "--", &from])?;
    }
    run("gpgv", &["--keyring", KEYRING, &text(&signature), &text(&list)])
        .context("Kernel listesinin imzası doğrulanamadı")?;
    let new: Approvals = serde_json::from_slice(&fs::read(&list)?).context("Kernel listesi okunamadı")?;
    accept(&Approvals::load(), &new)?;
    write_atomic(Path::new(KEPT), &serde_json::to_vec_pretty(&new)?)?;
    Ok(new)
}

fn accept(old: &Approvals, new: &Approvals) -> Result<()> {
    if new.serial < old.serial {
        bail!("Sunucudaki kernel listesi eldekinden eski ({} < {})", new.serial, old.serial);
    }
    Ok(())
}

/// The kernel to take from `offered`, newest first. `running` is the version of
/// the running kernel, if it comes from the same channel.
///
/// Holding back a new kernel must not lead to an older one than the running
/// one, unless the running one is held back as well.
pub fn choose(offered: &[String], running: Option<&str>, list: &Approvals) -> Option<String> {
    let best = offered.iter().find(|k| !list.is_held(k));
    match (running.filter(|r| !list.is_held(r)), best) {
        (Some(r), Some(b)) if newest_first(b, r).is_lt() => Some(b.clone()),
        (Some(r), _) => Some(r.to_string()),
        (None, b) => b.cloned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(kernels: &[&str]) -> Approvals {
        let held = kernels.iter().map(|k| Held { kernel: k.to_string(), reason: "x".into() }).collect();
        Approvals { serial: 2, held, ..Approvals::default() }
    }

    fn pick(running: &str, stop: &[&str]) -> Option<String> {
        let offered = ["7.3.11-300.fc45", "7.2.11-300.fc45"].map(String::from);
        choose(&offered, Some(running), &held(stop))
    }

    #[test]
    fn a_held_kernel_is_passed_over_without_going_back() {
        let run = "7.3.10-300.fc45";
        assert_eq!(pick(run, &[]).unwrap(), "7.3.11-300.fc45");
        assert_eq!(pick(run, &["7.3.11-300.fc45"]).unwrap(), "7.3.10-300.fc45");
        assert_eq!(pick(run, &["7.3.11-300.fc45", "7.3.10-300.fc45"]).unwrap(), "7.2.11-300.fc45");
        assert_eq!(pick(run, &["7.3.11-300.fc45", "7.3.10-300.fc45", "7.2.11-300.fc45"]), None);
        // Newer than the running one and not held: taken.
        assert_eq!(pick("7.2.9-200.fc45", &["7.3.11-300.fc45"]).unwrap(), "7.2.11-300.fc45");
        // From another channel: what runs is no answer.
        let lts = ["6.18.71-200.fc45", "6.18.70-200.fc45"].map(String::from);
        assert_eq!(choose(&lts, None, &held(&["6.18.71-200.fc45"])).unwrap(), "6.18.70-200.fc45");
    }

    #[test]
    fn an_old_list_is_refused() {
        let new = Approvals { serial: 1, ..Approvals::default() };
        assert!(accept(&held(&[]), &new).is_err());
        assert!(accept(&new, &held(&[])).is_ok());
    }

    #[test]
    fn tested_ignores_the_architecture() {
        let list = Approvals { tested: vec![Tested { kernel: "7.3.11-300.fc45".into(), date: "2026-12-31".into() }], ..Approvals::default() };
        assert_eq!(list.tested_on("7.3.11-300.fc45.x86_64"), Some("2026-12-31"));
        assert_eq!(list.tested_on("7.3.1-300.fc45"), None);
    }
}
