//! Which devices this computer has, which driver serves them, and whether
//! another kernel can serve them too. Everything is read from sysfs and from
//! the kernels' own module tables; nothing is probed.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

const SYS: &str = "/sys";
const NAMES: &str = "/usr/share/hwdata";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Graphics,
    Wifi,
    Ethernet,
    Bluetooth,
    Sound,
    Storage,
    Usb,
    Camera,
    Printer,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Graphics => "Ekran kartı",
            Kind::Wifi => "Wi-Fi",
            Kind::Ethernet => "Ethernet",
            Kind::Bluetooth => "Bluetooth",
            Kind::Sound => "Ses",
            Kind::Storage => "Disk denetleyicisi",
            Kind::Usb => "USB denetleyicisi",
            Kind::Camera => "Kamera",
            Kind::Printer => "Yazıcı",
        }
    }

    /// Without these a person is stuck, so an update that loses one is no update.
    pub fn vital(self) -> bool {
        matches!(self, Kind::Graphics | Kind::Wifi | Kind::Ethernet | Kind::Storage)
    }

    /// CUPS talks to printers without a kernel driver.
    fn needs_driver(self) -> bool {
        self != Kind::Printer
    }

    fn of_pci(class: u32) -> Option<Kind> {
        Some(match class >> 8 {
            0x0300 | 0x0302 | 0x0380 => Kind::Graphics,
            0x0280 => Kind::Wifi,
            0x0200 => Kind::Ethernet,
            0x0401 | 0x0403 | 0x0480 => Kind::Sound,
            c if c >> 8 == 0x01 => Kind::Storage,
            0x0c03 => Kind::Usb,
            0x0d11 => Kind::Bluetooth,
            _ => return None,
        })
    }

    fn of_usb(class: &str, subclass: &str, protocol: &str) -> Option<Kind> {
        Some(match (class, subclass, protocol) {
            ("e0", "01", "01") => Kind::Bluetooth,
            ("01", ..) => Kind::Sound,
            ("0e", ..) => Kind::Camera,
            ("07", ..) => Kind::Printer,
            ("02", "06" | "0d", _) => Kind::Ethernet,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    /// Folder below `/sys/bus`.
    pub path: String,
    pub kind: Kind,
    pub name: String,
    pub driver: Option<String>,
    pub modalias: String,
}

impl Device {
    pub fn missing_driver(&self) -> bool {
        self.driver.is_none() && self.kind.needs_driver()
    }

    pub fn is_nvidia_card(&self) -> bool {
        self.kind == Kind::Graphics && self.modalias.starts_with("pci:v000010DE")
    }

    fn pci_id(&self) -> Option<u32> {
        u32::from_str_radix(self.modalias.split_once('d')?.1.get(..8)?, 16).ok()
    }

    /// The current NVIDIA driver begins with the Turing cards (GTX 16, RTX 20).
    pub fn current_nvidia_driver_fits(&self) -> bool {
        self.is_nvidia_card() && self.pci_id().is_some_and(|id| id >= 0x1e00)
    }
}

pub fn scan() -> Vec<Device> {
    scan_in(Path::new(SYS), Path::new(NAMES))
}

fn scan_in(sys: &Path, names: &Path) -> Vec<Device> {
    let read = |p: PathBuf| fs::read_to_string(p).unwrap_or_default().trim().to_string();
    let driver = |p: &Path| {
        fs::read_link(p.join("driver")).ok().and_then(|d| Some(d.file_name()?.to_string_lossy().into_owned()))
    };
    let mut out = Vec::new();
    let table = |f: &str| String::from_utf8_lossy(&fs::read(names.join(f)).unwrap_or_default()).into_owned();
    let (pci_names, usb_names) = (table("pci.ids"), table("usb.ids"));
    for at in folders(&sys.join("bus/pci/devices")) {
        let class = u32::from_str_radix(read(at.join("class")).trim_start_matches("0x"), 16).unwrap_or(0);
        let Some(kind) = Kind::of_pci(class) else { continue };
        let id = |f: &str| read(at.join(f)).trim_start_matches("0x").to_string();
        out.push(Device {
            path: relative(sys, &at),
            kind,
            name: listed_name(&pci_names, &id("vendor"), &id("device")),
            driver: driver(&at),
            modalias: read(at.join("modalias")),
        });
    }
    let usb_name = |parent: &Path| {
        let (maker, product) = (read(parent.join("manufacturer")), read(parent.join("product")));
        let name = match product.is_empty() {
            true => listed_name(&usb_names, &read(parent.join("idVendor")), &read(parent.join("idProduct"))),
            false if product.starts_with(&maker) => product,
            false => format!("{maker} {product}"),
        };
        clean(name.trim())
    };
    // One USB device has several interfaces; it is listed once for each use.
    let mut usb: BTreeMap<(PathBuf, Kind), Device> = BTreeMap::new();
    for at in folders(&sys.join("bus/usb/devices")) {
        let file = at.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let Some((parent, _)) = file.split_once(':') else { continue };
        let field = |f: &str| read(at.join(f));
        let kind = Kind::of_usb(&field("bInterfaceClass"), &field("bInterfaceSubClass"), &field("bInterfaceProtocol"));
        let Some(kind) = kind else { continue };
        let parent = sys.join("bus/usb/devices").join(parent);
        let found = Device {
            path: relative(sys, &at),
            kind,
            name: usb_name(&parent),
            driver: driver(&at),
            modalias: field("modalias"),
        };
        let known = usb.entry((parent, kind)).or_insert_with(|| found.clone());
        if known.driver.is_none() && found.driver.is_some() {
            *known = found;
        }
    }
    // Most USB network adapters have a class of their maker; the network says
    // what they are.
    for net in folders(&sys.join("class/net")) {
        let Ok(at) = fs::canonicalize(net.join("device")) else { continue };
        let file = at.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let Some((parent, _)) = file.split_once(':') else { continue };
        let kind = if net.join("phy80211").exists() { Kind::Wifi } else { Kind::Ethernet };
        let listed = sys.join("bus/usb/devices");
        let parent = listed.join(parent);
        if !parent.is_dir() || usb.contains_key(&(parent.clone(), kind)) {
            continue;
        }
        let found = Device {
            path: relative(sys, &listed.join(&file)),
            kind,
            name: usb_name(&parent),
            driver: driver(&at),
            modalias: read(at.join("modalias")),
        };
        usb.insert((parent, kind), found);
    }
    out.extend(usb.into_values());
    out.sort_by(|a, b| (a.kind, &a.path).cmp(&(b.kind, &b.path)));
    out
}

/// A device names itself. It must not write over lines of a terminal.
fn clean(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(80).collect()
}

fn folders(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> =
        fs::read_dir(dir).map(|d| d.filter_map(|e| Some(e.ok()?.path())).collect()).unwrap_or_default();
    all.sort();
    all
}

fn relative(sys: &Path, at: &Path) -> String {
    at.strip_prefix(sys.join("bus")).unwrap_or(at).to_string_lossy().into_owned()
}

/// Looks a device up in `pci.ids` or `usb.ids`.
fn listed_name(ids: &str, vendor: &str, device: &str) -> String {
    let mut lines = ids.lines().skip_while(|l| !l.strip_prefix(vendor).is_some_and(|r| r.starts_with("  ")));
    let Some(maker) = lines.next().map(|l| l[vendor.len()..].trim()) else {
        return format!("Bilinmeyen aygıt {vendor}:{device}");
    };
    // The long company names say nothing more than their first part.
    let maker = maker.split_once(" [").map_or(maker, |(_, short)| short.trim_end_matches(']'));
    let maker = maker.trim_end_matches(" Corporation").trim_end_matches(" Co., Ltd.").trim_end_matches(" Co Ltd");
    let model = lines
        .take_while(|l| l.starts_with(['\t', '#']))
        .find_map(|l| l.strip_prefix('\t')?.strip_prefix(device)?.strip_prefix("  "));
    match model {
        Some(m) => format!("{maker} {}", m.trim()),
        None => format!("{maker} {device}"),
    }
}

/// The devices a kernel's modules, loadable and built in, say they serve.
pub struct Aliases(Vec<String>);

impl Aliases {
    /// `modules` is `/usr/lib/modules/<release>`, in any root.
    pub fn read(modules: &Path) -> Result<Aliases> {
        let table = modules.join("modules.alias");
        let text = fs::read_to_string(&table).with_context(|| table.display().to_string())?;
        let mut all: Vec<String> = text
            .lines()
            .filter_map(|l| l.strip_prefix("alias ")?.rsplit_once(' '))
            .map(|(pattern, _)| pattern.to_string())
            .collect();
        let builtin = fs::read(modules.join("modules.builtin.modinfo")).unwrap_or_default();
        all.extend(
            builtin
                .split(|b| *b == 0)
                .filter_map(|f| std::str::from_utf8(f).ok()?.split_once(".alias="))
                .map(|(_, pattern)| pattern.to_string()),
        );
        all.retain(|p| p.starts_with("pci:") || p.starts_with("usb:"));
        Ok(Aliases(all))
    }

    pub fn serve(&self, modalias: &str) -> bool {
        self.0.iter().any(|p| matches(p.as_bytes(), modalias.as_bytes()))
    }
}

/// Shell patterns as depmod writes them: `*`, `?` and `[a-z]`.
fn matches(pattern: &[u8], text: &[u8]) -> bool {
    match pattern {
        [] => text.is_empty(),
        [b'*', rest @ ..] => (0..=text.len()).any(|i| matches(rest, &text[i..])),
        [b'?', rest @ ..] => !text.is_empty() && matches(rest, &text[1..]),
        [b'[', rest @ ..] => {
            let Some(end) = rest.iter().position(|b| *b == b']') else { return false };
            let Some((first, tail)) = text.split_first() else { return false };
            let set = &rest[..end];
            let mut i = 0;
            let mut hit = false;
            while i < set.len() {
                if i + 2 < set.len() && set[i + 1] == b'-' {
                    hit |= (set[i]..=set[i + 2]).contains(first);
                    i += 3;
                } else {
                    hit |= set[i] == *first;
                    i += 1;
                }
            }
            hit && matches(&rest[end + 1..], tail)
        }
        [c, rest @ ..] => text.first() == Some(c) && matches(rest, &text[1..]),
    }
}

/// Devices that work now and that the new kernel has no driver for.
/// What the running kernel's tables do not know either proves nothing.
pub fn lost<'a>(devices: &'a [Device], old: &Aliases, new: &Aliases) -> Vec<&'a Device> {
    devices
        .iter()
        .filter(|d| d.driver.is_some() && old.serve(&d.modalias) && !new.serve(&d.modalias))
        .collect()
}

