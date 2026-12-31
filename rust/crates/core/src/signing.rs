//! This computer's own signing key, for drivers and kernels that Fedora does
//! not sign. The firmware trusts it only after the owner confirmed it on the
//! blue screen that shim shows at the next start (MOK).

use std::fs;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::secureboot;
use crate::system::{lock, run, run_dir, succeeds, text};

/// Where akmods looks for its key.
const FOLDER: &str = "etc/pki/akmods";
const PRIVATE: &str = "etc/pki/akmods/private/private_key.priv";
const PUBLIC: &str = "etc/pki/akmods/certs/public_key.der";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Key {
    /// Secure Boot is off, nothing asks for a key.
    NotNeeded,
    Missing,
    /// Only root may look at the key.
    #[default]
    Unknown,
    /// It waits for the owner at the next start.
    Pending,
    Enrolled,
}

impl Key {
    pub fn state() -> Key {
        if secureboot::enabled() { Key::known_to_firmware() } else { Key::NotNeeded }
    }

    pub fn label(self) -> &'static str {
        match self {
            Key::NotNeeded => "gerekmiyor, Secure Boot kapalı",
            Key::Missing => "tanıtılmadı",
            Key::Unknown => "yalnızca yönetici görebilir",
            Key::Pending => "sonraki açılışta onayınızı bekliyor",
            Key::Enrolled => "tanınıyor",
        }
    }

    fn known_to_firmware() -> Key {
        let public = Path::new("/").join(PUBLIC);
        // akmods hides its folder, also the public half.
        if fs::metadata(&public).is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied) {
            return Key::Unknown;
        }
        // Prints its answer and signals it with the exit code as well.
        let Ok(out) = Command::new("mokutil").env("LC_ALL", "C").arg("--test-key").arg(&public).output() else {
            return Key::Missing;
        };
        Key::parse(&String::from_utf8_lossy(&out.stdout))
    }

    fn parse(answer: &str) -> Key {
        if answer.contains("already enrolled") {
            Key::Enrolled
        } else if answer.contains("enrollment request") {
            Key::Pending
        } else {
            Key::Missing
        }
    }
}

/// Makes the key in `root` unless there is one, and lets akmods read it.
pub fn ensure(root: &Path) -> Result<()> {
    let (private, public) = (root.join(PRIVATE), root.join(PUBLIC));
    if !(private.exists() && public.exists()) {
        for dir in ["private", "certs"] {
            let dir = root.join(FOLDER).join(dir);
            fs::create_dir_all(&dir)?;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o750))?;
        }
        // Nobody else may read it, not even while it is written.
        fs::OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(&private)?;
        let host = run("uname", &["-n"])?;
        let host: String = host.trim().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(40).collect();
        run("openssl", &["req", "-x509", "-newkey", "rsa:2048", "-sha256", "-nodes", "-days", "3650", "-outform", "DER",
            "-subj", &format!("/CN=FoxAI OS {host}"),
            "-addext", "basicConstraints=critical,CA:FALSE", "-addext", "keyUsage=digitalSignature",
            "-addext", "extendedKeyUsage=codeSigning",
            "-keyout", &text(&private), "-out", &text(&public)])?;
        run("restorecon", &["-RF", &text(&root.join(FOLDER))])?;
    }
    let root = text(root);
    if succeeds("chroot", &[&root, "getent", "group", "akmods"]) {
        for (mode, path) in [("0750", "private"), ("0750", "certs"), ("0640", "private/private_key.priv"), ("0640", "certs/public_key.der")] {
            let path = format!("/{FOLDER}/{path}");
            run("chroot", &[&root, "chown", "root:akmods", &path])?;
            run("chroot", &[&root, "chmod", mode, &path])?;
        }
    }
    Ok(())
}

/// Asks shim to offer this computer's key at the next start. Returns the code
/// to type there. It is good once and only at the keyboard of this computer.
pub fn request() -> Result<String> {
    let _lock = lock()?;
    // Also with Secure Boot off: so it can be switched on without losing a driver.
    if !Path::new("/sys/firmware/efi").exists() {
        bail!("Bu bilgisayar UEFI ile açılmamış, imza anahtarı kullanılamaz");
    }
    if Key::known_to_firmware() == Key::Enrolled {
        bail!("Bu bilgisayarın anahtarı zaten tanınıyor");
    }
    ensure(Path::new("/"))?;
    let code = code()?;
    let hash = run_dir().join("mok-hash");
    let made = (|| {
        let mut openssl = Command::new("openssl")
            .args(["passwd", "-6", "-stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        openssl.stdin.take().context("openssl")?.write_all(code.as_bytes())?;
        let out = openssl.wait_with_output()?;
        if !out.status.success() {
            bail!("openssl kod özetini oluşturamadı");
        }
        let _ = fs::remove_file(&hash);
        fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(&hash)?.write_all(out.stdout.trim_ascii())?;
        let public = text(&Path::new("/").join(PUBLIC));
        // An earlier request has a code that nobody remembers.
        let _ = run("mokutil", &["--revoke-import"]);
        run("mokutil", &["--import", &public, "--hash-file", &text(&hash)])?;
        // Ten seconds, the usual time, is easily missed.
        let _ = run("mokutil", &["--timeout", "60"]);
        Ok(())
    })();
    let _ = fs::remove_file(&hash);
    made?;
    Ok(code)
}

/// Eight digits: shim's screen knows only the American keyboard.
fn code() -> Result<String> {
    use std::io::Read;
    let mut random = [0u8; 8];
    fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    Ok(format!("{:08}", u64::from_ne_bytes(random) % 100_000_000))
}

/// Signs a kernel of a third party with this computer's key.
pub fn sign_kernel(root: &Path, kernel: &Path) -> Result<()> {
    let folder = run_dir().join("sign");
    fs::create_dir_all(&folder)?;
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o700))?;
    let (pem, signed) = (folder.join("cert.pem"), folder.join("vmlinuz"));
    run("openssl", &["x509", "-inform", "DER", "-in", &text(&root.join(PUBLIC)), "-out", &text(&pem)])?;
    run("sbsign", &["--key", &text(&root.join(PRIVATE)), "--cert", &text(&pem), "--output", &text(&signed), &text(kernel)])?;
    // In place: owner, mode and label stay.
    fs::write(kernel, fs::read(&signed)?)?;
    fs::remove_dir_all(&folder)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_of_mokutil() {
        assert_eq!(Key::parse("/x.der is already enrolled\n"), Key::Enrolled);
        assert_eq!(Key::parse("/x.der is already in the enrollment request\n"), Key::Pending);
        assert_eq!(Key::parse("/x.der is not enrolled\n"), Key::Missing);
        assert_eq!(Key::parse(""), Key::Missing);
    }

    #[test]
    fn codes_have_eight_digits() {
        for _ in 0..20 {
            let c = code().unwrap();
            assert!(c.len() == 8 && c.bytes().all(|b| b.is_ascii_digit()), "{c}");
        }
    }
}
