//! A boot entry that opens the recovery menu instead of the desktop.
//!
//! It starts the system one would return to, not the default one: when the
//! default is what broke, the menu must not depend on it.

use std::fs;
use std::path::Path;

use anyhow::Result;

use crate::deploy::BootText;
use crate::state::{Deployment, State, Status, write_atomic};
use crate::system::{ENTRIES, System, run};

/// Sorts below all other entries, so it is never picked by accident.
const FILE: &str = "0-foxai-recovery.conf";
pub const ARGS: &str = "foxai.recovery=1 systemd.unit=foxai-recovery.target";

fn host<'a>(state: &'a State, default: &str) -> Option<&'a Deployment> {
    let good = || state.deployments.iter().filter(|d| d.status == Status::Good);
    good().filter(|d| d.id != default).max_by_key(|d| d.created).or_else(|| good().find(|d| d.id == default))
}

/// Call after the default or the set of deployments changed.
pub fn refresh(sys: &System, state: &State, default: &str) -> Result<()> {
    let file = Path::new(ENTRIES).join(FILE);
    let Some(d) = host(state, default) else {
        if file.exists() {
            fs::remove_file(&file)?;
        }
        return Ok(());
    };
    let options = crate::bls::options(&sys.cmdline, &d.subvol, false)
        .split_whitespace()
        .filter(|a| !matches!(*a, "quiet" | "rhgb" | "splash"))
        .chain(ARGS.split(' '))
        .collect::<Vec<_>>()
        .join(" ");
    let text = BootText { id: &d.id, title: "FoxAI OS kurtarma", kernel: &d.kernel, options: &options }.render()?;
    write_atomic(&file, text.as_bytes())?;
    run("restorecon", &[&crate::system::text(&file)])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(list: &[(&str, u64, Status)]) -> State {
        let deployments = list
            .iter()
            .map(|(id, created, status)| Deployment {
                id: id.to_string(),
                subvol: String::new(),
                kernel: String::new(),
                created: *created,
                status: *status,
                built_from: String::new(),
                contents: String::new(),
                armed: false,
                reason: None,
                wish: None,
                devices: vec![],
                notes: vec![],
                seen: Default::default(),
                changes: Default::default(),
            })
            .collect();
        State { deployments, ..State::default() }
    }

    #[test]
    fn prefers_a_healthy_system_that_is_not_the_default() {
        use Status::*;
        let id = |s: &State, d: &str| host(s, d).map(|d| d.id.clone());
        let s = state(&[("a", 1, Good), ("b", 2, Good), ("c", 3, Good), ("d", 4, Failed)]);
        assert_eq!(id(&s, "c").as_deref(), Some("b"));
        assert_eq!(id(&s, "a").as_deref(), Some("c"));
        assert_eq!(id(&state(&[("a", 1, Good), ("d", 2, Trial)]), "a").as_deref(), Some("a"));
        assert_eq!(id(&state(&[("d", 2, Failed)]), "a"), None);
    }
}
