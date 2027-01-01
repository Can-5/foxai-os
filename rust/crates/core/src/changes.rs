//! What an update changes: the packages of one system beside those of another.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::system::run;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub name: String,
    /// Empty for a package that was not there.
    #[serde(default)]
    pub old: String,
    /// Empty for one that is gone.
    #[serde(default)]
    pub new: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changes(pub Vec<Change>);

/// Installed packages with their versions, optionally in another root.
pub fn inventory(root: Option<&str>) -> Result<String> {
    const ALL: [&str; 4] = ["rpm", "-qa", "--qf", "%{NAME}\t%{VERSION}-%{RELEASE}\n"];
    let list = match root {
        Some(r) => run("chroot", &[&[r], &ALL[..]].concat())?,
        None => run(ALL[0], &ALL[1..])?,
    };
    if list.trim().is_empty() {
        bail!("RPM veritabanı boş görünüyor");
    }
    Ok(list)
}

fn read(list: &str) -> BTreeMap<&str, BTreeSet<&str>> {
    let mut all: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    // Imported keys are listed as packages and say nothing to a person.
    for (name, version) in list.lines().filter_map(|l| l.split_once('\t')).filter(|(n, _)| *n != "gpg-pubkey") {
        all.entry(name).or_default().insert(version);
    }
    all
}

impl Changes {
    pub fn between(before: &str, after: &str) -> Changes {
        let (before, after) = (read(before), read(after));
        let names: BTreeSet<&str> = before.keys().chain(after.keys()).copied().collect();
        let none = BTreeSet::new();
        Changes(
            names
                .into_iter()
                .filter_map(|name| {
                    let (old, new) = (before.get(name).unwrap_or(&none), after.get(name).unwrap_or(&none));
                    if old == new {
                        return None;
                    }
                    // Several kernels can be installed at once. What came and
                    // what went is told, or else what stayed.
                    let pick = |from: &BTreeSet<&str>, other: &BTreeSet<&str>| {
                        from.difference(other).last().or(from.last()).map(|v| v.to_string()).unwrap_or_default()
                    };
                    Some(Change { name: name.into(), old: pick(old, new), new: pick(new, old) })
                })
                .collect(),
        )
    }

    pub fn summary(&self) -> String {
        let count = |f: fn(&&Change) -> bool| self.0.iter().filter(f).count();
        let (added, gone) = (count(|c| c.old.is_empty()), count(|c| c.new.is_empty()));
        let parts: Vec<String> = [(self.0.len() - added - gone, "güncellendi"), (added, "eklendi"), (gone, "kaldırıldı")]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, what)| format!("{n} paket {what}"))
            .collect();
        if parts.is_empty() { "Paketler aynı".into() } else { parts.join(", ") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_came_went_and_moved() {
        let before = "bash\t5.3-1\nnano\t8-1\nkernel-core\t7.2.11-300\ngpg-pubkey\ta-1\n";
        let after = "bash\t5.3-2\ntree\t2-1\nkernel-core\t7.3.11-300\nkernel-core\t7.2.11-300\ngpg-pubkey\tb-1\n";
        let c = Changes::between(before, after);
        let told: Vec<_> = c.0.iter().map(|c| (c.name.as_str(), c.old.as_str(), c.new.as_str())).collect();
        assert_eq!(told, [("bash", "5.3-1", "5.3-2"), ("kernel-core", "7.2.11-300", "7.3.11-300"), ("nano", "8-1", ""), ("tree", "", "2-1")]);
        assert_eq!(c.summary(), "2 paket güncellendi, 1 paket eklendi, 1 paket kaldırıldı");
        assert_eq!(Changes::between(before, before).summary(), "Paketler aynı");
    }
}
