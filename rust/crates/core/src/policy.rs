//! What may happen without asking, and when it must wait.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::state::write_atomic;
use crate::system::{now, run};

const FILE: &str = "/etc/foxai-update/policy.json";
const DAY: u64 = 86_400;
pub const MAX_PAUSE_DAYS: u64 = 35;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Look and tell, change nothing.
    Notify,
    /// Prepare only when a security update waits.
    Security,
    /// Also prepare the update. It is tried at the next restart, which the
    /// user decides on.
    Prepare,
    Off,
}

impl Mode {
    pub const ALL: [(Mode, &str, &str); 4] = [
        (Mode::Notify, "bildir", "Yalnızca haber ver"),
        (Mode::Security, "guvenlik", "Güvenlik güncellemesi çıkınca arka planda hazırla"),
        (Mode::Prepare, "hazirla", "Her güncellemeyi arka planda hazırla"),
        (Mode::Off, "kapali", "Kendiliğinden bir şey yapma"),
    ];

    pub fn parse(name: &str) -> Result<Mode> {
        match Mode::ALL.iter().find(|(_, n, _)| *n == name) {
            Some((mode, ..)) => Ok(*mode),
            None => bail!("'{name}' diye bir kip yok (bildir, guvenlik, hazirla, kapali)"),
        }
    }

    pub fn name(self) -> &'static str {
        Mode::ALL.iter().find(|(m, ..)| *m == self).map_or("", |(_, n, _)| n)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    pub mode: Mode,
    /// Nothing happens on its own before this time.
    #[serde(default)]
    pub paused_until: u64,
}

impl Default for Policy {
    fn default() -> Self {
        Policy { mode: Mode::Notify, paused_until: 0 }
    }
}

impl Policy {
    pub fn load() -> Result<Policy> {
        match fs::read(FILE) {
            Ok(b) => serde_json::from_slice(&b).with_context(|| format!("{FILE} bozuk")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Policy::default()),
            Err(e) => Err(e).context(FILE),
        }
    }

    pub fn save(&self) -> Result<()> {
        write_atomic(Path::new(FILE), &serde_json::to_vec_pretty(self)?)
    }

    /// Zero days ends a pause. There is an upper limit because a pause also
    /// holds back security updates.
    pub fn pause(&mut self, days: u64) -> Result<()> {
        if days > MAX_PAUSE_DAYS {
            bail!("En çok {MAX_PAUSE_DAYS} gün duraklatılabilir");
        }
        self.paused_until = if days == 0 { 0 } else { now() + days * DAY };
        Ok(())
    }

    /// Whether waiting updates, `security` of them urgent, are prepared unasked.
    pub fn prepares(&self, security: usize) -> bool {
        !self.paused() && (self.mode == Mode::Prepare || self.mode == Mode::Security && security > 0)
    }

    pub fn paused(&self) -> bool {
        self.paused_until > now()
    }
}

/// Why now is a bad moment for heavy work, if it is.
pub fn busy() -> Option<String> {
    if on_battery() {
        return Some("Bilgisayar pilde".into());
    }
    if game_running() {
        return Some("Oyun çalışıyor".into());
    }
    let metered = run("busctl", &["get-property", "org.freedesktop.NetworkManager",
        "/org/freedesktop/NetworkManager", "org.freedesktop.NetworkManager", "Metered"]);
    // 1: metered, 3: probably metered.
    if metered.is_ok_and(|m| matches!(m.trim(), "u 1" | "u 3")) {
        return Some("Bağlantı kotalı".into());
    }
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    let load = fs::read_to_string("/proc/loadavg").unwrap_or_default();
    if load_is_high(&load, cores) {
        return Some("Bilgisayar yoğun".into());
    }
    None
}

fn load_is_high(loadavg: &str, cores: f64) -> bool {
    // The five minute value: a short peak does not count.
    loadavg.split(' ').nth(1).and_then(|l| l.parse::<f64>().ok()).is_some_and(|l| l > cores * 0.6)
}

fn on_battery() -> bool {
    let Ok(dir) = fs::read_dir("/sys/class/power_supply") else { return false };
    let mut mains = dir.filter_map(|e| e.ok()).filter_map(|e| {
        let kind = fs::read_to_string(e.path().join("type")).ok()?;
        (kind.trim() == "Mains").then(|| fs::read_to_string(e.path().join("online")).ok())?
    });
    let states: Vec<String> = mains.by_ref().collect();
    !states.is_empty() && states.iter().all(|s| s.trim() == "0")
}

/// Programs that only run while a game does.
const GAME: [&str; 6] = ["gamescope", "wineserver", "wine64-preloader", "reaper", "gamemodeauto", "pressure-vessel"];

fn game_running() -> bool {
    let Ok(dir) = fs::read_dir("/proc") else { return false };
    dir.filter_map(|e| e.ok()).any(|e| {
        fs::read_to_string(e.path().join("comm")).is_ok_and(|name| is_game(name.trim()))
    })
}

fn is_game(comm: &str) -> bool {
    // The kernel cuts names at 15 characters.
    GAME.iter().any(|g| comm == &g[..g.len().min(15)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_is_limited_and_can_end() {
        let mut p = Policy::default();
        assert!(!p.paused());
        p.pause(7).unwrap();
        assert!(p.paused());
        assert!(p.pause(MAX_PAUSE_DAYS + 1).is_err());
        assert!(p.paused());
        p.pause(0).unwrap();
        assert!(!p.paused());
    }

    #[test]
    fn only_security_updates_when_asked_so() {
        let mut p = Policy { mode: Mode::Security, paused_until: 0 };
        assert!(!p.prepares(0) && p.prepares(1));
        p.pause(1).unwrap();
        assert!(!p.prepares(1));
        assert!(!Policy::default().prepares(1));
    }

    #[test]
    fn modes_round_trip() {
        for (mode, name, _) in Mode::ALL {
            assert_eq!(Mode::parse(name).unwrap(), mode);
            assert_eq!(mode.name(), name);
        }
        assert!(Mode::parse("hep").is_err());
    }

    #[test]
    fn load_and_game_names() {
        assert!(load_is_high("0.1 9.70 1.0 1/2 3", 16.0));
        assert!(!load_is_high("20.0 9.50 1.0 1/2 3", 16.0));
        assert!(!load_is_high("", 16.0));
        assert!(is_game("wine64-preloade") && is_game("wineserver") && !is_game("wine-notes"));
    }
}
