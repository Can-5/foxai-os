//! How well this computer is protected, from what the system itself says. The
//! fixes only ever make it stricter.

use std::fs;
use std::path::Path;

use anyhow::{Result, bail};
use serde_json::Value;

use crate::check::Available;
use crate::policy::{Mode, Policy};
use crate::secureboot;
use crate::state::write_atomic;
use crate::system::{now, require_root, run, succeeds};

const DAY: u64 = 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Bad,
    /// Worth knowing, may well be wanted.
    Note,
    /// Could not be found out. Never shown as good.
    Unknown,
    Good,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fix {
    Firewall,
    Zone,
    Selinux,
    Ssh,
}

impl Fix {
    pub const ALL: [(Fix, &str, &str); 4] = [
        (Fix::Firewall, "duvar", "Güvenlik duvarını aç"),
        (Fix::Zone, "portlar", "Portları kapat"),
        (Fix::Selinux, "selinux", "SELinux'u zorlayıcı yap"),
        (Fix::Ssh, "ssh", "Uzaktan girişi kapat"),
    ];

    pub fn parse(name: &str) -> Result<Fix> {
        match Fix::ALL.iter().find(|(_, n, _)| *n == name) {
            Some((fix, ..)) => Ok(*fix),
            None => bail!("'{name}' diye bir düzeltme yok (duvar, portlar, selinux, ssh)"),
        }
    }

    pub fn name(self) -> &'static str {
        Fix::ALL.iter().find(|(f, ..)| *f == self).map_or("", |(_, n, _)| n)
    }

    pub fn label(self) -> &'static str {
        Fix::ALL.iter().find(|(f, ..)| *f == self).map_or("", |(.., l)| l)
    }

    /// Does it and looks whether it took effect.
    pub fn apply(self) -> Result<&'static str> {
        require_root()?;
        match self {
            Fix::Firewall => {
                run("systemctl", &["enable", "--now", "firewalld.service"])?;
                if !active("firewalld.service") {
                    bail!("Güvenlik duvarı başlamadı");
                }
                Ok("Güvenlik duvarı açık")
            }
            Fix::Zone => {
                run("firewall-cmd", &["--set-default-zone=public"])?;
                match open_zones() {
                    Some(open) if open.is_empty() => {}
                    // Somebody tied a network to it on purpose.
                    Some(open) => bail!("Bir ağ bağlantısı hâlâ \"{}\" kuralını kullanıyor. Bağlantının ayarlarından değiştirin", open.join(", ")),
                    None => bail!("Kurallar okunamadı"),
                }
                Ok("Dışarıya yalnızca izin verilen servisler açık")
            }
            Fix::Selinux => {
                if !Path::new("/sys/fs/selinux/enforce").exists() {
                    bail!("SELinux kernel satırında kapatılmış, buradan açılamaz");
                }
                let path = Path::new("/etc/selinux/config");
                write_atomic(path, enforcing(&fs::read_to_string(path)?).as_bytes())?;
                run("restorecon", &["/etc/selinux/config"])?;
                run("setenforce", &["1"])?;
                Ok("SELinux zorlayıcı")
            }
            Fix::Ssh => {
                // The socket would start the service again.
                for unit in ["sshd.socket", "sshd.service"] {
                    if active(unit) || enabled(unit) {
                        run("systemctl", &["disable", "--now", unit])?;
                    }
                }
                if active("sshd.service") {
                    bail!("Uzaktan giriş kapatılamadı");
                }
                Ok("Uzaktan giriş kapalı")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub title: &'static str,
    pub level: Level,
    pub text: String,
    pub fix: Option<Fix>,
}

fn finding(title: &'static str, level: Level, text: impl Into<String>, fix: Option<Fix>) -> Finding {
    Finding { title, level, text: text.into(), fix }
}

/// Needs no rights. The worst comes first.
pub fn inspect(available: &Available, policy: &Policy) -> Vec<Finding> {
    let mut all = vec![
        updates(available, policy),
        firewall(),
        selinux(fs::read_to_string("/sys/fs/selinux/enforce").ok().as_deref()),
        secure_boot(),
        encryption(),
        remote_login(),
    ];
    all.sort_by_key(|f| f.level);
    all
}

fn updates(a: &Available, policy: &Policy) -> Finding {
    const T: &str = "Güvenlik güncellemeleri";
    let waiting = a.security();
    if waiting > 0 {
        return finding(T, Level::Bad, format!("{waiting} paket için güvenlik güncellemesi bekliyor. FoxAI Hello ile hazırlayın."), None);
    }
    if a.checked == 0 {
        return finding(T, Level::Unknown, "Depolar henüz denetlenmedi. FoxAI Hello ile denetleyin.", None);
    }
    let days = now().saturating_sub(a.checked) / DAY;
    if policy.mode == Mode::Off || policy.paused() {
        return finding(T, Level::Note, "Otomatik denetim kapalı ya da duraklatılmış. Yeni açıklar size bildirilmez.", None);
    }
    if days > 7 {
        return finding(T, Level::Note, format!("Son denetimin üzerinden {days} gün geçti."), None);
    }
    finding(T, Level::Good, "Bekleyen güvenlik güncellemesi yok.", None)
}

fn firewall() -> Finding {
    const T: &str = "Güvenlik duvarı";
    if !active("firewalld.service") {
        return finding(T, Level::Bad, "Kapalı. Ağdaki herkes bu bilgisayardaki açık servislere ulaşabilir.", Some(Fix::Firewall));
    }
    match open_zones() {
        None => finding(T, Level::Unknown, "Açık, ama kuralları okunamadı.", None),
        Some(open) if open.is_empty() => {
            finding(T, Level::Good, "Açık. Yalnızca izin verilen servislere ulaşılabilir.", None)
        }
        Some(open) => finding(T, Level::Note,
            format!("Açık, ama \"{}\" kuralı portların çoğunu ya da tümünü ağa açıyor. Kapatırsanız yerel ağ oyunları ve KDE Connect için izin vermeniz gerekir.", open.join(", ")),
            Some(Fix::Zone)),
    }
}

/// The default zone and those in use that let nearly everything in. `None`
/// when one of them cannot be read.
fn open_zones() -> Option<Vec<String>> {
    let ask = |interface: &str, rest: &[&str]| -> Option<Value> {
        let interface = format!("org.fedoraproject.FirewallD1{interface}");
        let mut args = vec!["--json=short", "call", "org.fedoraproject.FirewallD1", "/org/fedoraproject/FirewallD1", &interface];
        args.extend(rest);
        let mut reply: Value = serde_json::from_str(&run("busctl", &args).ok()?).ok()?;
        Some(reply["data"][0].take())
    };
    let mut zones = vec![ask("", &["getDefaultZone"])?.as_str()?.to_string()];
    zones.extend(ask(".zone", &["getActiveZones"])?.as_object()?.keys().cloned());
    zones.sort();
    zones.dedup();
    let mut open = Vec::new();
    for zone in zones {
        if lets_all_in(&ask(".zone", &["getZoneSettings2", "s", "--", &zone])?)? {
            open.push(zone);
        }
    }
    Some(open)
}

fn lets_all_in(settings: &Value) -> Option<bool> {
    if settings["target"]["data"].as_str()? == "ACCEPT" {
        return Some(true);
    }
    // Zones without open ports leave the field out.
    let ports = settings["ports"]["data"].as_array().cloned().unwrap_or_default();
    Some(ports.iter().filter_map(|p| p[0].as_str()).any(wide))
}

/// More than a tenth of all ports in one range.
fn wide(ports: &str) -> bool {
    let range = ports.split_once('-');
    let range = range.and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)));
    range.is_some_and(|(a, b)| b.saturating_sub(a) > 6500)
}

