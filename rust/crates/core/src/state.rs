//! What is known about each deployment, kept in one JSON file on `/var`.

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};

use crate::changes::Changes;
use crate::driver::Wish;
use crate::hardware::{Device, Seen};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Built, waiting for the next shutdown.
    Staged,
    /// Chosen for exactly one boot.
    Trial,
    /// Has booted and passed its health check.
    Good,
    /// Was tried and did not become healthy.
    Failed,
    /// Went stale before it was tried.
    Discarded,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Staged => "hazır, yeniden başlatma bekliyor",
            Status::Trial => "deneniyor",
            Status::Good => "sağlıklı",
            Status::Failed => "başarısız",
            Status::Discarded => "geçersiz",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deployment {
    pub id: String,
    /// Path of the root subvolume from the top of the filesystem.
    pub subvol: String,
    pub kernel: String,
    /// Seconds since 1970.
    pub created: u64,
    pub status: Status,
    /// Fingerprint of the installed packages this was built from.
    pub built_from: String,
    /// Fingerprint of the packages inside it.
    #[serde(default)]
    pub contents: String,
    /// The boot loader was told to try it. Without this a trial never began.
    #[serde(default)]
    pub armed: bool,
    /// Why it failed or was discarded.
    #[serde(default)]
    pub reason: Option<String>,
    /// What it was asked for beyond updating.
    #[serde(default)]
    pub wish: Option<Wish>,
    /// The devices that had to keep their driver.
    #[serde(default)]
    pub devices: Vec<Device>,
    /// Devices that lose or lost their driver with it, though it works.
    #[serde(default)]
    pub notes: Vec<String>,
    /// What else worked before. Losing it is told, but no reason to go back.
    #[serde(default)]
    pub seen: Seen,
    /// Its packages beside those of the system it was made from.
    #[serde(default)]
    pub changes: Changes,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub time: u64,
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub deployments: Vec<Deployment>,
    #[serde(default)]
    pub history: Vec<Event>,
    /// Package sets that were tried and did not become healthy.
    #[serde(default)]
    pub rejected: Vec<String>,
}

const HISTORY_LIMIT: usize = 200;

impl State {
    /// A missing file is an empty state. A damaged one is an error: guessing
    /// here could delete the system the user wants to return to.
    pub fn load(path: &Path) -> Result<State> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .with_context(|| format!("{} okunamadı, dosya bozuk", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
            Err(e) => Err(e).with_context(|| format!("{} okunamadı", path.display())),
        }
    }

    /// Written beside the old file and renamed over it, so a power cut leaves
    /// either the old state or the new one.
    pub fn save(&self, path: &Path) -> Result<()> {
        write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }

    pub fn get(&self, id: &str) -> Option<&Deployment> {
        self.deployments.iter().find(|d| d.id == id)
    }

    pub fn by_subvol(&self, subvol: &str) -> Option<&Deployment> {
        self.deployments.iter().find(|d| d.subvol == subvol)
    }

    pub fn with_status(&self, status: Status) -> Option<&Deployment> {
        self.deployments.iter().rev().find(|d| d.status == status)
    }

    pub fn set(&mut self, id: &str, status: Status, reason: Option<String>) -> Result<()> {
        let d = self
            .deployments
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or_else(|| anyhow!("{id} adında bir kurulum yok"))?;
        d.status = status;
        d.reason = reason;
        Ok(())
    }

    pub fn arm(&mut self, id: &str) {
        for d in self.deployments.iter_mut().filter(|d| d.id == id) {
            d.armed = true;
        }
    }

    pub fn note(&mut self, id: &str, text: &str) {
        for d in self.deployments.iter_mut().filter(|d| d.id == id) {
            d.notes.push(text.into());
        }
    }

    pub fn log(&mut self, time: u64, id: &str, text: impl Into<String>) {
        self.history.push(Event { time, id: id.into(), text: text.into() });
        let excess = self.history.len().saturating_sub(HISTORY_LIMIT);
        self.history.drain(..excess);
    }

    /// Deployments that may be deleted: everything except the running one, the
    /// one that starts next time, a waiting one, and the newest good one that
    /// is not running.
    pub fn prunable(&self, running: &str, default: &str) -> Vec<String> {
        let fallback = self
            .deployments
            .iter()
            .filter(|d| d.status == Status::Good && d.id != running)
            .max_by_key(|d| d.created)
            .map(|d| d.id.as_str());
        self.deployments
            .iter()
            .filter(|d| {
                d.id != running
                    && d.id != default
                    && Some(d.id.as_str()) != fallback
                    && !matches!(d.status, Status::Staged | Status::Trial)
            })
            .map(|d| d.id.clone())
            .collect()
    }
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or_else(|| anyhow!("{} için klasör yok", path.display()))?;
    fs::create_dir_all(dir)?;
    let tmp = path.with_extension("new");
    let mut file = File::create(&tmp).with_context(|| format!("{} yazılamadı", tmp.display()))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&tmp, path)?;
    File::open(dir)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dep(id: &str, created: u64, status: Status) -> Deployment {
        Deployment {
            id: id.into(),
            subvol: format!("foxai/{id}"),
            kernel: "1.2.3".into(),
            created,
            status,
            built_from: "x".into(),
            contents: "y".into(),
            armed: false,
            reason: None,
            wish: None,
            devices: vec![],
            notes: vec![],
            seen: Default::default(),
            changes: Default::default(),
        }
    }

    #[test]
    fn round_trip_and_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/state.json");
        assert_eq!(State::load(&path).unwrap(), State::default());
        let mut s = State { deployments: vec![dep("1", 1, Status::Staged)], ..State::default() };
        s.log(5, "1", "hazırlandı");
        s.save(&path).unwrap();
        assert_eq!(State::load(&path).unwrap(), s);
        assert!(!path.with_extension("new").exists());
    }

    #[test]
    fn damaged_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        fs::write(&path, b"{\"deploy").unwrap();
        assert!(State::load(&path).is_err());
    }

    #[test]
    fn prune_keeps_running_waiting_and_newest_good() {
        let s = State {
            deployments: vec![
                dep("old", 1, Status::Good),
                dep("prev", 2, Status::Good),
                dep("bad", 3, Status::Failed),
                dep("run", 4, Status::Good),
                dep("next", 5, Status::Staged),
            ],
            ..State::default()
        };
        assert_eq!(s.prunable("run", "run"), ["old", "bad"]);
        // After a rollback to "prev" the newer good one is the way forward.
        assert_eq!(s.prunable("prev", "prev"), ["old", "bad"]);
        // "old" was chosen by a rollback, the restart is still to come.
        assert_eq!(s.prunable("run", "old"), ["bad"]);
    }

    #[test]
    fn history_is_bounded() {
        let mut s = State::default();
        for i in 0..300 {
            s.log(i, "x", "y");
        }
        assert_eq!(s.history.len(), HISTORY_LIMIT);
        assert_eq!(s.history.last().unwrap().time, 299);
    }
}
