//! Secure Boot: a kernel the firmware will refuse must never become a trial.
//! GRUB would stop at its menu, and nothing would be left to turn back.
//!
//! This finds honest mistakes, such as an unsigned kernel from a third party.
//! The real check stays with shim, at every boot.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::system::{run, run_dir, text};

const VARIABLE: &str = "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";

pub fn enabled() -> bool {
    // Four bytes of attributes, then the value.
    fs::read(VARIABLE).is_ok_and(|v| v.get(4) == Some(&1))
}

/// Refuses a kernel that this machine would not start.
pub fn check(kernel: &Path) -> Result<()> {
    if !enabled() {
        return Ok(());
    }
    let new = signers(kernel)?;
    if new.is_empty() {
        bail!(
            "Secure Boot açık, ama bu kernel imzasız ve açılmaz. Stable kanalını seçin ya da bu bilgisayarın anahtarını tanıtın: foxai-update anahtar"
        );
    }
    let release = run("uname", &["-r"])?;
    let running = signers(&Path::new("/usr/lib/modules").join(release.trim()).join("vmlinuz"))?;
    // What runs now was accepted, so its issuer is trusted here.
    if new.iter().any(|n| running.iter().any(|r| r.issuer == n.issuer)) {
        return Ok(());
    }
    let enrolled = run("mokutil", &["--list-enrolled"]).unwrap_or_default().to_lowercase();
    if new.iter().any(|n| enrolled.contains(&n.fingerprint)) {
        return Ok(());
    }
    bail!(
        "Secure Boot açık, ama bu kerneli imzalayan ({}) bu bilgisayarda tanınmıyor. Kendi anahtarınızı tanıtın: foxai-update anahtar",
        new[0].issuer
    )
}

struct Signer {
    issuer: String,
    /// SHA-1 as mokutil prints it, in small letters.
    fingerprint: String,
}

fn signers(kernel: &Path) -> Result<Vec<Signer>> {
    let image = fs::read(kernel).with_context(|| kernel.display().to_string())?;
    let mut out = Vec::new();
    for der in signatures(&image)? {
        let file = run_dir().join("signature");
        fs::write(&file, der)?;
        let pem = run("openssl", &["pkcs7", "-inform", "DER", "-print_certs", "-in", &text(&file)])?;
        for cert in pem.split_inclusive("-----END CERTIFICATE-----").filter(|c| c.contains("BEGIN CERT")) {
            fs::write(&file, cert)?;
            let info = run("openssl", &["x509", "-noout", "-issuer", "-fingerprint", "-sha1", "-in", &text(&file)])?;
            let value = |key: &str| {
                info.lines()
                    .find(|l| l.to_lowercase().starts_with(key))
                    .and_then(|l| l.split_once('='))
                    .map(|(_, v)| v.trim().to_string())
                    .unwrap_or_default()
            };
            out.push(Signer { issuer: value("issuer"), fingerprint: value("sha1 fingerprint").to_lowercase() });
        }
        let _ = fs::remove_file(&file);
    }
    Ok(out)
}

/// The PKCS#7 blobs in the certificate table of a PE image.
fn signatures(image: &[u8]) -> Result<Vec<&[u8]>> {
    let u32_at = |at: usize| -> Result<usize> {
        let b = image.get(at..at + 4).context("Kernel dosyası eksik")?;
        Ok(u32::from_le_bytes(b.try_into()?) as usize)
    };
    let pe = u32_at(0x3c)?;
    if image.get(pe..pe + 4) != Some(b"PE\0\0") || image.get(pe + 24..pe + 26) != Some(&[0x0b, 0x02]) {
        bail!("Kernel dosyası bir EFI programı değil");
    }
    // Optional header, its data directories, the fifth of them.
    let entry = pe + 24 + 112 + 4 * 8;
    let (mut at, size) = (u32_at(entry)?, u32_at(entry + 4)?);
    let end = at.checked_add(size).filter(|e| *e <= image.len()).context("İmza tablosu bozuk")?;
    let mut out = Vec::new();
    while at + 8 < end {
        let len = u32_at(at)?;
        if len <= 8 || at + len > end {
            bail!("İmza tablosu bozuk");
        }
        if image[at + 6..at + 8] == [2, 0] {
            out.push(&image[at + 8..at + len]);
        }
        at += len.next_multiple_of(8);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(certs: &[&[u8]]) -> Vec<u8> {
        let mut v = vec![0; 0x200];
        v[0x3c] = 0x40;
        v[0x40..0x44].copy_from_slice(b"PE\0\0");
        v[0x58..0x5a].copy_from_slice(&[0x0b, 0x02]);
        let start = v.len() as u32;
        for c in certs {
            v.extend((c.len() as u32 + 8).to_le_bytes());
            v.extend([0, 2, 2, 0]);
            v.extend(*c);
            v.resize(v.len().next_multiple_of(8), 0);
        }
        let size = v.len() as u32 - start;
        let entry = 0x40 + 24 + 112 + 32;
        if size > 0 {
            v[entry..entry + 4].copy_from_slice(&start.to_le_bytes());
            v[entry + 4..entry + 8].copy_from_slice(&size.to_le_bytes());
        }
        v
    }

    #[test]
    fn finds_every_signature() {
        assert_eq!(signatures(&image(&[b"abc", b"defgh"])).unwrap(), [b"abc".as_slice(), b"defgh"]);
        assert!(signatures(&image(&[])).unwrap().is_empty());
    }

    #[test]
    fn broken_images_are_errors() {
        assert!(signatures(b"MZ").is_err());
        let mut cut = image(&[b"abcdefgh"]);
        cut.truncate(cut.len() - 4);
        assert!(signatures(&cut).is_err());
    }
}