fn selinux(enforce: Option<&str>) -> Finding {
    const T: &str = "SELinux";
    match enforce.map(str::trim) {
        Some("1") => finding(T, Level::Good, "Zorlayıcı. Servisler kendi alanlarının dışına çıkamaz.", None),
        Some(_) => finding(T, Level::Bad, "Yalnızca uyarıyor, hiçbir şeyi engellemiyor.", Some(Fix::Selinux)),
        None => finding(T, Level::Bad, "Kapalı. Açmak için kernel satırındaki selinux=0 kaldırılmalı.", None),
    }
}

fn enforcing(config: &str) -> String {
    let mut done = false;
    let mut out: Vec<&str> = Vec::new();
    for line in config.lines() {
        if line.trim_start().starts_with("SELINUX=") {
            if !done {
                out.push("SELINUX=enforcing");
            }
            done = true;
        } else {
            out.push(line);
        }
    }
    if !done {
        out.push("SELINUX=enforcing");
    }
    out.join("\n") + "\n"
}

fn secure_boot() -> Finding {
    const T: &str = "Secure Boot";
    if !Path::new("/sys/firmware/efi").exists() {
        return finding(T, Level::Note, "Bu bilgisayar UEFI ile açılmamış, Secure Boot kullanılamaz.", None);
    }
    if secureboot::enabled() {
        finding(T, Level::Good, "Açık. Yalnızca imzalı kernel başlatılır.", None)
    } else {
        finding(T, Level::Note, "Kapalı. UEFI ayarlarından açabilirsiniz. NVIDIA sürücüsü kullanıyorsanız önce FoxAI Driver'da imza anahtarını tanıtın.", None)
    }
}