/// Devices that are still there but lost their driver since `before`.
pub fn dropped(before: &[Device], now: &[Device]) -> Vec<Device> {
    before
        .iter()
        .filter(|b| b.driver.is_some())
        .filter_map(|b| now.iter().find(|n| n.path == b.path && n.modalias == b.modalias && n.driver.is_none()))
        .cloned()
        .collect()
}

pub fn names(devices: &[&Device]) -> String {
    devices.iter().map(|d| format!("{} ({})", d.name, d.kind.label())).collect::<Vec<_>>().join(", ")
}

/// What cannot be read from a module table: sleep, screens and printers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Surroundings {
    /// How the computer sleeps, if it can.
    pub sleep: Option<String>,
    pub slept: u32,
    pub sleep_failed: u32,
    pub sleep_culprit: Option<String>,
    /// Connected screens by the name of their socket.
    pub screens: Vec<String>,
    /// Printers known to CUPS.
    pub printers: Vec<String>,
}

/// How the computer sleeps, if it can.
fn sleep(sys: &Path) -> Option<String> {
    let kind = fs::read_to_string(sys.join("power/mem_sleep")).ok()?;
    let chosen = kind.split('[').nth(1)?.split(']').next()?;
    Some(if chosen == "deep" { "derin uyku (S3)" } else { "hafif uyku (s2idle)" }.to_string())
}

