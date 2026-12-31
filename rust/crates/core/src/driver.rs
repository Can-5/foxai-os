//! Drivers that Fedora does not ship. They are installed like an update: into
//! the next system, which is tried once.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::hardware::Device;
use crate::signing::Key;
use crate::system::run;

/// Fedora itself describes this repository, in fedora-workstation-repositories.
const NVIDIA_REPO: &str = "rpmfusion-nonfree-nvidia-driver";
/// The free driver would take the card first.
const NVIDIA_ARGS: [&str; 2] = ["rd.driver.blacklist=nouveau,nova_core", "modprobe.blacklist=nouveau,nova_core"];

/// A wish about the next system that goes beyond updating it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Wish {
    Nvidia,
    /// Back to the driver that comes with the kernel.
    Nouveau,
}

impl Wish {
    pub fn parse(name: &str) -> Result<Wish> {
        match name {
            "nvidia" => Ok(Wish::Nvidia),
            "nouveau" => Ok(Wish::Nouveau),
            _ => bail!("'{name}' diye bir sürücü yok (nvidia, nouveau)"),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Wish::Nvidia => "nvidia",
            Wish::Nouveau => "nouveau",
        }
    }

    /// Refuses what could not work, before anything is downloaded.
    pub fn check(self, devices: &[Device]) -> Result<()> {
        match self {
            Wish::Nvidia => {
                let mut cards = devices.iter().filter(|d| d.is_nvidia_card()).peekable();
                if cards.peek().is_none() {
                    bail!("Bu bilgisayarda NVIDIA ekran kartı yok");
                }
                if !cards.any(Device::current_nvidia_driver_fits) {
                    bail!("NVIDIA'nın güncel sürücüsü bu kartı desteklemiyor. Kernelin kendi sürücüsü (nouveau) kullanılmaya devam eder");
                }
                if Key::state() == Key::Missing {
                    bail!("Secure Boot açık. Önce bu bilgisayarın imza anahtarını tanıtın: foxai-update anahtar");
                }
            }
            Wish::Nouveau => {
                if !nvidia_installed(&run("rpm", &["-qa", "--qf", "%{NAME}\n"])?) {
                    bail!("NVIDIA sürücüsü kurulu değil");
                }
            }
        }
        Ok(())
    }

    /// DNF5 calls that make it true. `kernel` is a version of `family`.
    pub fn transactions(self, family: &str, kernel: &str) -> Vec<Vec<String>> {
        let all = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        match self {
            Wish::Nvidia => {
                let mut install = all(&["install", "akmod-nvidia", "xorg-x11-drv-nvidia-power"]);
                install.insert(1, format!("--enablerepo={NVIDIA_REPO}"));
                install.push(format!("{family}-devel-{kernel}"));
                vec![
                    all(&["install", "fedora-workstation-repositories"]),
                    install,
                    // Its updates come with the others from now on.
                    all(&["config-manager", "setopt", &format!("{NVIDIA_REPO}.enabled=1")]),
                ]
            }
            Wish::Nouveau => vec![
                all(&["remove", "*kmod-nvidia*", "xorg-x11-drv-nvidia*"]),
                all(&["config-manager", "setopt", &format!("{NVIDIA_REPO}.enabled=0")]),
            ],
        }
    }

    /// The kernel arguments of the next system.
    pub fn arguments(self, cmdline: &str) -> String {
        let mut args: Vec<&str> = cmdline.split_whitespace().filter(|a| !NVIDIA_ARGS.contains(a)).collect();
        if self == Wish::Nvidia {
            args.extend(NVIDIA_ARGS);
        }
        args.join(" ")
    }
}

pub fn nvidia_installed(names: &str) -> bool {
    names.lines().any(|n| n.starts_with("akmod-nvidia") || n.starts_with("kmod-nvidia"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_come_and_go() {
        let before = "root=UUID=a ro quiet";
        let with = Wish::Nvidia.arguments(before);
        assert!(with.ends_with("modprobe.blacklist=nouveau,nova_core"));
        assert_eq!(Wish::Nvidia.arguments(&with), with);
        assert_eq!(Wish::Nouveau.arguments(&with), before);
    }

    #[test]
    fn names_round_trip() {
        for w in [Wish::Nvidia, Wish::Nouveau] {
            assert_eq!(Wish::parse(w.name()).unwrap(), w);
        }
        assert!(Wish::parse("--x").is_err());
    }

    #[test]
    fn a_computer_without_the_card_is_refused() {
        assert!(Wish::Nvidia.check(&[]).is_err());
    }
}
