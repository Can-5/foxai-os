//! Registering, building, deleting deployments.

use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::channel::{Channel, PARTS, installed_parts};
use crate::check::FOXAI_REPO;
use crate::driver::Wish;
use crate::changes::{Changes, inventory};
use crate::hardware::{self, Aliases, Device, Seen};
use crate::signing::{self, Key};
use crate::state::{Deployment, State, Status, write_atomic};
use crate::system::*;
use crate::{bls, fstab, recovery, secureboot};

const MIN_FREE_ROOT: u64 = 4 << 30;
const MIN_FREE_BOOT: u64 = 400 << 20;
/// SELinux keeps its module store in `/var`, but it belongs to one root. Every
/// deployment gets it as a subvolume of its own. It must not be reachable by a
/// second path: RPM labels files by path and would take a label away.
const SELINUX_STORE: &str = "/var/lib/selinux";
/// Everything one deployment consists of on the disk.
const SUFFIXES: [&str; 4] = ["", ".base", ".var", ".selinux"];

pub fn entry_file(id: &str) -> PathBuf {
    Path::new(ENTRIES).join(format!("{}.conf", bls::entry_id(id)))
}

/// Makes the running system a deployment, so there is always one to return to.
pub fn register_running(sys: &System, state: &mut State) -> Result<String> {
    if let Some(d) = state.by_subvol(&sys.root) {
        return Ok(d.id.clone());
    }
    let release = run("uname", &["-r"])?.trim().to_string();
    let id = new_id(state)?;
    let initramfs = PathBuf::from(format!("/boot/initramfs-{release}.img"));
    if !initramfs.exists() {
        bail!("Çalışan kernelin initramfs dosyası yok: {}", initramfs.display());
    }
    let kernel = PathBuf::from(format!("/usr/lib/modules/{release}/vmlinuz"));
    install_boot_files(&id, &kernel, &initramfs)?;
    write_entry(&id, &release, Path::new("/"), &bls::options(&sys.cmdline, &sys.root, false))?;
    state.deployments.push(Deployment {
        id: id.clone(),
        subvol: sys.root.clone(),
        kernel: release,
        created: now(),
        status: Status::Good,
        built_from: String::new(),
        contents: packages(None, false)?,
        armed: false,
        reason: None,
        wish: None,
        devices: vec![],
        notes: vec![],
        seen: Default::default(),
        changes: Default::default(),
    });
    state.log(now(), &id, "Çalışan sistem kaydedildi");
    state.save(Path::new(STATE))?;
    grub_set("saved_entry", &bls::entry_id(&id))?;
    recovery::refresh(sys, state, &id)?;
    Ok(id)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Staged(String),
    NothingToDo,
    /// The same package set was tried before and did not become healthy.
    Rejected,
}