/// Connected screens by the name of their socket.
fn screens(sys: &Path) -> Vec<String> {
    folders(&sys.join("class/drm"))
        .into_iter()
        .filter(|c| fs::read_to_string(c.join("status")).is_ok_and(|s| s.trim() == "connected"))
        .filter_map(|c| Some(c.file_name()?.to_str()?.split_once('-')?.1.to_string()))
        .collect()
}

/// What works besides the vital devices, to compare before and after an update.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    pub devices: Vec<Device>,
    pub sleep: Option<String>,
    pub screens: usize,
}

impl Seen {
    pub fn with(devices: Vec<Device>) -> Seen {
        let sys = Path::new(SYS);
        Seen { devices, sleep: sleep(sys), screens: screens(sys).len() }
    }

    /// What was there `before` and is not now, one sentence each.
    pub fn missing_from(&self, before: &Seen) -> Vec<String> {
        let mut out = Vec::new();
        let gone = dropped(&before.devices, &self.devices);
        if !gone.is_empty() {
            out.push(format!("Güncellemeden sonra sürücüsüz kaldı: {}", names(&gone.iter().collect::<Vec<_>>())));
        }
        match (&before.sleep, &self.sleep) {
            (Some(old), None) => out.push(format!("Güncellemeden önce {old} vardı, bu kernel uyuyamıyor")),
            (Some(old), Some(new)) if old != new => out.push(format!("Uyku kipi değişti: {old} yerine {new}")),
            _ => {}
        }
        if self.screens < before.screens {
            out.push(format!(
                "Hazırlanırken {} ekran bağlıydı, şimdi {}. Ekranı siz çıkarmadıysanız önceki sisteme dönebilirsiniz",
                before.screens, self.screens
            ));
        }
        out
    }
}

