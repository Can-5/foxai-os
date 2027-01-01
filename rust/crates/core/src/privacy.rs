//! What networks learn about this computer. Each choice is one small file of
//! our own beside those of the system, so "off" means deleting it.

use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::state::write_atomic;
use crate::system::{require_root, run, succeeds};

const DNS: &str = "/etc/systemd/resolved.conf.d/60-foxai-privacy.conf";
const NETWORK: &str = "/etc/NetworkManager/conf.d/60-foxai-privacy.conf";

/// Who is asked for the addresses of sites, encrypted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dns {
    /// The one the network names, as it comes.
    Network,
    Quad9,
    Cloudflare,
    Mullvad,
}

/// How this computer shows itself in a wireless network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Address {
    /// The same one each time, but another in each network. Fedora's own way.
    PerNetwork,
    /// A new one for each connection.
    EachTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Dns(Dns),
    Address(Address),
    /// Tell networks the name of this computer.
    Name(bool),
}

impl Choice {
    pub const ALL: [(Choice, &str); 8] = [
        (Choice::Dns(Dns::Network), "dns-ag"),
        (Choice::Dns(Dns::Quad9), "dns-quad9"),
        (Choice::Dns(Dns::Cloudflare), "dns-cloudflare"),
        (Choice::Dns(Dns::Mullvad), "dns-mullvad"),
        (Choice::Address(Address::PerNetwork), "adres-ag"),
        (Choice::Address(Address::EachTime), "adres-yeni"),
        (Choice::Name(true), "ad-goster"),
        (Choice::Name(false), "ad-gizle"),
    ];

    pub fn parse(name: &str) -> Result<Choice> {
        match Choice::ALL.iter().find(|(_, n)| *n == name) {
            Some((c, _)) => Ok(*c),
            None => bail!("'{name}' diye bir seçenek yok ({})", Choice::ALL.map(|(_, n)| n).join(", ")),
        }
    }

    pub fn name(self) -> &'static str {
        Choice::ALL.iter().find(|(c, _)| *c == self).map_or("", |(_, n)| n)
    }

    pub fn apply(self) -> Result<&'static str> {
        require_root()?;
        match self {
            Choice::Dns(d) => set_dns(d),
            Choice::Address(a) => set_network(a, read_network(&text(NETWORK)).1),
            Choice::Name(n) => set_network(read_network(&text(NETWORK)).0, n),
        }
    }
}

/// What is set now. Needs no rights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    pub dns: Dns,
    pub address: Address,
    pub name: bool,
}

pub fn now() -> Now {
    let (address, name) = read_network(&text(NETWORK));
    Now { dns: read_dns(&text(DNS)), address, name }
}

fn text(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// Addresses and the name their certificate must carry.
fn servers(dns: Dns) -> Option<&'static str> {
    Some(match dns {
        Dns::Network => return None,
        Dns::Quad9 => "9.9.9.9#dns.quad9.net 149.112.112.112#dns.quad9.net 2620:fe::fe#dns.quad9.net 2620:fe::9#dns.quad9.net",
        Dns::Cloudflare => "1.1.1.1#cloudflare-dns.com 1.0.0.1#cloudflare-dns.com 2606:4700:4700::1111#cloudflare-dns.com 2606:4700:4700::1001#cloudflare-dns.com",
        Dns::Mullvad => "194.242.2.2#dns.mullvad.net 2a07:e340::2#dns.mullvad.net",
    })
}

fn dns_file(dns: Dns) -> Option<String> {
    // "yes" and not "opportunistic": that one falls back to plain questions
    // as soon as somebody on the way blocks the encrypted ones.
    Some(format!("# Written by FoxAI Privacy.\n[Resolve]\nDNS={}\nDNSOverTLS=yes\nDomains=~.\n", servers(dns)?))
}

fn read_dns(text: &str) -> Dns {
    [Dns::Quad9, Dns::Cloudflare, Dns::Mullvad]
        .into_iter()
        .find(|d| servers(*d).is_some_and(|s| text.lines().any(|l| l.strip_prefix("DNS=") == Some(s))))
        .unwrap_or(Dns::Network)
}