/// `wish` is for one time; a waiting system hands its own on to its successor.
pub fn stage(channel: Channel, force: bool, wish: Option<Wish>, say: &dyn Fn(&str)) -> Result<Outcome> {
    let _lock = lock()?;
    let sys = System::inspect()?;
    System::require_shared_home()?;
    let mut state = State::load(Path::new(STATE))?;
    if state.with_status(Status::Trial).is_some() {
        bail!("Bir deneme açılışı sürüyor, önce sonucu beklenmeli");
    }
    let wish = wish.or(state.with_status(Status::Staged).and_then(|d| d.wish));
    let devices = hardware::scan();
    if let Some(w) = wish {
        w.check(&devices)?;
    }
    let running = register_running(&sys, &mut state)?;
    let top = sys.mount_top()?;
    clean(&top, &mut state, &running)?;
    // What already waits stays usable until its successor is complete, unless
    // the disk cannot hold both.
    if let Err(e) = check_space() {
        if state.with_status(Status::Staged).is_none() {
            return Err(e);
        }
        supersede(&mut state, None)?;
        clean(&top, &mut state, &running)?;
        check_space()?;
    }

    if wish == Some(Wish::Nvidia) || succeeds("rpm", &["-q", "akmods"]) {
        // Made here and copied along: a key made only in the copy would sign
        // drivers that a later enrolment knows nothing about.
        signing::ensure(Path::new("/"))?;
    }
    crate::grub::ensure_fallback()?;
    say("Kernel sürümü depodan okunuyor");
    let kernel = channel.latest()?;
    let default_before = grub_get("saved_entry")?;
    let built_from = packages(None, true)?;
    let id = new_id(&state)?;

    let task = Task { channel, kernel: &kernel, wish, devices: &devices, force };
    let result = build(&sys, &top, &id, &task, say);
    // The new root is unmounted here, also after an error.
    let _ = run("umount", &["-R", &text(&run_dir().join("next"))]);
    let _ = delete_subvol(&top, &format!("{SUBVOLS}/{id}.var"));
    if grub_get("saved_entry")? != default_before {
        grub_set("saved_entry", &default_before)?;
    }

    let built = match result {
        Ok(b) => b,
        Err(e) => {
            remove_files(&top, &id)?;
            state.log(now(), &id, format!("Hazırlanamadı: {e:#}"));
            state.save(Path::new(STATE))?;
            return Err(e);
        }
    };
    let same_kernel = state.get(&running).is_some_and(|d| d.kernel == built.release);
    if built.contents == packages(None, false)? && same_kernel {
        remove_files(&top, &id)?;
        supersede(&mut state, None)?;
        clean(&top, &mut state, &running)?;
        return Ok(Outcome::NothingToDo);
    }
    if state.rejected.contains(&built.contents) && !force {
        remove_files(&top, &id)?;
        return Ok(Outcome::Rejected);
    }

    let title_root = top.join(SUBVOLS).join(&id);
    let subvol = format!("{SUBVOLS}/{id}");
    let cmdline = wish.map_or(sys.cmdline.clone(), |w| w.arguments(&sys.cmdline));
    write_entry(&id, &built.release, &title_root, &bls::options(&cmdline, &subvol, true))?;
    let (vital, other): (Vec<_>, Vec<_>) =
        devices.into_iter().partition(|d| d.kind.vital() && d.path.starts_with("pci/"));
    state.deployments.push(Deployment {
        id: id.clone(),
        subvol,
        kernel: built.release.clone(),
        created: now(),
        status: Status::Staged,
        built_from,
        contents: built.contents,
        armed: false,
        reason: None,
        wish,
        devices: vital,
        notes: built.notes.clone(),
        seen: Seen::with(other),
        changes: built.changes,
    });
    let extra = wish.map(|w| format!(", ekran kartı sürücüsü {}", w.name())).unwrap_or_default();
    state.log(now(), &id, format!("Hazırlandı, kernel {}{extra}", built.release));
    for note in built.notes {
        say(&note);
        state.log(now(), &id, note);
    }
    supersede(&mut state, Some(&id))?;
    run("sync", &["-f", BOOT])?;
    run("sync", &["-f", &text(&top)])?;
    state.save(Path::new(STATE))?;
    if let Err(e) = clean(&top, &mut state, &running) {
        // The update is ready either way; the next run cleans again.
        state.log(now(), &id, format!("Eskiler silinemedi: {e:#}"));
        state.save(Path::new(STATE))?;
    }
    Ok(Outcome::Staged(id))
}

/// Only one update can wait. Every other one gives way to `newer`.
fn supersede(state: &mut State, newer: Option<&str>) -> Result<()> {
    let old: Vec<String> = state
        .deployments
        .iter()
        .filter(|d| d.status == Status::Staged && Some(d.id.as_str()) != newer)
        .map(|d| d.id.clone())
        .collect();
    for id in old {
        state.set(&id, Status::Discarded, Some("Yerine yenisi hazırlandı".into()))?;
    }
    Ok(())
}

struct Task<'a> {
    channel: Channel,
    kernel: &'a str,
    wish: Option<Wish>,
    devices: &'a [Device],
    force: bool,
}

/// Packages that are not ours and are no longer there.
fn vanished<'a>(before: &'a str, after: &str) -> Vec<&'a str> {
    let after: HashSet<&str> = after.lines().collect();
    before.lines().filter(|n| !n.starts_with("foxai-") && !after.contains(n)).collect()
}

struct Built {
    release: String,
    contents: String,
    notes: Vec<String>,
    changes: Changes,
}