pub fn surroundings() -> Surroundings {
    let sys = Path::new(SYS);
    let read = |p: &str| fs::read_to_string(sys.join(p)).unwrap_or_default().trim().to_string();
    let number = |p: &str| read(p).parse().unwrap_or(0);
    let printers = crate::system::run("lpstat", &["-e"]).unwrap_or_default();
    Surroundings {
        sleep: sleep(sys),
        slept: number("power/suspend_stats/success"),
        sleep_failed: number("power/suspend_stats/fail"),
        sleep_culprit: Some(read("power/suspend_stats/last_failed_dev")).filter(|d| !d.is_empty()),
        screens: screens(sys),
        printers: printers.lines().map(clean).filter(|l| !l.is_empty()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    const WIFI: &str = "pci:v00008086d000006F0sv00008086sd00000034bc02sc80i00";
    const CARD: &str = "pci:v000010DEd00002520sv00001D05sd00001100bc03sc00i00";

    fn device(kind: Kind, modalias: &str, driver: Option<&str>) -> Device {
        Device { path: modalias.into(), kind, name: "x".into(), driver: driver.map(Into::into), modalias: modalias.into() }
    }

    #[test]
    fn patterns_match_like_modprobe() {
        let m = |p: &str, t: &str| matches(p.as_bytes(), t.as_bytes());
        assert!(m("pci:v00008086d000006F0sv*sd*bc*sc*i*", WIFI));
        assert!(!m("pci:v00008086d000006F1sv*sd*bc*sc*i*", WIFI));
        assert!(m("usb:v*p*d[0-4]*dc*", "usb:v1p2d3dcE0"));
        assert!(!m("usb:v*p*d[0-2]*dc*", "usb:v1p2d3dcE0"));
        assert!(m("a?c", "abc") && !m("a?c", "ac") && !m("a[b", "ab") && m("*", ""));
    }

    #[test]
    fn a_kernel_without_the_driver_is_noticed() {
        let devices = [device(Kind::Wifi, WIFI, Some("iwlwifi")), device(Kind::Graphics, CARD, Some("nvidia"))];
        let old = Aliases(vec!["pci:v00008086d000006F0sv*sd*bc*sc*i*".into()]);
        let new = Aliases(vec!["pci:v00008086d00000001sv*sd*bc*sc*i*".into()]);
        // The card is unknown to both tables, so nothing is claimed about it.
        assert_eq!(lost(&devices, &old, &new), [&devices[0]]);
        assert!(lost(&devices, &old, &old).is_empty());
    }

    #[test]
    fn only_a_present_device_can_drop_its_driver() {
        let before = [device(Kind::Wifi, WIFI, Some("iwlwifi")), device(Kind::Graphics, CARD, Some("nvidia"))];
        let now = [device(Kind::Wifi, WIFI, None)];
        assert_eq!(dropped(&before, &now), now);
        assert!(dropped(&before, &before).is_empty());
    }

    #[test]
    fn nvidia_generations() {
        let d = |id: &str| device(Kind::Graphics, &format!("pci:v000010DEd0000{id}sv0sd0"), None);
        assert!(d("2520").current_nvidia_driver_fits());
        assert!(d("1E04").current_nvidia_driver_fits());
        assert!(!d("1C03").current_nvidia_driver_fits());
        assert!(!device(Kind::Wifi, WIFI, None).current_nvidia_driver_fits());
    }

    #[test]
    fn reads_a_computer() {
        let dir = tempfile::tempdir().unwrap();
        let sys = dir.path();
        let put = |at: &str, files: &[(&str, &str)]| {
            fs::create_dir_all(sys.join(at)).unwrap();
            for (name, text) in files {
                fs::write(sys.join(at).join(name), format!("{text}\n")).unwrap();
            }
        };
        put("bus/pci/devices/0000:01:00.0", &[("class", "0x030000"), ("vendor", "0x10de"), ("device", "0x2520"), ("modalias", CARD)]);
        put("bus/pci/devices/0000:00:1f.0", &[("class", "0x060100"), ("vendor", "0x8086"), ("device", "0x0001"), ("modalias", "pci:x")]);
        symlink("../../drivers/nvidia", sys.join("bus/pci/devices/0000:01:00.0/driver")).unwrap();
        put("bus/usb/devices/1-1", &[("manufacturer", "Intel"), ("product", "Blue\u{1b}[2Jtooth")]);
        for i in ["1-1:1.0", "1-1:1.1"] {
            put(&format!("bus/usb/devices/{i}"), &[("bInterfaceClass", "e0"), ("bInterfaceSubClass", "01"), ("bInterfaceProtocol", "01"), ("modalias", "usb:x")]);
        }
        fs::write(sys.join("pci.ids"), "10de  NVIDIA Corporation\n\t1234  Old\n\t2520  GA106M [GeForce RTX 3060 Mobile / Max-Q]\n8086  Intel Corporation\n").unwrap();
        let found = scan_in(sys, sys);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "NVIDIA GA106M [GeForce RTX 3060 Mobile / Max-Q]");
        assert_eq!(found[0].driver.as_deref(), Some("nvidia"));
        assert_eq!((found[1].kind, found[1].name.as_str()), (Kind::Bluetooth, "Intel Blue[2Jtooth"));
        assert!(found[1].missing_driver());

        // An adapter whose class says nothing: the network knows it.
        put("devices/usb1/1-2/1-2:1.0/net/wlan0/phy80211", &[]);
        put("devices/usb1/1-2/1-2:1.0", &[("modalias", "usb:v0BDApC821")]);
        put("bus/usb/devices/1-2", &[("manufacturer", "Realtek"), ("product", "802.11ac NIC")]);
        symlink("../../../rtw88", sys.join("devices/usb1/1-2/1-2:1.0/driver")).unwrap();
        fs::create_dir_all(sys.join("class/net")).unwrap();
        symlink("../../../1-2:1.0", sys.join("devices/usb1/1-2/1-2:1.0/net/wlan0/device")).unwrap();
        symlink("../../devices/usb1/1-2/1-2:1.0/net/wlan0", sys.join("class/net/wlan0")).unwrap();
        let found = scan_in(sys, sys);
        assert_eq!((found.len(), found[1].kind, found[1].name.as_str()), (3, Kind::Wifi, "Realtek 802.11ac NIC"));
        assert_eq!((found[1].driver.as_deref(), found[1].modalias.as_str()), (Some("rtw88"), "usb:v0BDApC821"));
    }

    #[test]
    fn unknown_ids_have_a_name_too() {
        assert_eq!(listed_name("", "abcd", "0001"), "Bilinmeyen aygıt abcd:0001");
        assert_eq!(listed_name("1022  Advanced Micro Devices, Inc. [AMD]\n", "1022", "0001"), "AMD 0001");
    }

    #[test]
    fn what_an_update_takes_away_is_told() {
        let sound = |driver| Device { path: "pci/a".into(), ..device(Kind::Sound, "pci:x", driver) };
        let seen = |driver, sleep: Option<&str>, screens| Seen { devices: vec![sound(driver)], sleep: sleep.map(String::from), screens };
        let before = seen(Some("snd"), Some("derin uyku (S3)"), 2);
        assert!(before.missing_from(&before).is_empty());
        // Nothing was written down by an older version, and more is no loss.
        assert!(before.missing_from(&Seen::default()).is_empty());
        let after = seen(None, None, 1).missing_from(&before);
        assert_eq!(after.len(), 3, "{after:?}");
    }
}
