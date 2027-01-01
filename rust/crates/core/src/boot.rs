//! What happens around a restart: arming the trial, judging it, going back.

use std::fs;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::deploy::{Cleaned, adapt_config, clean, register_running, write_entry};
use crate::hardware::{self, Device, Seen};
use crate::merge::{Change, changes};
use crate::state::{Deployment, State, Status};
use crate::system::*;
use crate::{accounts, bls, esp, fstab, recovery};

const CHECKS: &str = "/etc/foxai-update/checks.d";
/// Rebuilt by the system itself; the new root has its own.
const GENERATED: [&str; 3] = ["etc/ld.so.cache", "etc/.updated", "etc/.pwd.lock"];

/// The event of an update that proved healthy.
pub const CONFIRMED: &str = "Sağlıklı, artık varsayılan";

/// Runs at shutdown. Carries the user's changes over and chooses the staged
/// system for exactly one boot.
pub fn finalize() -> Result<Option<String>> {
    let _lock = lock_wait()?;
    let mut state = State::load(Path::new(STATE))?;
    if state.deployments.is_empty() {
        return Ok(None);
    }
    let sys = System::inspect()?;
    let top = sys.mount_top()?;
    share_accounts(&sys, &top, &mut state);
    state.save(Path::new(STATE))?;
    let Some(d) = state.with_status(Status::Staged).cloned() else {
        return Ok(None);
    };

    let mut stale = None;
    if packages(None, true)? != d.built_from {
        stale = Some("Hazırlıktan sonra paketler değişti");
    }
    let base = top.join(format!("{}.base", d.subvol));
    let live = top.join(&sys.root);
    let found = changes(&base, &live)?;
    // Policy and module store belong together and are not merged.
    if found.iter().any(|c| c.path().starts_with("etc/selinux/targeted")) {
        stale = Some("Hazırlıktan sonra SELinux ayarı değişti");
    }
    let mut stale = stale.map(String::from);
    if stale.is_none() {
        stale = carry_all(&found, &top, &sys, &d.subvol)
            .err()
            .map(|e| format!("Değişiklikleriniz taşınamadı: {e:#}"));
    }
    if let Some(reason) = stale {
        state.set(&d.id, Status::Discarded, Some(reason.clone()))?;
        state.log(now(), &d.id, format!("Geçersiz sayıldı: {reason}"));
        state.save(Path::new(STATE))?;
        return Ok(None);
    }

    state.set(&d.id, Status::Trial, None)?;
    state.log(now(), &d.id, format!("Deneme açılışı seçildi, taşınan değişiklik: {}", found.len()));
    state.save(Path::new(STATE))?;
    // Last: until this is written, the old system starts.
    grub_set("next_entry", &bls::entry_id(&d.id))?;
    run("sync", &["-f", BOOT])?;
    // Power may fail in between. Then the trial is known to have never begun.
    state.arm(&d.id);
    state.save(Path::new(STATE))?;
    Ok(Some(d.id))
}

fn carry_all(found: &[Change], top: &Path, sys: &System, subvol: &str) -> Result<()> {
    let (base, live, next) = (top.join(format!("{subvol}.base")), top.join(&sys.root), top.join(subvol));
    for change in found {
        carry(change, &base, &live, &next)
            .with_context(|| format!("{} taşınamadı", change.path().display()))?;
    }
    adapt_config(&next, subvol)?;
    // A snapshot does not contain subvolumes. They are shown at the same place.
    let path = next.join("etc/fstab");
    let mut table = fs::read_to_string(&path)?;
    for inner in nested_subvols(top, &sys.root)? {
        let place = inner.strip_prefix(&format!("{}/", sys.root)).context("alt birim yolu")?;
        fs::create_dir_all(next.join(place))?;
        table = fstab::with_shared(&table, &format!("/{place}"), &inner)?;
    }
    fs::write(&path, table)?;
    if let Some(wrong) = accounts::problem(&next)? {
        bail!(wrong);
    }
    accounts::remember(&next)?;
    run("sync", &["-f", &text(top)])?;
    Ok(())
}

/// Gives the other healthy systems the people of the running one, so that each
/// of them can be started at any time. Restarting is more important than this:
/// a failure is only written down.
fn share_accounts(sys: &System, top: &Path, state: &mut State) {
    let is_good = |d: &&Deployment| d.status == Status::Good;
    let Some(running) = state.by_subvol(&sys.root).filter(is_good).cloned() else { return };
    let from = top.join(&sys.root);
    let others: Vec<Deployment> =
        state.deployments.iter().filter(is_good).filter(|d| d.id != running.id).cloned().collect();
    for other in others {
        match accounts::carry_back(&from, &top.join(&other.subvol)) {
            Ok(true) => state.log(now(), &other.id, "Kullanıcı hesapları bu sisteme de yazıldı"),
            Ok(false) => {}
            Err(e) => state.log(now(), &other.id, format!("Kullanıcı hesapları taşınamadı: {e:#}")),
        }
    }
    if let Err(e) = accounts::remember(&from) {
        state.log(now(), &running.id, format!("Hesap listesi yazılamadı: {e:#}"));
    }
}