fn build(
    sys: &System,
    top: &Path,
    id: &str,
    task: &Task,
    say: &dyn Fn(&str),
) -> Result<Built> {
    let Task { channel, kernel, .. } = *task;
    let sub = top.join(SUBVOLS);
    let at = |name: String| text(&sub.join(name));
    say("Kökün kopyası alınıyor");
    let live = text(&top.join(&sys.root));
    run("btrfs", &["subvolume", "snapshot", "-r", &live, &at(format!("{id}.base"))])?;
    run("btrfs", &["subvolume", "snapshot", &live, &at(id.to_string())])?;
    run("btrfs", &["subvolume", "snapshot", &text(&top.join(&sys.var)), &at(format!("{id}.var"))])?;
    if Path::new(SELINUX_STORE).is_dir() {
        let store = at(format!("{id}.selinux"));
        run("btrfs", &["subvolume", "create", &store])?;
        run("cp", &["-a", "--reflink=auto", "-T", SELINUX_STORE, &store])?;
    }

    let next = run_dir().join("next");
    let root = mount_next(sys, id, &next)?;

    fs::create_dir_all(LOGS)?;
    let log = Path::new(LOGS).join(format!("{id}.log"));
    let dnf = |args: &[&str]| -> Result<()> {
        let mut all = vec![root.as_str(), "dnf5", "-y"];
        all.extend(args);
        run_logged("chroot", &all, &log)
    };

    say("Paketler güncelleniyor (çalışan sistem değişmiyor)");
    // Kernels are chosen by the channel, not by "upgrade".
    let excludes: Vec<String> = PARTS
        .iter()
        .flat_map(|p| [format!("--exclude=kernel{p}"), format!("--exclude=kernel-longterm{p}")])
        .collect();
    let installed = || run("chroot", &[&root, "rpm", "-qa", "--qf", "%{NAME}\n"]);
    let repos = run("chroot", &[&root, "dnf5", "-q", "repo", "list", "--enabled"])?;
    let has_own = repos.lines().any(|l| l.split_whitespace().next() == Some(FOXAI_REPO));
    // Two sources, two transactions: neither can touch the other's packages.
    let mut upgrade = vec!["upgrade", "--refresh", "--exclude=foxai-*"];
    let without_own = format!("--disablerepo={FOXAI_REPO}");
    if has_own {
        upgrade.push(&without_own);
    }
    upgrade.extend(excludes.iter().map(String::as_str));
    dnf(&upgrade)?;

    let mut notes = Vec::new();
    let mut names = installed()?;
    if has_own {
        say("FoxAI paketleri güncelleniyor");
        if dnf(&["upgrade", &format!("--from-repo={FOXAI_REPO}"), "foxai-*"]).is_err() {
            // Fedora's security updates do not wait for this source.
            notes.push("FoxAI paketleri güncellenemedi, Fedora güncellemeleri hazırlandı".to_string());
        }
        let after = installed()?;
        let gone = vanished(&names, &after);
        if !gone.is_empty() {
            bail!("FoxAI deposu başka paketleri kaldırmak istedi ({}), güncelleme durduruldu", gone.join(", "));
        }
        names = after;
    }
    let family = channel.family();
    let wanted: Vec<String> =
        installed_parts(&names).iter().map(|p| format!("{family}{p}-{kernel}")).collect();
    let core = format!("{family}-core-{kernel}");
    if !wanted.contains(&core) {
        bail!("Kurulu bir kernel paketi bulunamadı");
    }
    if !succeeds("chroot", &[&root, "rpm", "-q", &core]) {
        say(&format!("Kernel {kernel} kuruluyor"));
        let enable = channel.enable();
        let mut install = vec!["install", "--exclude=foxai-*"];
        install.extend(enable.iter().map(String::as_str));
        install.extend(wanted.iter().map(String::as_str));
        dnf(&install)?;
    }

    if let Some(wish) = task.wish {
        say(match wish {
            Wish::Nvidia => "NVIDIA sürücüsü kuruluyor",
            Wish::Nouveau => "NVIDIA sürücüsü kaldırılıyor",
        });
        for call in wish.transactions(family, kernel) {
            dnf(&call.iter().map(String::as_str).collect::<Vec<_>>())?;
        }
    }
    let names = installed()?;

    let files = run("chroot", &[&root, "rpm", "-ql", &core])?;
    let release = files
        .lines()
        .filter_map(|l| l.split_once("/lib/modules/")?.1.strip_suffix("/vmlinuz"))
        .next()
        .context("Kernel paketinde vmlinuz yok")?
        .to_string();

    let modules = next.join(format!("usr/lib/modules/{release}"));
    if secureboot::enabled() && Key::state() == Key::Enrolled {
        signing::ensure(next.as_path())?;
        if channel == Channel::Lts {
            say("Kernel bu bilgisayarın anahtarıyla imzalanıyor");
            signing::sign_kernel(&next, &modules.join("vmlinuz"))?;
        }
    } else if names.lines().any(|n| n == "akmods") {
        // The key that will sign the drivers, also for a later Secure Boot.
        signing::ensure(next.as_path())?;
    }
    secureboot::check(&modules.join("vmlinuz"))?;
    check_modules(&root, &names, &release, &log, say)?;
    notes.extend(check_devices(task, &modules, say)?);

    let initramfs = format!("/boot/initramfs-{release}.img");
    if task.wish.is_some() || !next.join(&initramfs[1..]).exists() {
        say("initramfs oluşturuluyor");
        run_logged("chroot", &[&root, "dracut", "--force", "--kver", &release, &initramfs], &log)?;
    }
    install_boot_files(
        id,
        &next.join(format!("usr/lib/modules/{release}/vmlinuz")),
        &next.join(&initramfs[1..]),
    )?;

    adapt_config(&next, &format!("{SUBVOLS}/{id}"))?;
    if let Some(wish) = task.wish {
        let path = next.join("etc/kernel/cmdline");
        if path.exists() {
            replace_text(&path, &format!("{}\n", wish.arguments(&fs::read_to_string(&path)?)))?;
        }
    }
    add_missing_var(&root, &next)?;
    let changes = Changes::between(&inventory(None)?, &inventory(Some(&root))?);
    Ok(Built { release, contents: packages(Some(&root), false)?, notes, changes })
}

