//! A text about this computer for whoever helps with a problem. It names parts
//! and versions, not people: no user, computer, network or serial number.

use std::fmt::Write;
use std::fs;

use anyhow::Result;

use crate::hardware;
use crate::report::Report;
use crate::system::run;

/// Names that tell nothing about anybody.
const COMMON: [&str; 6] = ["localhost", "fedora", "foxai", "linux", "root", "user"];

/// The names of this computer and of the people who use it.
fn names() -> Vec<String> {
    let host = fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    let people = fs::read_to_string("/etc/passwd").unwrap_or_default();
    names_in(host.trim(), &people)
}

fn names_in(host: &str, passwd: &str) -> Vec<String> {
    let mut all = vec![host.to_string()];
    all.extend(host.split('.').map(String::from));
    for line in passwd.lines() {
        let f: Vec<&str> = line.split(':').collect();
        let [name, _, id, _, full, ..] = f[..] else { continue };
        if id.parse::<u32>().is_ok_and(|i| (1000..60000).contains(&i)) {
            all.push(name.into());
            all.extend(full.split([' ', ',']).map(String::from));
        }
    }
    all.retain(|n| n.chars().count() >= 2 && !COMMON.contains(&n.to_lowercase().as_str()));
    // The longest first, or part of a name would be left.
    all.sort_by_key(|n| std::cmp::Reverse(n.len()));
    all.dedup();
    all
}

/// Takes out names, addresses and identifiers.
fn without(text: &str, names: &[String]) -> String {
    let names: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let part = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':');
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let end = rest.find(|c| part(c) != part(first)).unwrap_or(rest.len());
        let (word, next) = rest.split_at(end);
        rest = next;
        let bare = word.trim_matches(['.', ':', '-']);
        if part(first) && identifies(bare) {
            out.push_str("[gizlendi]");
        } else if part(first) {
            // A name can also be one piece of a longer word: home-ali.mount
            let mut piece = String::new();
            for c in word.chars().chain(['\0']) {
                if c.is_alphanumeric() {
                    piece.push(c);
                    continue;
                }
                out.push_str(if names.contains(&piece.to_lowercase()) { "[ad]" } else { &piece });
                piece.clear();
                if c != '\0' {
                    out.push(c);
                }
            }
        } else {
            out.push_str(word);
        }
    }
    // Names that have such signs themselves.
    for name in names.iter().filter(|n| n.contains(|c: char| !c.is_alphanumeric())) {
        while let Some(at) = out.to_lowercase().find(name.as_str()).filter(|at| out.is_char_boundary(*at) && out.is_char_boundary(at + name.len())) {
            out.replace_range(at..at + name.len(), "[ad]");
        }
    }
    out
}

/// A network address, or a number made to be the only one of its kind.
fn identifies(word: &str) -> bool {
    let hex = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_hexdigit());
    let dotted: Vec<&str> = word.split('.').collect();
    let colons: Vec<&str> = word.split(':').collect();
    let dashes: Vec<&str> = word.split('-').collect();
    (dotted.len() == 4 && dotted.iter().all(|p| p.parse::<u8>().is_ok()))
        || (colons.len() >= 4 && colons.iter().all(|p| p.is_empty() || (hex(p) && p.len() <= 4)))
        || (dashes.len() == 5 && dashes.iter().all(|p| hex(p)))
        || (word.len() >= 32 && hex(word))
}

