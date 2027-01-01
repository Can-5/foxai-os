//! Which updates are waiting, split by who delivers them.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::approval;
use crate::channel::{Channel, PARTS};
use crate::state::write_atomic;
use crate::system::{now, run};
use crate::upstream;

pub const AVAILABLE: &str = "/var/lib/foxai-update/available.json";
/// The repository that may deliver `foxai-*` packages, and only those.
pub const FOXAI_REPO: &str = "foxai";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub security: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Available {
    /// Seconds since 1970; zero when never checked.
    pub checked: u64,
    pub channel: String,
    pub kernel_running: String,
    /// Set only when the channel offers another kernel than the running one.
    pub kernel_new: Option<String>,
    /// A security advisory names that kernel.
    #[serde(default)]
    pub kernel_security: bool,
    pub fedora: Vec<Package>,
    pub foxai: Vec<Package>,
}

impl Available {
    pub fn load() -> Result<Available> {
        match fs::read(AVAILABLE) {
            Ok(b) => serde_json::from_slice(&b).context("Denetim sonucu okunamadı"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Available::default()),
            Err(e) => Err(e).context(AVAILABLE),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.kernel_new.is_none() && self.fedora.is_empty() && self.foxai.is_empty()
    }

    pub fn security(&self) -> usize {
        self.fedora.iter().chain(&self.foxai).filter(|p| p.security).count() + usize::from(self.kernel_security)
    }

    pub fn summary(&self) -> String {
        if self.is_empty() {
            return "Sistem güncel".into();
        }
        let mut parts = Vec::new();
        if let Some(k) = &self.kernel_new {
            parts.push(format!("kernel {k}"));
        }
        if !self.fedora.is_empty() {
            parts.push(format!("{} Fedora paketi", self.fedora.len()));
        }
        if !self.foxai.is_empty() {
            parts.push(format!("{} FoxAI paketi", self.foxai.len()));
        }
        let mut text = parts.join(", ");
        if self.security() > 0 {
            text.push_str(&format!(" ({} güvenlik güncellemesi)", self.security()));
        }
        text
    }
}

pub fn check() -> Result<Available> {
    let channel = Channel::chosen()?;
    // Without the list the kernels of the channel are taken as they are.
    if let Err(e) = approval::refresh() {
        eprintln!("Kernel onay listesi alınamadı: {e:#}");
    }
    if let Err(e) = upstream::refresh() {
        eprintln!("kernel.org okunamadı: {e:#}");
    }
    let running = run("uname", &["-r"])?.trim().to_string();
    let latest = channel.latest()?;
    let upgrades = run(
        "dnf5",
        &["repoquery", "-q", "--refresh", "--upgrades", "--latest-limit=1",
          "--qf=%{name}\t%{evr}\t%{arch}\t%{repoid}\n"],
    )?;
    // Names of packages that an open security advisory would change.
    let advisories = run("dnf5", &["advisory", "list", "-q", "--updates", "--security"])?;
    let (fedora, foxai) = split(&upgrades, &advisories);
    let kernel_new = (!running.starts_with(&latest)).then_some(latest);
    let result = Available {
        checked: now(),
        channel: channel.name().into(),
        kernel_security: kernel_new.as_deref().is_some_and(|k| names_kernel(&advisories, k)),
        kernel_new,
        kernel_running: running,
        fedora,
        foxai,
    };
    write_atomic(Path::new(AVAILABLE), &serde_json::to_vec_pretty(&result)?)?;
    Ok(result)
}

/// Whether an advisory delivers this kernel.
fn names_kernel(advisories: &str, kernel: &str) -> bool {
    let wanted = format!("kernel-core-{kernel}.x86_64");
    advisories.split_whitespace().any(|w| w == wanted)
}

fn split(upgrades: &str, advisories: &str) -> (Vec<Package>, Vec<Package>) {
    let security: BTreeSet<&str> =
        advisories.lines().filter_map(|l| l.split_whitespace().find(|w| w.contains(".fc"))).collect();
    let (mut fedora, mut foxai) = (Vec::new(), Vec::new());
    for line in upgrades.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [name, evr, arch, repo] = fields[..] else { continue };
        let is_kernel = PARTS.iter().any(|p| {
            name.strip_prefix("kernel-longterm").or(name.strip_prefix("kernel")) == Some(*p)
        });
        // The kernel is chosen by its channel and shown on its own.
        if is_kernel {
            continue;
        }
        let version = evr.split_once(':').map_or(evr, |(_, v)| v);
        let package = Package {
            name: name.into(),
            version: version.into(),
            security: security.contains(format!("{name}-{version}.{arch}").as_str()),
        };
        match (repo == FOXAI_REPO, name.starts_with("foxai-")) {
            (true, true) => foxai.push(package),
            (false, false) => fedora.push(package),
            // Neither side may deliver the other's packages.
            _ => {}
        }
    }
    (fedora, foxai)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_are_kept_apart_and_security_is_marked() {
        let upgrades = "bash\t5.3.9-1.fc45\tx86_64\tupdates\n\
                        openssl-libs\t1:3.6.1-2.fc45\tx86_64\tupdates\n\
                        kernel-core\t7.9.1-300.fc45\tx86_64\tupdates\n\
                        kernel-headers\t7.9.1-300.fc45\tx86_64\tupdates\n\
                        foxai-hello\t0.2-1\tx86_64\tfoxai\n\
                        bash\t9-1\tx86_64\tfoxai\n\
                        foxai-release\t9-1\tnoarch\tupdates\n";
        let advisories = "Name Type Severity Package Issued\n\
                          FEDORA-2026-1 security Important openssl-libs-3.6.1-2.fc45.x86_64 2026-12-01\n";
        let (fedora, foxai) = split(upgrades, advisories);
        let names = |v: &[Package]| v.iter().map(|p| (p.name.clone(), p.security)).collect::<Vec<_>>();
        assert_eq!(
            names(&fedora),
            [("bash".into(), false), ("openssl-libs".into(), true), ("kernel-headers".into(), false)]
        );
        assert_eq!(names(&foxai), [("foxai-hello".into(), false)]);
    }

    #[test]
    fn a_kernel_with_a_security_fix_counts() {
        let list = "FEDORA-1 security Important kernel-core-7.3.11-300.fc45.x86_64 2026-12-24\n";
        assert!(names_kernel(list, "7.3.11-300.fc45"));
        assert!(!names_kernel(list, "7.3.1-300.fc45"));
        let a = Available { kernel_new: Some("7.3.11-300.fc45".into()), kernel_security: true, ..Available::default() };
        assert_eq!(a.security(), 1);
    }

    #[test]
    fn summary_reads_like_a_sentence() {
        let p = |s| Package { name: "a".into(), version: "1".into(), security: s };
        let a = Available {
            kernel_new: Some("7.9.1".into()),
            fedora: vec![p(true), p(false)],
            ..Available::default()
        };
        assert_eq!(a.summary(), "kernel 7.9.1, 2 Fedora paketi (1 güvenlik güncellemesi)");
        assert_eq!(Available::default().summary(), "Sistem güncel");
    }
}