fn encryption() -> Finding {
    const T: &str = "Disk şifreleme";
    let device = run("findmnt", &["-n", "-o", "SOURCE", "--mountpoint", "/"]).unwrap_or_default();
    let device = device.trim().split('[').next().unwrap_or_default().to_string();
    match run("lsblk", &["-s", "-n", "-r", "-o", "TYPE", "--", &device]) {
        Ok(types) if types.lines().any(|t| t.trim() == "crypt") => {
            finding(T, Level::Good, "Sistem diski şifreli.", None)
        }
        Ok(types) if !types.trim().is_empty() => finding(T, Level::Note,
            "Sistem diski şifreli değil. Bilgisayar çalınırsa dosyalar okunabilir. Şifreleme yalnızca kurulumda seçilebilir.", None),
        _ => finding(T, Level::Unknown, "Diskin yapısı okunamadı.", None),
    }
}

fn remote_login() -> Finding {
    const T: &str = "Uzaktan giriş (SSH)";
    if ["sshd.service", "sshd.socket"].iter().any(|u| active(u)) {
        finding(T, Level::Note, "Açık. Parolanızı bilen biri ağdan oturum açabilir.", Some(Fix::Ssh))
    } else {
        finding(T, Level::Good, "Kapalı.", None)
    }
}

fn active(unit: &str) -> bool {
    succeeds("systemctl", &["is-active", "--quiet", unit])
}

fn enabled(unit: &str) -> bool {
    succeeds("systemctl", &["is-enabled", "--quiet", unit])
}

/// A program that waits for calls from the network.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Listener {
    pub port: u16,
    pub protocol: String,
    /// Known only for programs of the same user.
    pub program: Option<String>,
}

pub fn listeners() -> Result<Vec<Listener>> {
    let mut all = parse_listeners(&run("ss", &["-Hltunp"])?);
    all.sort();
    all.dedup();
    Ok(all)
}

fn parse_listeners(text: &str) -> Vec<Listener> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let (address, port) = f.get(4)?.rsplit_once(':')?;
            let address = address.trim_matches(['[', ']']);
            let address = address.split('%').next()?;
            if address.starts_with("127.") || address == "::1" || address.starts_with("::ffff:127.") {
                return None;
            }
            let program = l.split_once("((\"").and_then(|(_, r)| r.split_once('"')).map(|(p, _)| p.to_string());
            Some(Listener { port: port.parse().ok()?, protocol: f.first()?.to_uppercase(), program })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selinux_line_is_replaced_once() {
        let text = "# SELINUX= can take\nSELINUX=permissive\nSELINUXTYPE=targeted\nSELINUX=disabled\n";
        assert_eq!(enforcing(text), "# SELINUX= can take\nSELINUX=enforcing\nSELINUXTYPE=targeted\n");
        assert_eq!(enforcing(""), "SELINUX=enforcing\n");
    }

    #[test]
    fn unknown_is_never_good() {
        assert_eq!(updates(&Available::default(), &Policy::default()).level, Level::Unknown);
        assert_eq!(selinux(None).level, Level::Bad);
        assert_eq!(selinux(Some("0\n")).fix, Some(Fix::Selinux));
    }

    #[test]
    fn wide_ranges() {
        assert!(wide("1025-65535"));
        assert!(!wide("1714-1764") && !wide("22") && !wide("x-y"));
        let zone = |text: &str| lets_all_in(&serde_json::from_str(text).unwrap());
        assert_eq!(zone(r#"{"target":{"data":"ACCEPT"}}"#), Some(true));
        assert_eq!(zone(r#"{"target":{"data":"default"},"ports":{"data":[["22","tcp"],["1025-65535","udp"]]}}"#), Some(true));
        assert_eq!(zone(r#"{"target":{"data":"default"}}"#), Some(false));
        assert_eq!(zone("{}"), None);
    }

    #[test]
    fn only_the_network_side_is_listed() {
        let text = "udp UNCONN 0 0 0.0.0.0:5353 0.0.0.0:* \n\
                    tcp LISTEN 0 128 127.0.0.1:631 0.0.0.0:*\n\
                    udp UNCONN 0 0 127.0.0.53%lo:53 0.0.0.0:*\n\
                    tcp LISTEN 0 5 [::]:1716 [::]:* users:((\"kdeconnectd\",pid=1,fd=2))\n\
                    tcp LISTEN 0 5 [::1]:631 [::]:*\n";
        let found = parse_listeners(text);
        assert_eq!(found.iter().map(|l| l.port).collect::<Vec<_>>(), [5353, 1716]);
        assert_eq!(found[1].program.as_deref(), Some("kdeconnectd"));
    }

    #[test]
    fn fixes_round_trip() {
        for (fix, name, _) in Fix::ALL {
            assert_eq!(Fix::parse(name).unwrap(), fix);
            assert_eq!(fix.name(), name);
        }
        assert!(Fix::parse("--all").is_err());
    }
}
