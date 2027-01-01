//! Everything a window or a script wants to know, in one piece.

use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::approval::Approvals;
use crate::bls;
use crate::boot::CONFIRMED;
use crate::channel::Channel;
use crate::check::Available;
use crate::policy::Policy;
use crate::signing::Key;
use crate::state::{Deployment, Event, State, Status};
use crate::system::{STATE, System};
use crate::upstream::Upstream;

pub const BUS_NAME: &str = "org.foxai.Update1";
pub const BUS_PATH: &str = "/org/foxai/Update1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub kernel: String,
    pub channel: String,
    pub policy: Policy,
    pub available: Available,
    /// Newest first.
    pub deployments: Vec<Deployment>,
    pub running: Option<String>,
    pub restart_needed: bool,
    /// Why this machine cannot be updated atomically, if it cannot.
    #[serde(default)]
    pub unsupported: Option<String>,
    /// Newest first.
    pub history: Vec<Event>,
    /// Which kernels FoxAI OS tried or holds back.
    #[serde(default)]
    pub approvals: Approvals,
    /// What kernel.org said last.
    #[serde(default)]
    pub upstream: Upstream,
    /// Whether Secure Boot lets drivers of this computer in. Asked as root.
    #[serde(default)]
    pub key: Key,
}

impl Report {
    /// When an update last proved healthy.
    pub fn last_update(&self) -> Option<u64> {
        self.history.iter().find(|e| e.text == CONFIRMED).map(|e| e.time)
    }

    pub fn collect() -> Result<Report> {
        let state = State::load(Path::new(STATE))?;
        let cmdline = std::fs::read_to_string("/proc/cmdline")?;
        let subvol = bls::subvol_of(&cmdline).unwrap_or_default();
        let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")?.trim().to_string();
        Ok(Report {
            key: Key::state(),
            upstream: Upstream::load(),
            kernel,
            channel: Channel::chosen()?.name().into(),
            policy: Policy::load()?,
            available: Available::load()?,
            running: state.by_subvol(&subvol).map(|d| d.id.clone()),
            restart_needed: state.with_status(Status::Staged).is_some(),
            unsupported: System::layout().and_then(|_| System::require_shared_home()).err().map(|e| format!("{e:#}")),
            deployments: state.deployments.into_iter().rev().collect(),
            approvals: Approvals::load(),
            history: state.history.into_iter().rev().collect(),
        })
    }
}