pub fn text() -> Result<String> {
    let r = Report::collect()?;
    let mut t = String::from("FoxAI OS sorun raporu\nBu dosya hiçbir yere gönderilmedi. Okuyun, uygunsa kendiniz paylaşın.\n");
    let os = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let os = os.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).unwrap_or("?").trim_matches('"').to_string();
    writeln!(t, "\n== Sistem\n{os}, foxai-update {}\nKernel {} (kanal: {})", env!("CARGO_PKG_VERSION"), r.kernel, r.channel)?;
    if let Some(about) = r.upstream.about(&r.kernel) {
        writeln!(t, "{about}")?;
    }
    if let Some(why) = &r.unsupported {
        writeln!(t, "Güncelleme hazırlanamaz: {why}")?;
    }
    writeln!(t, "Secure Boot: {}", if crate::secureboot::enabled() { "açık" } else { "kapalı" })?;
    writeln!(t, "İmza anahtarı: {}", r.key.label())?;
    let memory = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    for line in memory.lines().filter(|l| l.starts_with("MemTotal") || l.starts_with("MemAvailable")) {
        writeln!(t, "{line}")?;
    }
    let processor = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    if let Some(name) = processor.lines().find_map(|l| l.strip_prefix("model name")) {
        writeln!(t, "İşlemci{name}")?;
    }

    writeln!(t, "\n== Aygıtlar")?;
    for d in hardware::scan() {
        // USB devices carry names that people can give: "Ayşe's phone".
        let name = if d.path.starts_with("usb/") { d.modalias.split('d').next().unwrap_or_default() } else { &d.name };
        writeln!(t, "{}: {name} [{}]", d.kind.label(), d.driver.as_deref().unwrap_or(if d.missing_driver() { "SÜRÜCÜ YOK" } else { "sürücü gerekmez" }))?;
    }
    let s = hardware::surroundings();
    writeln!(t, "Uyku: {}, {} başarılı, {} başarısız {}", s.sleep.as_deref().unwrap_or("yok"), s.slept, s.sleep_failed, s.sleep_culprit.unwrap_or_default())?;
    writeln!(t, "Ekranlar: {}", s.screens.join(", "))?;

    writeln!(t, "\n== Sistemler")?;
    for d in &r.deployments {
        let mark = if Some(&d.id) == r.running.as_ref() { "*" } else { " " };
        writeln!(t, "{mark} {} {} {} {}", d.id, d.kernel, d.status.label(), d.reason.as_deref().unwrap_or_default())?;
        for n in &d.notes {
            writeln!(t, "    {n}")?;
        }
    }
    writeln!(t, "\n== Son olaylar")?;
    for e in r.history.iter().take(20) {
        writeln!(t, "{} {}", e.id, e.text)?;
    }
    writeln!(t, "\n== Çalışmayan servisler")?;
    for scope in ["--system", "--user"] {
        let list = run("systemctl", &[scope, "--failed", "--no-legend", "--plain"]).unwrap_or_else(|_| "okunamadı\n".into());
        for line in list.lines() {
            writeln!(t, "{scope} {}", line.split_whitespace().next().unwrap_or_default())?;
        }
    }
    Ok(without(&t, &names()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_and_addresses_are_taken_out() {
        let names = names_in("ayse-laptop.ev", "root:x:0:0:Super User:/root:/bin/bash\nali:x:1000:1000:Ali Öztürk,,:/home/ali:/bin/bash\nnobody:x:65534:65534:x:/:/x\n");
        let text = "home-ali.mount /home/ali/x AYSE-LAPTOP Öztürk; 192.168.1.20, fe80::4d1a:93ff:20c7:b81e \
                    7a:1c:e4:90:5b:22 UUID=0b5c1d2e-aaaa-bbbb-cccc-1234567890ab kaliteli Kernel 7.3.11-300.fc45.x86_64";
        let out = without(text, &names);
        for gone in ["ali/", "-ali.", "LAPTOP", "Öztürk", "192", "fe80", "7a:1c", "0b5c"] {
            assert!(!out.contains(gone), "{gone}: {out}");
        }
        assert!(out.contains("kaliteli Kernel 7.3.11-300.fc45.x86_64"), "{out}");
    }

    #[test]
    fn ordinary_names_and_versions_stay() {
        let names = names_in("fedora", "");
        let text = "fedora 1.2.3 10:41:07 20270101-151248 pci/0000:01:00.0 foxai-update.service 7.3.11-300";
        assert_eq!(without(text, &names), text);
    }
}
