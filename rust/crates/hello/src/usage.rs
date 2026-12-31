//! Memory and processor time of each service, read from its control group.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub struct Unit {
    pub name: String,
    /// Memory the programs hold themselves, without file cache.
    pub memory: u64,
    /// Of one processor core.
    pub cpu: f32,
}

#[derive(Default)]
pub struct Usage {
    pub units: Vec<Unit>,
    pub used: u64,
    pub total: u64,
    before: HashMap<PathBuf, u64>,
    at: Option<Instant>,
}

impl Usage {
    pub fn refresh(&mut self) {
        let elapsed = self.at.map(|t| t.elapsed().as_micros() as f32);
        self.at = Some(Instant::now());
        let mut seen = HashMap::new();
        self.units.clear();
        for dir in groups() {
            let read = |f: &str, key: &str| {
                fs::read_to_string(dir.join(f)).ok().and_then(|t| field(&t, key)).unwrap_or(0)
            };
            let time = read("cpu.stat", "usage_usec");
            let cpu = match (elapsed, self.before.get(&dir)) {
                (Some(e), Some(old)) if e > 0.0 => time.saturating_sub(*old) as f32 / e * 100.0,
                _ => 0.0,
            };
            let memory = read("memory.stat", "anon");
            let name = dir.file_name().map(|n| readable(&n.to_string_lossy())).unwrap_or_default();
            seen.insert(dir, time);
            if memory > 0 {
                self.units.push(Unit { name, memory, cpu });
            }
        }
        self.before = seen;
        self.units.sort_by_key(|u| std::cmp::Reverse(u.memory));
        let info = fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let kib = |key| field(&info, key).unwrap_or(0) * 1024;
        self.total = kib("MemTotal:");
        self.used = self.total.saturating_sub(kib("MemAvailable:"));
    }
}

fn field(text: &str, key: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.split_whitespace().next() == Some(key))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

fn groups() -> Vec<PathBuf> {
    let root = Path::new("/sys/fs/cgroup");
    let mut out = children(&root.join("system.slice"));
    for user in children(&root.join("user.slice")) {
        for manager in children(&user) {
            if manager.extension().is_some_and(|e| e == "scope") {
                out.push(manager);
                continue;
            }
            for slice in children(&manager) {
                out.extend(children(&slice));
            }
        }
    }
    out
}

fn children(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    entries.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.is_dir()).collect()
}

/// `app-org.kde.konsole-1234.scope` becomes `org.kde.konsole`.
fn readable(unit: &str) -> String {
    let name = unit.rsplit_once('.').map_or(unit, |(n, _)| n);
    let name = name.strip_prefix("app-").unwrap_or(name);
    let name = name.split('@').next().unwrap_or(name);
    let name = match name.rsplit_once('-') {
        Some((n, id)) if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => n,
        _ => name,
    };
    name.replace("\\x2d", "-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_names_are_readable() {
        assert_eq!(readable("app-org.kde.konsole-1234.scope"), "org.kde.konsole");
        assert_eq!(readable("NetworkManager.service"), "NetworkManager");
        assert_eq!(readable("app-foxai\\x2dhello@ab12.service"), "foxai-hello");
        assert_eq!(readable("plasma-kwin_wayland.service"), "plasma-kwin_wayland");
    }

    #[test]
    fn fields_need_the_whole_key() {
        assert_eq!(field("anon_thp 5\nanon 42\n", "anon"), Some(42));
        assert_eq!(field("MemTotal:  16 kB", "MemTotal:"), Some(16));
    }
}