fn mount_next(sys: &System, id: &str, next: &Path) -> Result<String> {
    fs::create_dir_all(next)?;
    let root = text(next);
    let at = |p: &str| format!("{root}{p}");
    run("mount", &["-o", &format!("subvol={SUBVOLS}/{id}"), &sys.device, &root])?;
    run("mount", &["-o", &format!("subvol={SUBVOLS}/{id}.var"), &sys.device, &at("/var")])?;

    let store = at(SELINUX_STORE);
    if Path::new(&store).is_dir() {
        let subvol = format!("subvol={SUBVOLS}/{id}.selinux");
        run("mount", &["-o", &subvol, &sys.device, &store])?;
    }

    // Downloads are shared with the running system; everything else is not.
    if Path::new("/var/cache/libdnf5").is_dir() {
        fs::create_dir_all(at("/var/cache/libdnf5"))?;
        run("mount", &["--bind", "/var/cache/libdnf5", &at("/var/cache/libdnf5")])?;
    }
    // In a folder only root can write to, and always a new one: what lies here
    // is started with the next system.
    let boot = at("/var/lib/foxai-update/boot");
    if fs::symlink_metadata(&boot).is_ok() {
        fs::remove_dir_all(&boot)?;
    }
    fs::DirBuilder::new().mode(0o700).create(&boot)?;
    run("mount", &["--bind", &boot, &at("/boot")])?;
    for dir in ["/proc", "/sys", "/dev"] {
        run("mount", &["--rbind", "--make-rslave", dir, &at(dir)])?;
    }
    // An empty /run: package scripts cannot reach the running services.
    run("mount", &["-t", "tmpfs", "-o", "mode=755", "tmpfs", &at("/run")])?;
    if let Ok(real) = fs::canonicalize("/etc/resolv.conf")
        && real.starts_with("/run")
    {
        let target = at(&text(&real));
        fs::create_dir_all(Path::new(&target).parent().context("resolv.conf")?)?;
        fs::copy(&real, &target)?;
    }
    Ok(root)
}

/// Drivers that are built on this machine must exist for the new kernel.
fn check_modules(root: &str, names: &str, release: &str, log: &Path, say: &dyn Fn(&str)) -> Result<()> {
    let drivers: Vec<&str> =
        names.lines().filter_map(|n| n.strip_prefix("akmod-")).collect();
    if drivers.is_empty() {
        return Ok(());
    }
    say(&format!("Sürücü modülleri derleniyor: {}", drivers.join(", ")));
    let built = run_logged("chroot", &[root, "akmods", "--force", "--kernels", release], log);
    for driver in drivers {
        // akmod-nvidia-470xx also builds a module called nvidia.
        let module = if driver.starts_with("nvidia") { "nvidia" } else { driver };
        if !succeeds("chroot", &[root, "modinfo", "-k", release, module]) {
            bail!(
                "{driver} sürücüsü {release} kernelinde derlenemedi, güncelleme durduruldu. Kayıt: {}{}",
                log.display(),
                built.as_ref().err().map(|e| format!("\n{e:#}")).unwrap_or_default()
            );
        }
    }
    Ok(())
}

