//! The machine as it is: commands, mounts, boot loader variables.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};

use crate::bls;

pub const STATE: &str = "/var/lib/foxai-update/state.json";
pub const LOGS: &str = "/var/log/foxai-update";
pub const BOOT: &str = "/boot/foxai";
pub const ENTRIES: &str = "/boot/loader/entries";
/// Subvolumes made by this program, relative to the top of the filesystem.
pub const SUBVOLS: &str = "foxai";
const RUN: &str = "/run/foxai-update";

/// Runs a program and returns what it printed. Never goes through a shell.
pub fn run(program: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(program)
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("{program} başlatılamadı"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("{program} {} başarısız: {}", args.join(" "), tail(err.trim(), 600));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Where other filesystems are mounted.
pub fn mount_points() -> HashSet<PathBuf> {
    let text = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    text.lines().filter_map(|l| l.split(' ').nth(4)).map(unescape).collect()
}

/// The kernel writes a space as `\040`.
fn unescape(path: &str) -> PathBuf {
    let (mut out, mut rest) = (vec![], path.as_bytes());
    while let Some((first, after)) = rest.split_first() {
        let code = after.get(..3).filter(|_| *first == b'\\').and_then(|d| u8::from_str_radix(std::str::from_utf8(d).ok()?, 8).ok());
        out.push(code.unwrap_or(*first));
        rest = if code.is_some() { &after[3..] } else { after };
    }
    PathBuf::from(OsString::from_vec(out))
}

pub fn succeeds(program: &str, args: &[&str]) -> bool {
    run(program, args).is_ok()
}

/// Runs a program whose output is long and belongs in the log.
pub fn run_logged(program: &str, args: &[&str], log: &Path) -> Result<()> {
    let file = OpenOptions::new().create(true).append(true).open(log)?;
    let status = Command::new(program)
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file)
        .status()
        .with_context(|| format!("{program} başlatılamadı"))?;
    if !status.success() {
        let text = fs::read(log).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        bail!("{program} başarısız ({status}). Kayıt: {}\n{}", log.display(), tail(text.trim(), 800));
    }
    Ok(())
}

fn tail(text: &str, max: usize) -> &str {
    let start = text.len().saturating_sub(max);
    let start = (start..=text.len()).find(|i| text.is_char_boundary(*i)).unwrap_or(0);
    &text[start..]
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Holds the only-one-at-a-time lock until dropped.
pub struct Lock(#[allow(dead_code)] File);

pub fn lock() -> Result<Lock> {
    fs::create_dir_all(RUN)?;
    let file = File::create(Path::new(RUN).join("lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Lock(file)),
        Err(_) => bail!("Başka bir güncelleme işlemi sürüyor"),
    }
}

/// For short work that has to happen: waits for its turn.
pub fn lock_wait() -> Result<Lock> {
    fs::create_dir_all(RUN)?;
    let file = File::create(Path::new(RUN).join("lock"))?;
    file.lock()?;
    Ok(Lock(file))
}

/// Subvolumes directly inside another one, both named from the top.
pub fn nested_subvols(top: &Path, subvol: &str) -> Result<Vec<String>> {
    let list = run("btrfs", &["subvolume", "list", "-o", &text(&top.join(subvol))])?;
    Ok(list.lines().filter_map(|l| Some(l.split_once(" path ")?.1.to_string())).collect())
}

pub struct System {
    pub device: String,
    /// Subvolume the running root was started from.
    pub root: String,
    pub var: String,
    pub cmdline: String,
}

impl System {
    /// Refuses, before anything is touched, a machine this cannot work on.
    pub fn inspect() -> Result<System> {
        require_root()?;
        let sys = System::layout()?;
        let boot_is_btrfs = run("stat", &["-f", "-c", "%T", "/boot"])?.trim() == "btrfs";
        if boot_is_btrfs && !grubenv()?.iter().any(|(k, _)| k == "env_block") {
            bail!("GRUB bu diskte açılış seçimini saklayamıyor (/boot Btrfs ve env_block yok)");
        }
        Ok(sys)
    }

    /// The part of the inspection that needs no rights.
    pub fn layout() -> Result<System> {
        if mount_field("/", "FSTYPE")? != "btrfs" {
            bail!("Kök dosya sistemi Btrfs değil, atomik güncelleme yapılamaz");
        }
        let device = mount_field("/", "SOURCE")?;
        let device = device.split('[').next().unwrap_or_default().to_string();
        let Ok(var) = mount_field("/var", "FSROOT") else {
            bail!("/var ayrı bir Btrfs alt birimi değil. Bu düzende geri dönüş verilerinizi de eskiye götürürdü");
        };
        let var_device = mount_field("/var", "SOURCE")?;
        if var_device.split('[').next() != Some(device.as_str()) {
            bail!("/var kökle aynı Btrfs dosya sisteminde değil");
        }
        let cmdline = fs::read_to_string("/proc/cmdline")?.trim().to_string();
        let root = mount_field("/", "FSROOT")?.trim_start_matches('/').to_string();
        if bls::subvol_of(&cmdline).as_deref() != Some(root.as_str()) {
            bail!("Kök alt birimi ({root}) açılış satırındakiyle uyuşmuyor");
        }
        Ok(System { device, root, var: var.trim_start_matches('/').to_string(), cmdline })
    }

    /// Not asked in recovery or while judging a start: `/home` may be missing there.
    pub fn require_shared_home() -> Result<()> {
        if mount_field("/home", "SOURCE").is_err() {
            bail!("/home ayrı bir bölüm ya da alt birim değil. Bu düzende geri dönüş belgelerinizi de eskiye götürürdü");
        }
        Ok(())
    }

    /// Mounts the top of the filesystem, where all subvolumes are visible.
    /// The process has its own mount namespace, so this ends with it.
    pub fn mount_top(&self) -> Result<PathBuf> {
        let top = Path::new(RUN).join("top");
        fs::create_dir_all(&top)?;
        run("mount", &["-o", "subvolid=5", &self.device, &text(&top)])?;
        fs::create_dir_all(top.join(SUBVOLS))?;
        Ok(top)
    }
}

pub fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub fn require_root() -> Result<()> {
    if run("id", &["-u"])?.trim() != "0" {
        bail!("Bu işlem yönetici yetkisi ister");
    }
    Ok(())
}

pub fn run_dir() -> &'static Path {
    Path::new(RUN)
}

fn mount_field(target: &str, field: &str) -> Result<String> {
    // --mountpoint: only an own mount counts, not the one around it.
    Ok(run("findmnt", &["-n", "-o", field, "--mountpoint", target])?.trim().to_string())
}

pub fn grubenv() -> Result<Vec<(String, String)>> {
    Ok(run("grub2-editenv", &["-", "list"])?
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect())
}

pub fn grub_get(key: &str) -> Result<String> {
    Ok(grubenv()?.into_iter().find(|(k, _)| k == key).map(|(_, v)| v).unwrap_or_default())
}

/// Sets a variable and reads it back: a silent failure here would start the
/// wrong system.
pub fn grub_set(key: &str, value: &str) -> Result<()> {
    run("grub2-editenv", &["-", "set", &format!("{key}={value}")])?;
    let got = grub_get(key)?;
    if got != value {
        bail!("GRUB değişkeni {key} yazılamadı (beklenen {value}, okunan {got})");
    }
    Ok(())
}

pub fn free_bytes(path: &str) -> Result<u64> {
    let out = run("df", &["--output=avail", "-B1", path])?;
    out.lines().nth(1).and_then(|l| l.trim().parse().ok()).context("Boş alan okunamadı")
}

/// Installed packages, optionally in another root.
/// `with_time` also notices a reinstall of the same version.
pub fn packages(root: Option<&str>, with_time: bool) -> Result<String> {
    let format = if with_time { "%{NEVRA} %{INSTALLTIME}\n" } else { "%{NEVRA}\n" };
    let list = match root {
        Some(r) => run("chroot", &[r, "rpm", "-qa", "--qf", format])?,
        None => run("rpm", &["-qa", "--qf", format])?,
    };
    let mut lines: Vec<&str> = list.lines().collect();
    lines.sort_unstable();
    if lines.is_empty() {
        bail!("RPM veritabanı boş görünüyor");
    }
    Ok(fingerprint(&lines))
}

/// FNV-1a. It only has to notice change, not withstand an attacker.
fn fingerprint(lines: &[&str]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in lines.iter().flat_map(|l| l.bytes().chain(*b"\n")) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}-{}", lines.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_notices_change_and_boundaries() {
        assert_eq!(fingerprint(&["a", "b"]), fingerprint(&["a", "b"]));
        assert_ne!(fingerprint(&["a", "b"]), fingerprint(&["ab", ""]));
    }

    #[test]
    fn tail_respects_characters() {
        assert_eq!(tail("şşş", 3), "ş");
        assert_eq!(tail("abc", 10), "abc");
    }

    #[test]
    fn a_failing_command_reports_its_message() {
        let err = run("ls", &["/yok-boyle-yer"]).unwrap_err().to_string();
        assert!(err.contains("No such file"), "{err}");
    }
}