fn set_dns(dns: Dns) -> Result<&'static str> {
    let file = Path::new(DNS);
    let before = fs::read(file).ok();
    put(file, dns_file(dns).as_deref())?;
    let restart = || run("systemctl", &["restart", "systemd-resolved.service"]);
    let works = restart().is_ok() && (dns == Dns::Network || answers());
    if works {
        return Ok(if dns == Dns::Network { "Ağın kendi DNS sunucusu kullanılıyor" } else { "DNS sorguları şifreleniyor" });
    }
    // A computer without names would look as if the internet were gone.
    match before {
        Some(old) => write_atomic(file, &old)?,
        None => put(file, None)?,
    }
    restart()?;
    bail!("Seçilen sunucu bu ağdan yanıt vermedi, önceki ayara dönüldü")
}

fn answers() -> bool {
    (0..3).any(|n| {
        thread::sleep(Duration::from_millis(500 * n));
        succeeds("resolvectl", &["--cache=no", "--legend=no", "query", "fedoraproject.org"])
    })
}

/// Sections of NetworkManager's file: wireless only, and every connection.
const WIFI: &str = "[connection-foxai-wifi]";
const EVERY: &str = "[connection-foxai]";

fn network_file(address: Address, name: bool) -> Option<String> {
    const SILENT: &str = "ipv4.dhcp-send-hostname=0\nipv6.dhcp-send-hostname=0\n";
    let mut out = String::new();
    if address == Address::EachTime {
        // A new hardware address alone hides nothing: the IPv6 address, the
        // DHCPv6 identity and the name would tell who is back.
        out += &format!(
            "{WIFI}\nmatch-device=type:wifi\nwifi.cloned-mac-address=random\nconnection.stable-id=${{RANDOM}}\n\
             ipv4.dhcp-client-id=mac\nipv6.addr-gen-mode=stable-privacy\nipv6.dhcp-duid=stable-uuid\n{SILENT}"
        );
    }
    if !name {
        out += &format!("{EVERY}\n{SILENT}");
    }
    (!out.is_empty()).then(|| format!("# Written by FoxAI Privacy.\n{out}"))
}

fn read_network(text: &str) -> (Address, bool) {
    let has = |section: &str, line: &str| {
        text.lines().skip_while(|l| *l != section).skip(1).take_while(|l| !l.starts_with('[')).any(|l| l == line)
    };
    let address = if has(WIFI, "wifi.cloned-mac-address=random") { Address::EachTime } else { Address::PerNetwork };
    (address, !has(EVERY, "ipv4.dhcp-send-hostname=0"))
}

fn set_network(address: Address, name: bool) -> Result<&'static str> {
    put(Path::new(NETWORK), network_file(address, name).as_deref())?;
    run("nmcli", &["general", "reload", "conf"]).context("Ayar yazıldı ama ağ yöneticisi okumadı, yeniden başlatınca geçerli olur")?;
    Ok("Ağ ayarı bir sonraki bağlantıdan başlayarak geçerli")
}

fn put(file: &Path, text: Option<&str>) -> Result<()> {
    match text {
        Some(t) => write_atomic(file, t.as_bytes()),
        None => match fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_round_trip() {
        for (c, name) in Choice::ALL {
            assert_eq!(Choice::parse(name).unwrap(), c);
            assert_eq!(c.name(), name);
        }
        for bad in ["", "dns", "dns-quad9 ", "--help", "DNS-QUAD9"] {
            assert!(Choice::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn files_say_what_was_chosen() {
        for d in [Dns::Network, Dns::Quad9, Dns::Cloudflare, Dns::Mullvad] {
            assert_eq!(read_dns(&dns_file(d).unwrap_or_default()), d);
        }
        for a in [Address::PerNetwork, Address::EachTime] {
            for n in [true, false] {
                assert_eq!(read_network(&network_file(a, n).unwrap_or_default()), (a, n));
            }
        }
        // Nothing chosen leaves nothing behind.
        assert_eq!(network_file(Address::PerNetwork, true), None);
        assert_eq!(dns_file(Dns::Network), None);
    }

    #[test]
    fn a_foreign_file_is_no_choice() {
        assert_eq!(read_dns("[Resolve]\nDNS=9.9.9.9\n#DNS=1.1.1.1#cloudflare-dns.com\n"), Dns::Network);
    }
}