/// A kernel can drop a driver, or its package can move to one that is not
/// installed. Both are found here, before anybody starts it.
fn check_devices(task: &Task, new: &Path, say: &dyn Fn(&str)) -> Result<Vec<String>> {
    say("Aygıtların yeni kerneldeki sürücüleri denetleniyor");
    let release = run("uname", &["-r"])?;
    let old = Aliases::read(&Path::new("/usr/lib/modules").join(release.trim()))?;
    let lost = hardware::lost(task.devices, &old, &Aliases::read(new)?);
    let (vital, other): (Vec<&Device>, Vec<&Device>) = lost.into_iter().partition(|d| d.kind.vital());
    if !vital.is_empty() && !task.force {
        bail!("Yeni kernelde şu aygıtların sürücüsü yok, güncelleme durduruldu: {}", hardware::names(&vital));
    }
    Ok([vital, other]
        .into_iter()
        .filter(|l| !l.is_empty())
        .map(|l| format!("Yeni kernelde sürücüsü olmayan aygıtlar: {}", hardware::names(&l)))
        .collect())
}

/// Rewrites what names the root subvolume, and gives the root its own store.
pub fn adapt_config(root: &Path, subvol: &str) -> Result<()> {
    let path = root.join("etc/fstab");
    let mut table = fstab::with_subvol(&fs::read_to_string(&path)?, "/", subvol)?;
    if root.join("etc/selinux/targeted").is_dir() {
        table = fstab::with_subvol(&table, SELINUX_STORE, &format!("{subvol}.selinux"))?;
    }
    replace_text(&path, &table)?;

    let path = root.join("etc/kernel/cmdline");
    if path.exists() {
        let line = bls::options(&fs::read_to_string(&path)?, subvol, false);
        replace_text(&path, &format!("{line}\n"))?;
    }
    Ok(())
}

/// Writes in place, which keeps owner, mode and SELinux label. Only used in a
/// root that is not running.
fn replace_text(path: &Path, content: &str) -> Result<()> {
    fs::write(path, content).with_context(|| format!("{} yazılamadı", path.display()))
}

/// `/var` is shared, so what a new package brings there is added. Nothing
/// that exists is changed.
fn add_missing_var(root: &str, next: &Path) -> Result<()> {
    let files = run("chroot", &[root, "rpm", "-qal"])?;
    let mut paths: Vec<&str> = files
        .lines()
        .filter(|p| p.starts_with("/var/") && !p.starts_with(SELINUX_STORE))
        .collect();
    paths.sort_unstable();
    paths.dedup();
    for path in paths {
        let from = next.join(&path[1..]);
        if fs::symlink_metadata(path).is_err() && fs::symlink_metadata(&from).is_ok() {
            // Parents sort first, so a missing directory is copied whole once.
            run("cp", &["-a", "-T", &text(&from), path])?;
        }
    }
    Ok(())
}

fn install_boot_files(id: &str, kernel: &Path, initramfs: &Path) -> Result<()> {
    let dir = Path::new(BOOT).join(id);
    let tmp = Path::new(BOOT).join(format!("{id}.new"));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp)?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o700))?;
    for (from, name) in [(kernel, "vmlinuz"), (initramfs, "initramfs.img")] {
        fs::copy(from, tmp.join(name)).with_context(|| format!("{} kopyalanamadı", from.display()))?;
    }
    run("sync", &["-f", &text(&tmp)])?;
    fs::rename(&tmp, &dir)?;
    run("restorecon", &["-R", BOOT])?;
    Ok(())
}

/// A boot entry for the kernel files of one deployment.
pub struct BootText<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub kernel: &'a str,
    pub options: &'a str,
}

impl BootText<'_> {
    pub fn render(&self) -> Result<String> {
        // Where GRUB sees /boot/foxai depends on whether /boot is a partition or a subvolume.
        let path = run("grub2-mkrelpath", &[&text(&Path::new(BOOT).join(self.id))])?;
        Ok(bls::entry(path.trim(), self.title, self.kernel, self.options))
    }
}

pub fn write_entry(id: &str, kernel: &str, root: &Path, options: &str) -> Result<()> {
    let release = fs::read_to_string(root.join("etc/os-release"))
        .or_else(|_| fs::read_to_string(root.join("usr/lib/os-release")))?;
    let name = release
        .lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map_or("FoxAI OS", |v| v.trim_matches('"'));
    let title = format!("{name} · {id} ({kernel})");
    let entry = BootText { id, title: &title, kernel, options }.render()?;
    let file = entry_file(id);
    write_atomic(&file, entry.as_bytes())?;
    run("restorecon", &[&text(&file)])?;
    Ok(())
}