fn carry(change: &Change, base: &Path, live: &Path, next: &Path) -> Result<()> {
    let rel = change.path();
    let target = next.join(rel);
    if GENERATED.iter().any(|g| rel == Path::new(g)) {
        return Ok(());
    }
    match change {
        Change::Copy(_) if accounts::FILES.iter().any(|a| rel == Path::new(a)) => {
            accounts::merge_file(rel, base, live, next)?;
        }
        Change::Copy(_) => {
            remove(&target)?;
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            run("cp", &["-a", "-x", "--reflink=auto", "-T", &text(&live.join(rel)), &text(&target)])?;
        }
        Change::Attributes(_) => {
            if target.is_dir() {
                let from = format!("--reference={}", text(&live.join(rel)));
                run("chown", &[&from, &text(&target)])?;
                run("chmod", &[&from, &text(&target)])?;
            }
        }
        Change::Delete(_) => remove(&target)?,
    }
    Ok(())
}

fn remove(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path)?,
        Ok(_) => fs::remove_file(path)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    /// An ordinary boot.
    Nothing,
    Confirmed(String),
    /// This is the old system; the trial did not make it.
    CameBack(String),
    /// Power was lost before the trial could begin. It says nothing about it.
    NeverBegan(String),
    /// The trial is unhealthy, the machine must restart.
    Restart(String),
}

pub fn boot_check(limit: Duration) -> Result<Verdict> {
    let trial_now = || -> Result<(State, Option<Deployment>)> {
        let state = State::load(Path::new(STATE))?;
        let trial = state.with_status(Status::Trial).cloned();
        Ok((state, trial))
    };
    let (_, Some(trial)) = trial_now()? else { return Ok(Verdict::Nothing) };
    let sys = System::inspect()?;
    if sys.root != trial.subvol {
        let _lock = lock_wait()?;
        let (mut state, Some(trial)) = trial_now()? else { return Ok(Verdict::Nothing) };
        if !trial.armed {
            let why = "Bilgisayar deneme başlamadan kapandı";
            state.set(&trial.id, Status::Discarded, Some(why.into()))?;
            state.log(now(), &trial.id, format!("Geçersiz sayıldı: {why}"));
            state.save(Path::new(STATE))?;
            return Ok(Verdict::NeverBegan(trial.id));
        }
        reject(&mut state, &trial.id, "Açılış tamamlanamadı")?;
        return Ok(Verdict::CameBack(trial.id));
    }

    let start = Instant::now();
    let mut healthy_since: Option<Instant> = None;
    loop {
        let problem = problem(&trial)?;
        match (&problem, healthy_since) {
            (None, Some(t)) if t.elapsed() >= Duration::from_secs(10) => break,
            (None, None) => healthy_since = Some(Instant::now()),
            (None, Some(_)) => {}
            (Some(_), _) => healthy_since = None,
        }
        if start.elapsed() > limit {
            let reason = problem.unwrap_or_else(|| "Sistem kararlı kalmadı".into());
            let _lock = lock_wait()?;
            // The user may have gone back meanwhile. That decision stands.
            let (mut state, Some(trial)) = trial_now()? else { return Ok(Verdict::Nothing) };
            reject(&mut state, &trial.id, &reason)?;
            return Ok(Verdict::Restart(reason));
        }
        sleep(Duration::from_secs(2));
    }

    let _lock = lock_wait()?;
    let (mut state, Some(trial)) = trial_now()? else { return Ok(Verdict::Nothing) };
    let options = bls::options(&sys.cmdline, &trial.subvol, false);
    write_entry(&trial.id, &trial.kernel, Path::new("/"), &options)?;
    grub_set("saved_entry", &bls::entry_id(&trial.id))?;
    run("sync", &["-f", BOOT])?;
    state.set(&trial.id, Status::Good, None)?;
    recovery::refresh(&sys, &state, &trial.id)?;
    state.log(now(), &trial.id, CONFIRMED);
    for note in Seen::with(hardware::scan()).missing_from(&trial.seen) {
        state.note(&trial.id, &note);
        state.log(now(), &trial.id, note);
    }
    // The system is good either way; an old boot loader still starts it.
    match esp::update() {
        Ok(0) => {}
        Ok(n) => state.log(now(), &trial.id, format!("Açılış yükleyicisi güncellendi ({n} dosya)")),
        Err(e) => state.log(now(), &trial.id, format!("Açılış yükleyicisi güncellenemedi: {e:#}")),
    }
    state.save(Path::new(STATE))?;
    Ok(Verdict::Confirmed(trial.id))
}

