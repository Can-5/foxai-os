//! Kernel channels. Versions always come from the repositories.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::approval::{self, Approvals};
use crate::state::write_atomic;
use crate::system::{run, succeeds};

const FILE: &str = "/etc/foxai-update/channel";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Testing,
    Mainline,
    Lts,
}

impl Channel {
    pub const ALL: [Channel; 4] = [Channel::Stable, Channel::Testing, Channel::Mainline, Channel::Lts];

    pub fn name(self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Testing => "testing",
            Channel::Mainline => "mainline",
            Channel::Lts => "lts",
        }
    }

    pub fn source(self) -> &'static str {
        match self {
            Channel::Stable => "Fedora",
            Channel::Testing => "Fedora test deposu",
            Channel::Mainline => "Fedora Rawhide (geliştirme sürümü)",
            Channel::Lts => "COPR kwizart (üçüncü taraf, Fedora imzası yok)",
        }
    }

    pub fn parse(name: &str) -> Result<Channel> {
        Channel::ALL
            .into_iter()
            .find(|c| c.name() == name.trim())
            .with_context(|| format!("'{}' diye bir kanal yok (stable, testing, mainline, lts)", name.trim()))
    }

    /// The chosen channel; stable when none was chosen.
    pub fn chosen() -> Result<Channel> {
        match fs::read_to_string(FILE) {
            Ok(name) => Channel::parse(&name),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Channel::Stable),
            Err(e) => Err(e).context(FILE),
        }
    }

    pub fn choose(self) -> Result<()> {
        write_atomic(Path::new(FILE), format!("{}\n", self.name()).as_bytes())
    }

    fn repos(self) -> &'static [&'static str] {
        match self {
            Channel::Stable => &["fedora", "updates"],
            Channel::Testing => &["fedora", "updates", "updates-testing"],
            Channel::Mainline => &["foxai-kernel-mainline"],
            Channel::Lts => &["foxai-kernel-lts"],
        }
    }

    /// Arguments that let DNF5 see this channel's extra repository.
    pub fn enable(self) -> Vec<String> {
        self.repos()
            .iter()
            .filter(|r| !matches!(**r, "fedora" | "updates"))
            .map(|r| format!("--enablerepo={r}"))
            .collect()
    }

    /// Name of the package family in this channel.
    pub fn family(self) -> &'static str {
        if self == Channel::Lts { "kernel-longterm" } else { "kernel" }
    }

    /// Newest version-release this channel offers now.
    pub fn latest(self) -> Result<String> {
        // Most of the time the newest is taken and this is one question.
        let newest = self.offers(1)?;
        if !self.follows_approvals() {
            return Ok(newest[0].clone());
        }
        let list = Approvals::load();
        if !list.is_held(&newest[0]) {
            return Ok(newest[0].clone());
        }
        let running = run("uname", &["-r"])?;
        let running = running.trim().trim_end_matches(".x86_64");
        let same = succeeds("rpm", &["-q", &format!("{}-core-{running}", self.family())]);
        approval::choose(&self.offers(5)?, same.then_some(running), &list)
            .with_context(|| format!("{} kanalındaki bütün kerneller FoxAI OS tarafından durduruldu", self.name()))
    }

    /// People in the other two channels are the ones who try kernels.
    pub fn follows_approvals(self) -> bool {
        matches!(self, Channel::Stable | Channel::Lts)
    }

    /// Up to `count` versions, newest first.
    fn offers(self, count: usize) -> Result<Vec<String>> {
        let mut args: Vec<String> = vec!["repoquery".into(), "-q".into()];
        args.extend(self.repos().iter().map(|r| format!("--repo={r}")));
        args.push("--arch=x86_64".into());
        args.push(format!("--latest-limit={count}"));
        args.push("--qf=%{version}-%{release}\n".into());
        args.push(format!("{}-core", self.family()));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = run("dnf5", &args)?;
        let mut versions: Vec<String> = out.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
        if versions.is_empty() {
            bail!("{} kanalında kernel bulunamadı", self.name());
        }
        if self != Channel::Mainline && let Some(rc) = versions.iter().find(|v| v.contains("rc")) {
            bail!("{} kanalı bir RC sürümü ({rc}) sundu, kabul edilmedi", self.name());
        }
        versions.sort_by(|a, b| newest_first(a, b));
        versions.dedup();
        Ok(versions)
    }
}

/// Kernel versions are numbers with dots and dashes between them.
pub(crate) fn newest_first(a: &str, b: &str) -> std::cmp::Ordering {
    let numbers = |v: &str| -> Vec<u64> { v.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect() };
    numbers(b).cmp(&numbers(a))
}

/// Parts of a kernel, without the family name.
pub const PARTS: [&str; 7] =
    ["", "-core", "-modules", "-modules-core", "-modules-extra", "-devel", "-devel-matched"];

/// Which parts are installed, whichever family they come from.
pub fn installed_parts(names: &str) -> Vec<&'static str> {
    PARTS
        .into_iter()
        .filter(|p| {
            names.lines().any(|n| n == format!("kernel{p}") || n == format!("kernel-longterm{p}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_unknown_is_refused() {
        for c in Channel::ALL {
            assert_eq!(Channel::parse(&format!("{}\n", c.name())).unwrap(), c);
        }
        assert!(Channel::parse("canary").is_err());
    }

    #[test]
    fn versions_are_sorted_as_numbers() {
        let mut v = ["7.3.9-300.fc45", "7.3.11-300.fc45", "7.3.11-301.fc45", "7.2.20-300.fc45"];
        v.sort_by(|a, b| newest_first(a, b));
        assert_eq!(v, ["7.3.11-301.fc45", "7.3.11-300.fc45", "7.3.9-300.fc45", "7.2.20-300.fc45"]);
    }

    #[test]
    fn stable_enables_no_extra_repository() {
        assert!(Channel::Stable.enable().is_empty());
        assert_eq!(Channel::Mainline.enable(), ["--enablerepo=foxai-kernel-mainline"]);
    }

    #[test]
    fn parts_ignore_unrelated_packages() {
        let names = "kernel-core\nkernel-modules-core\nkernel-headers\nkernel-tools\nkernel-longterm-devel\n";
        assert_eq!(installed_parts(names), ["-core", "-modules-core", "-devel"]);
    }
}
