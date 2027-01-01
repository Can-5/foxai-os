//! What kernel.org says: the newest stable kernel and which series still get
//! fixes. It only informs. Kernels come from the repositories, never from here.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::state::write_atomic;
use crate::system::{now, run, run_dir, text};

const ADDRESS: &str = "https://www.kernel.org/releases.json";
const KEPT: &str = "/var/lib/foxai-update/upstream.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub moniker: String,
    pub version: String,
    /// kernel.org announced its end.
    pub iseol: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Upstream {
    /// Seconds since 1970; zero when kernel.org was never reached.
    #[serde(default)]
    pub checked: u64,
    /// The newest stable version.
    #[serde(default)]
    pub stable: String,
    #[serde(default)]
    pub releases: Vec<Release>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Support {
    /// Gets fixes; the newest version of its series.
    Until(String),
    Ended,
    Unknown,
}

#[derive(Deserialize)]
struct Page {
    latest_stable: Latest,
    releases: Vec<Release>,
}

#[derive(Deserialize)]
struct Latest {
    version: String,
}

/// The numbers a version begins with: "7.3.11-300.fc45" is 7, 3, 11.
fn numbers(version: &str) -> Vec<u64> {
    version.split('-').next().unwrap_or("").split('.').map_while(|n| n.parse().ok()).collect()
}

/// "7.4" and "7.4.0" are the same kernel.
fn newer(a: &str, b: &str) -> bool {
    let full = |v: &str| {
        let mut n = numbers(v);
        n.resize(3, 0);
        n
    };
    full(a) > full(b)
}

fn parse(page: &[u8]) -> Result<Upstream> {
    let page: Page = serde_json::from_slice(page).context("kernel.org'un listesi okunamadı")?;
    // This text goes to windows and terminals.
    let plain = |v: &str| v.len() < 40 && v.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c));
    if numbers(&page.latest_stable.version).len() < 2 || page.latest_stable.version.contains("rc") {
        bail!("kernel.org'un listesinde kararlı sürüm yok");
    }
    let all = page.releases.iter().flat_map(|r| [&r.version, &r.moniker]).chain([&page.latest_stable.version]);
    if !all.into_iter().all(|v| plain(v)) {
        bail!("kernel.org'un listesi beklenen biçimde değil");
    }
    Ok(Upstream { checked: now(), stable: page.latest_stable.version, releases: page.releases })
}

/// Asks kernel.org. Nothing depends on the answer, so a failure changes nothing.
pub fn refresh() -> Result<Upstream> {
    fs::create_dir_all(run_dir())?;
    let file = run_dir().join("releases.json");
    run("curl", &["-fsS", "--proto", "=https", "--max-time", "20", "--max-filesize", "1000000", "-o", &text(&file), "--", ADDRESS])?;
    let new = parse(&fs::read(&file)?)?;
    write_atomic(Path::new(KEPT), &serde_json::to_vec_pretty(&new)?)?;
    Ok(new)
}

impl Upstream {
    pub fn load() -> Upstream {
        fs::read(KEPT).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn support(&self, kernel: &str) -> Support {
        let mine = numbers(kernel);
        if mine.len() < 2 || self.releases.is_empty() || kernel.contains("rc") {
            return Support::Unknown;
        }
        match self.releases.iter().find(|r| numbers(&r.version).starts_with(&mine[..2])) {
            Some(r) if r.iseol => Support::Ended,
            Some(r) => Support::Until(r.version.clone()),
            // Old series leave the list. A newer one is not on it yet.
            None if newer(&self.stable, kernel) => Support::Ended,
            None => Support::Unknown,
        }
    }

    /// What a person should know about `kernel`, the one that runs or waits.
    pub fn about(&self, kernel: &str) -> Option<String> {
        let series = numbers(kernel).iter().take(2).map(u64::to_string).collect::<Vec<_>>().join(".");
        Some(match self.support(kernel) {
            Support::Unknown => return None,
            Support::Ended => format!("kernel.org {series} serisini artık desteklemiyor, yeni açıklar kapatılmaz."),
            Support::Until(last) if newer(&last, kernel) => {
                format!("kernel.org'da bu serinin en yenisi {last}, kanalınıza henüz gelmedi.")
            }
            Support::Until(_) if newer(&self.stable, kernel) => {
                format!("{series} serisi destekleniyor ve güncel. kernel.org'daki en yeni kararlı sürüm {}.", self.stable)
            }
            Support::Until(_) => "kernel.org'daki en yeni kararlı sürüm bu.".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"{"latest_stable":{"version":"7.4"},"releases":[
        {"moniker":"mainline","version":"7.4","iseol":false,"source":"x"},
        {"moniker":"stable","version":"7.3.11","iseol":false},
        {"moniker":"longterm","version":"6.18.71","iseol":false},
        {"moniker":"longterm","version":"5.15.227","iseol":true}]}"#;

    #[test]
    fn support_follows_the_series() {
        let u = parse(PAGE.as_bytes()).unwrap();
        assert_eq!(u.support("7.3.10-300.fc45.x86_64"), Support::Until("7.3.11".into()));
        assert_eq!(u.support("5.15.227-1"), Support::Ended);
        assert_eq!(u.support("7.2.20-200.fc44"), Support::Ended);
        // 7.30 is not 7.3, and a kernel newer than the list is not old.
        assert_eq!(u.support("7.30.1-1"), Support::Unknown);
        assert_eq!(u.support("7.5.0-0.rc1.1.fc46"), Support::Unknown);
        assert_eq!(Upstream::default().support("7.3.11-300.fc45"), Support::Unknown);
    }

    #[test]
    fn the_sentence_names_what_is_missing() {
        let u = parse(PAGE.as_bytes()).unwrap();
        assert!(u.about("7.3.10-300.fc45").unwrap().contains("7.3.11"));
        assert!(u.about("7.3.11-300.fc45").unwrap().ends_with("sürüm 7.4."));
        assert!(u.about("7.4.0-300.fc45").unwrap().ends_with("bu."));
        assert!(u.about("7.2.20-200.fc44").unwrap().contains("artık desteklemiyor"));
    }

    #[test]
    fn a_strange_list_is_refused() {
        assert!(parse(b"<html>").is_err());
        assert!(parse(PAGE.replace("7.3.11", "7.3\\u001b[2J").as_bytes()).is_err());
        assert!(parse(PAGE.replace(r#""version":"7.4"}"#, r#""version":"7.5-rc1"}"#).as_bytes()).is_err());
    }
}