fn reject(state: &mut State, id: &str, reason: &str) -> Result<()> {
    state.set(id, Status::Failed, Some(reason.into()))?;
    if let Some(contents) = state.get(id).map(|d| d.contents.clone()) {
        state.rejected.push(contents);
    }
    state.log(now(), id, format!("Başarısız: {reason}"));
    state.save(Path::new(STATE))
}

/// The first thing that is wrong, or nothing.
fn problem(trial: &Deployment) -> Result<Option<String>> {
    let active = |unit: &str| succeeds("systemctl", &["is-active", "--quiet", unit]);
    let enabled = |unit: &str| succeeds("systemctl", &["is-enabled", "--quiet", unit]);
    if !active("default.target") {
        return Ok(Some("Açılış hedefine ulaşılamadı".into()));
    }
    if let Some(wrong) = accounts::problem(Path::new("/"))? {
        return Ok(Some(wrong));
    }
    for unit in ["display-manager.service", "NetworkManager.service"] {
        if enabled(unit) && !active(unit) {
            return Ok(Some(format!("{unit} çalışmıyor")));
        }
    }
    if nvidia_expected() && !Path::new("/sys/module/nvidia").exists() {
        return Ok(Some("NVIDIA sürücüsü yüklenmedi".into()));
    }
    // --zorla accepted what was known to be lost.
    let gone = hardware::dropped(&trial.devices, &hardware::scan());
    let gone: Vec<&Device> = gone.iter().filter(|d| !trial.notes.iter().any(|n| n.contains(&d.name))).collect();
    if !gone.is_empty() {
        return Ok(Some(format!("Sürücüsüz kalan aygıt: {}", hardware::names(&gone))));
    }
    let Ok(dir) = fs::read_dir(CHECKS) else { return Ok(None) };
    let mut checks: Vec<_> = dir.filter_map(|e| Some(e.ok()?.path())).collect();
    checks.sort();
    for check in checks {
        if let Err(e) = run("timeout", &["30", &text(&check)]) {
            return Ok(Some(format!("Denetim düştü: {e:#}")));
        }
    }
    Ok(None)
}

fn nvidia_expected() -> bool {
    let Ok(devices) = fs::read_dir("/sys/bus/pci/devices") else { return false };
    let card = devices.filter_map(|e| e.ok()).any(|e| {
        let read = |f: &str| fs::read_to_string(e.path().join(f)).unwrap_or_default();
        read("vendor").trim() == "0x10de" && read("class").starts_with("0x03")
    });
    card && run("rpm", &["-qa", "akmod-nvidia*", "kmod-nvidia*"]).is_ok_and(|o| !o.trim().is_empty())
}

/// Makes another healthy deployment the default. Takes effect on restart.
pub fn rollback(to: Option<&str>) -> Result<String> {
    let _lock = lock()?;
    let sys = System::inspect()?;
    let mut state = State::load(Path::new(STATE))?;
    let running = register_running(&sys, &mut state)?;
    let target = match to {
        Some(id) => state.get(id).with_context(|| format!("{id} adında bir kurulum yok"))?,
        None => state
            .deployments
            .iter()
            .filter(|d| d.status == Status::Good && d.id != running)
            .max_by_key(|d| d.created)
            .context("Dönülecek başka sağlıklı kurulum yok")?,
    };
    if target.status != Status::Good {
        bail!("{} sağlıklı değil ({})", target.id, target.status.label());
    }
    let id = target.id.clone();
    // A waiting update would otherwise win at the next shutdown, and a trial
    // would be confirmed over this decision.
    for status in [Status::Staged, Status::Trial] {
        if let Some(other) = state.with_status(status).map(|d| d.id.clone()) {
            state.set(&other, Status::Discarded, Some("Geri dönüş istendi".into()))?;
        }
    }
    let top = sys.mount_top()?;
    share_accounts(&sys, &top, &mut state);
    grub_set("next_entry", "")?;
    grub_set("saved_entry", &bls::entry_id(&id))?;
    state.log(now(), &id, "Geri dönüş için varsayılan yapıldı");
    recovery::refresh(&sys, &state, &id)?;
    state.save(Path::new(STATE))?;
    Ok(id)
}

pub fn prune() -> Result<Cleaned> {
    let _lock = lock()?;
    let sys = System::inspect()?;
    let mut state = State::load(Path::new(STATE))?;
    let running = register_running(&sys, &mut state)?;
    let top = sys.mount_top()?;
    let gone = clean(&top, &mut state, &running)?;
    let default = grub_get("saved_entry")?;
    recovery::refresh(&sys, &state, default.trim_start_matches("foxai-"))?;
    Ok(gone)
}