fn check_space() -> Result<()> {
    fs::create_dir_all(BOOT)?;
    for (path, need) in [("/", MIN_FREE_ROOT), (BOOT, MIN_FREE_BOOT)] {
        let free = free_bytes(path)?;
        if free < need {
            bail!("{path} için yeterli boş alan yok: {} MB var, {} MB gerekli", free >> 20, need >> 20);
        }
    }
    Ok(())
}

fn new_id(state: &State) -> Result<String> {
    let base = run("date", &["+%Y%m%d-%H%M%S"])?.trim().to_string();
    if state.get(&base).is_none() { Ok(base) } else { bail!("Aynı saniyede ikinci işlem, tekrar deneyin") }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Cleaned {
    pub deleted: Vec<String>,
    /// Not needed, but they contain subvolumes that somebody made there.
    pub kept: Vec<String>,
}

/// Deletes what is no longer needed and what an interrupted run left behind.
pub fn clean(top: &Path, state: &mut State, running: &str) -> Result<Cleaned> {
    let default = grub_get("saved_entry")?;
    let mut out = Cleaned::default();
    for id in state.prunable(running, default.trim_start_matches("foxai-")) {
        if holds_others(top, &id)? {
            out.kept.push(id);
            continue;
        }
        remove_files(top, &id)?;
        state.deployments.retain(|d| d.id != id);
        state.log(now(), &id, "Silindi");
        out.deleted.push(id);
    }
    state.save(Path::new(STATE))?;

    let mut stray: Vec<String> = Vec::new();
    for dir in [top.join(SUBVOLS), PathBuf::from(BOOT)] {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for e in entries {
            let name = e?.file_name().to_string_lossy().into_owned();
            // Anything else in these folders belongs to somebody else.
            stray.extend(id_in(&name).filter(|id| state.get(id).is_none()).map(String::from));
        }
    }
    stray.sort();
    stray.dedup();
    for id in stray {
        if holds_others(top, &id)? {
            out.kept.push(id);
        } else {
            remove_files(top, &id)?;
            out.deleted.push(id);
        }
    }
    Ok(out)
}

/// The id in a name this program gave to a subvolume or a boot folder.
fn id_in(name: &str) -> Option<&str> {
    let (id, suffix) = name.split_at_checked(15)?;
    let ours = SUFFIXES.contains(&suffix) || suffix == ".new";
    let is_id = id.bytes().enumerate().all(|(i, b)| if i == 8 { b == b'-' } else { b.is_ascii_digit() });
    (ours && is_id).then_some(id)
}

fn holds_others(top: &Path, id: &str) -> Result<bool> {
    let subvol = format!("{SUBVOLS}/{id}");
    Ok(top.join(&subvol).exists() && !nested_subvols(top, &subvol)?.is_empty())
}

/// Removes a deployment's entry first, so GRUB never offers half of one.
/// Subvolumes this program did not create are left alone.
pub fn remove_files(top: &Path, id: &str) -> Result<()> {
    let entry = entry_file(id);
    if entry.exists() {
        fs::remove_file(&entry)?;
    }
    for name in [id.to_string(), format!("{id}.new")] {
        let dir = Path::new(BOOT).join(name);
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
    }
    for suffix in SUFFIXES {
        delete_subvol(top, &format!("{SUBVOLS}/{id}{suffix}"))?;
    }
    Ok(())
}

pub fn delete_subvol(top: &Path, rel: &str) -> Result<()> {
    let path = top.join(rel);
    if path.exists() {
        let mut args = vec!["subvolume", "delete"];
        if rel.ends_with(".var") {
            // A throw-away copy: package scripts may have made some inside.
            args.push("--recursive");
        }
        let path = text(&path);
        args.push(&path);
        run("btrfs", &args)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_foreign_package_that_vanished_is_noticed() {
        assert_eq!(vanished("bash\nfoxai-hello\nnano\n", "bash\nfoxai-store\n"), ["nano"]);
        assert!(vanished("bash\n", "bash\nglib2\n").is_empty());
    }

    #[test]
    fn only_own_names_are_recognised() {
        for name in ["20261230-204932", "20261230-204932.base", "20261230-204932.var", "20261230-204932.new"] {
            assert_eq!(id_in(name), Some("20261230-204932"), "{name}");
        }
        for name in ["kullanici", "20261230-204932.bak", "20261230-20493x", "20261230_204932", "", "ğğğğğğğğ-ğğğğğğ"] {
            assert_eq!(id_in(name), None, "{name}");
        }
    }
}
