//! How long the last start took and what it waited for, from systemd's clock.

use anyhow::{Context, Result};

use crate::system::run;

/// One service and the seconds it needed. Services start side by side, so
/// these do not add up to the whole.
#[derive(Debug, Clone, PartialEq)]
pub struct Slow {
    pub name: String,
    pub seconds: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Startup {
    /// Name of the part and its seconds, in order.
    pub parts: Vec<(&'static str, f64)>,
    /// The slowest first.
    pub slow: Vec<Slow>,
}

impl Startup {
    pub fn read() -> Result<Startup> {
        let times = run("systemctl", &["show", "--property=FirmwareTimestampMonotonic,LoaderTimestampMonotonic,InitRDTimestampMonotonic,UserspaceTimestampMonotonic,FinishTimestampMonotonic"])?;
        let parts = parts(&times).context("Sistem henüz açılmayı bitirmedi")?;
        Ok(Startup { parts, slow: blame(&run("systemd-analyze", &["blame", "--no-pager"])?) })
    }

    pub fn total(&self) -> f64 {
        self.parts.iter().map(|p| p.1).sum()
    }

    /// Worth a look: more than what a normal start needs.
    pub fn worth_a_look(&self) -> impl Iterator<Item = &Slow> {
        self.slow.iter().filter(|s| s.seconds >= 1.0)
    }
}

/// 12,3 sn or 1 dk 5 sn
pub fn seconds(s: f64) -> String {
    if s < 59.95 {
        return format!("{s:.1} sn").replace('.', ",");
    }
    let all = s.round() as u64;
    format!("{} dk {} sn", all / 60, all % 60)
}

/// Firmware and loader count backwards from the kernel's start, which is 0.
/// None while the start is not finished. Virtual machines and BIOS computers
/// do not tell the first two.
fn parts(text: &str) -> Option<Vec<(&'static str, f64)>> {
    let of = |key: &str| -> f64 {
        let value = text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix("TimestampMonotonic="));
        value.and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0) as f64 / 1e6
    };
    let (firmware, loader, initrd, user, finish) = (of("Firmware"), of("Loader"), of("InitRD"), of("Userspace"), of("Finish"));
    if finish <= 0.0 || user <= 0.0 || finish < user {
        return None;
    }
    let kernel = if initrd > 0.0 && initrd <= user { initrd } else { user };
    let all = [
        ("Aygıt yazılımı", firmware - loader),
        ("Önyükleyici", loader),
        ("Kernel", kernel),
        ("İlk disk sistemi", user - kernel),
        ("Servisler", finish - user),
    ];
    Some(all.into_iter().filter(|p| p.1 > 0.0).collect())
}

/// Lines such as "1min 2.345s name.service".
fn blame(text: &str) -> Vec<Slow> {
    let line = |l: &str| -> Option<Slow> {
        let (time, name) = l.trim().rsplit_once(' ')?;
        // Devices only wait for others, and a timer's job is no part of the start.
        let name = name.strip_suffix(".service")?;
        let mut seconds = 0.0;
        for piece in time.split_whitespace() {
            let at = piece.find(|c: char| c.is_ascii_alphabetic())?;
            let factor = match &piece[at..] {
                "h" => 3600.0,
                "min" => 60.0,
                "s" => 1.0,
                "ms" => 1e-3,
                "us" => 1e-6,
                _ => return None,
            };
            seconds += piece[..at].parse::<f64>().ok()? * factor;
        }
        Some(Slow { name: name.replace("\\x2d", "-"), seconds })
    };
    let mut all: Vec<Slow> = text.lines().filter_map(line).collect();
    all.sort_by(|a, b| b.seconds.total_cmp(&a.seconds));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_of_a_start() {
        let text = "FirmwareTimestampMonotonic=9000000\nLoaderTimestampMonotonic=3000000\nInitRDTimestampMonotonic=1000000\nUserspaceTimestampMonotonic=3500000\nFinishTimestampMonotonic=10000000\n";
        let all = Startup { parts: parts(text).unwrap(), slow: vec![] };
        assert_eq!(all.parts.iter().map(|p| p.1).collect::<Vec<_>>(), [6.0, 3.0, 1.0, 2.5, 6.5]);
        assert_eq!(all.total(), 19.0);
        // A virtual machine tells neither firmware nor loader.
        let text = text.replace("=9000000", "=0").replace("=3000000", "=0");
        assert_eq!(parts(&text).unwrap().len(), 3);
        assert_eq!(parts(&text.replace("=10000000", "=0")), None);
        assert_eq!(parts(""), None);
    }

    #[test]
    fn the_slowest_come_first() {
        let all = blame("  1min 2.500s a.service\n 812ms b\\x2dc.service\n 5.1s dev-sda.device\n 3.000s d.service\nnonsense\n 1x e.service\n");
        let names: Vec<_> = all.iter().map(|s| (s.name.as_str(), s.seconds)).collect();
        assert_eq!(names, [("a", 62.5), ("d", 3.0), ("b-c", 0.812)]);
    }

    #[test]
    fn seconds_are_readable() {
        assert_eq!((seconds(4.73).as_str(), seconds(59.99).as_str(), seconds(125.2).as_str()), ("4,7 sn", "1 dk 0 sn", "2 dk 5 sn"));
    }
}
