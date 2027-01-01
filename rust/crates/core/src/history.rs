//! The history of `/home`: read-only Btrfs snapshots that every user can look
//! into with the rights the files had. Updates never roll `/home` back, so this
//! is the way to a file that was deleted or changed by mistake.

use std::collections::HashSet;
use std::fs::{self, DirBuilder, File};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::system::{free_bytes, now, require_root, run, run_dir, succeeds, text};

const HOME: &str = "/home";
/// Inside `/home`, so a snapshot needs no mount. A snapshot does not contain
/// the snapshots before it: Btrfs leaves nested subvolumes out.
pub const FOLDER: &str = "/home/.foxai-gecmis";
const OFF: &str = "/var/lib/foxai-update/dosya-gecmisi-kapali";
/// Inode number of the top of every Btrfs subvolume.
const SUBVOLUME: u64 = 256;
const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;
const WEEK: u64 = 7 * DAY;
const GIB: u64 = 1 << 30;
/// What a history of six weeks reaches back at most.
const LONGEST: u64 = 6 * WEEK;

/// Times of the snapshots, newest first. Each is also the name of its folder.
pub fn moments() -> Vec<u64> {
    moments_in(Path::new(FOLDER))
}

fn moments_in(folder: &Path) -> Vec<u64> {
    let names = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<u64> = names.filter_map(|e| parse(e.file_name().to_str()?)).collect();
    all.sort_unstable_by(|a, b| b.cmp(a));
    all
}

/// Only what this program writes: digits without leading zero.
fn parse(name: &str) -> Option<u64> {
    name.parse().ok().filter(|t: &u64| t.to_string() == name)
}

pub fn folder_of(moment: u64) -> PathBuf {
    Path::new(FOLDER).join(moment.to_string())
}

pub fn enabled() -> bool {
    !Path::new(OFF).exists()
}

pub fn enable(on: bool) -> Result<()> {
    require_root()?;
    match on {
        true => match fs::remove_file(OFF) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).context(OFF),
            _ => Ok(()),
        },
        false => {
            fs::create_dir_all("/var/lib/foxai-update")?;
            File::create(OFF).context(OFF)?;
            Ok(())
        }
    }
}

/// What to say where something is deleted from the home folder: copies of it
/// stay in the history. Empty when there is none.
pub fn still_there() -> &'static str {
    if moments().is_empty() {
        return "";
    }
    " Ev geçmişindeki eski kopyalar altı haftaya kadar kalır. Onları da hemen silmek için Konsole'a \"sudo foxai-update dosyalar sil hepsi\" yazın; geçmişteki bütün dosyalarınız gider."
}

/// Why this computer cannot keep a history, if it cannot.
pub fn unsupported() -> Option<String> {
    let btrfs = run("stat", &["-f", "-c", "%T", HOME]).is_ok_and(|t| t.trim() == "btrfs");
    let own = fs::symlink_metadata(HOME).is_ok_and(|m| m.is_dir() && m.ino() == SUBVOLUME);
    (!btrfs || !own).then(|| "/home ayrı bir Btrfs alt birimi değil, dosya geçmişi tutulamaz".into())
}

/// Below this much free space old snapshots go. They keep deleted files on the
/// disk, so a history without a limit would fill it.
fn reserve(total: u64) -> u64 {
    (total / 10).clamp(5 * GIB, 30 * GIB)
}

fn lack() -> Result<(u64, u64)> {
    let size = run("df", &["--output=size", "-B1", HOME])?;
    let total = size.lines().nth(1).and_then(|l| l.trim().parse().ok()).context("Disk boyutu okunamadı")?;
    Ok((free_bytes(HOME)?, reserve(total)))
}

fn lock() -> Result<File> {
    fs::create_dir_all(run_dir())?;
    let file = File::create(run_dir().join("history.lock"))?;
    file.lock()?;
    Ok(file)
}

/// Takes a snapshot and removes those that are no longer needed. Only the timer
/// makes room: otherwise a person who fills the disk could wipe the history of
/// everybody by asking for a snapshot.
pub fn take(timer: bool) -> Result<u64> {
    require_root()?;
    if let Some(why) = unsupported() {
        bail!("{why}");
    }
    let _lock = lock()?;
    let folder = Path::new(FOLDER);
    if fs::symlink_metadata(folder).is_err() {
        DirBuilder::new().mode(0o755).create(folder)?;
    }
    let moment = now();
    if !folder_of(moment).exists() {
        run("btrfs", &["subvolume", "snapshot", "-r", HOME, &text(&folder_of(moment))])?;
    }
    for m in surplus(&moments(), moment) {
        delete(m)?;
    }
    if timer {
        forget_wrong_times(moment)?;
        // The new one holds nothing that was deleted before it. So the older
        // ones can go without leaving nobody any history.
        make_room(1)?;
    }
    Ok(moment)
}

/// While the history is off: what there is still gets old and makes room. One
/// at a time, so that a wrong clock does not cost everything.
pub fn expire() -> Result<()> {
    require_root()?;
    let _lock = lock()?;
    if let Some(oldest) = moments().pop().filter(|m| m + LONGEST < now()) {
        delete(oldest)?;
    }
    make_room(0)
}

/// Deletes the oldest until the reserve is free, but leaves the newest `keep`.
fn make_room(keep: usize) -> Result<()> {
    let mut left = moments();
    while left.len() > keep {
        let (free, reserve) = lack()?;
        if free >= reserve {
            break;
        }
        let Some(oldest) = left.pop() else { break };
        delete(oldest)?;
        // Btrfs gives the space back later; without waiting all would go.
        succeeds("timeout", &["120", "btrfs", "subvolume", "sync", HOME]);
    }
    Ok(())
}

/// Times of the future come from a clock that was wrong. Nothing tells how old
/// they are, so they go five weeks after they were first noticed.
fn forget_wrong_times(now: u64) -> Result<()> {
    let noticed = Path::new(FOLDER).join(".gelecek");
    let wrong: Vec<u64> = moments().into_iter().filter(|m| is_future(*m, now)).collect();
    if wrong.is_empty() {
        let _ = fs::remove_file(&noticed);
        return Ok(());
    }
    let since = fs::read_to_string(&noticed).ok().and_then(|t| parse(t.trim())).filter(|t| *t <= now);
    match since {
        Some(t) if now - t > LONGEST => {
            for m in wrong {
                delete(m)?;
            }
            fs::remove_file(&noticed)?;
        }
        Some(_) => {}
        None => fs::write(&noticed, now.to_string())?,
    }
    Ok(())
}

fn is_future(moment: u64, now: u64) -> bool {
    moment > now + HOUR
}

/// What may go. It counts, and does not ask how old something is: a clock that
/// is wrong for one start must not delete a history.
fn surplus(moments: &[u64], now: u64) -> Vec<u64> {
    let (future, past): (Vec<u64>, Vec<u64>) = moments.iter().partition(|m| is_future(**m, now));
    let kept: HashSet<u64> = kept(future).union(&kept(past)).copied().collect();
    moments.iter().copied().filter(|m| !kept.contains(m)).collect()
}

/// The newest three, and the last one of each of the newest twelve times of
/// five minutes, 24 hours, seven days and six weeks that have any.
fn kept(mut all: Vec<u64>) -> HashSet<u64> {
    all.sort_unstable_by(|a, b| b.cmp(a));
    let mut keep: HashSet<u64> = all.iter().take(3).copied().collect();
    for (length, most) in [(300, 12), (HOUR, 24), (DAY, 7), (WEEK, 6)] {
        let mut last = None;
        let mut seen = 0;
        for m in &all {
            if last == Some(m / length) {
                continue;
            }
            if seen == most {
                break;
            }
            last = Some(m / length);
            seen += 1;
            keep.insert(*m);
        }
    }
    keep
}

fn delete(moment: u64) -> Result<()> {
    let path = folder_of(moment);
    let meta = fs::symlink_metadata(&path).with_context(|| format!("{moment} bulunamadı"))?;
    if !meta.is_dir() || meta.ino() != SUBVOLUME {
        bail!("{} bir geçmiş kaydı değil", path.display());
    }
    run("btrfs", &["subvolume", "delete", &text(&path)])?;
    Ok(())
}

/// Removes one snapshot, or all. Returns how many went.
pub fn forget(which: Option<u64>) -> Result<usize> {
    require_root()?;
    let _lock = lock()?;
    let list = match which {
        Some(m) if moments().contains(&m) => vec![m],
        Some(m) => bail!("{m} diye bir geçmiş kaydı yok"),
        None => moments(),
    };
    for m in &list {
        delete(*m)?;
    }
    Ok(list.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    /// Hourly snapshots for `hours`, thinned after each one.
    fn after(hours: u64) -> Vec<u64> {
        let mut all: Vec<u64> = vec![];
        for h in 0..hours {
            let now = NOW + h * HOUR;
            let gone = surplus(&all, now);
            all.retain(|m| !gone.contains(m));
            all.push(now);
        }
        all
    }

    #[test]
    fn a_long_history_stays_small_and_reaches_back() {
        let all = after(24 * 60);
        assert!((30..=45).contains(&all.len()), "{}", all.len());
        let end = NOW + (24 * 60 - 1) * HOUR;
        let oldest = end - all.iter().min().unwrap();
        assert!(oldest > 27 * DAY && oldest < LONGEST, "{}", oldest / DAY);
        // No hole of more than an hour in the last day.
        let mut day: Vec<u64> = all.iter().copied().filter(|m| end - m < DAY).collect();
        day.sort_unstable();
        assert!(day.windows(2).all(|w| w[1] - w[0] <= HOUR + 1));
    }

    #[test]
    fn many_by_hand_do_not_push_out_older_ones() {
        let old = [NOW - 40 * 60, NOW - 100 * 60, NOW - 5 * DAY];
        let mut all = old.to_vec();
        for i in 0..60 {
            all.push(NOW + i);
            let gone = surplus(&all, NOW + i);
            all.retain(|m| !gone.contains(m));
            assert!(all.contains(&(NOW + i)) && old.iter().all(|m| all.contains(m)), "{i}");
        }
        assert!(all.len() < 10);
    }

    #[test]
    fn a_wrong_clock_costs_next_to_nothing() {
        let all = after(24 * 60);
        let end = NOW + 24 * 60 * HOUR;
        for wrong in [end + 40 * DAY, end + 4000 * DAY, end - 3 * DAY, end - 365 * DAY, 5] {
            let mut with = all.clone();
            with.push(wrong);
            assert!(surplus(&with, wrong).len() <= 4, "{wrong}");
            assert!(!surplus(&with, wrong).contains(&wrong), "{wrong}");
        }
        // Twenty under a wrong date, then the right one for two days.
        let mut all: Vec<u64> = (0..20).map(|i| NOW + 300 * DAY + i * HOUR).collect();
        for h in 0..48 {
            all.push(NOW + h * HOUR);
            let gone = surplus(&all, NOW + h * HOUR);
            all.retain(|m| !gone.contains(m));
        }
        assert!(all.iter().filter(|m| **m < NOW + 100 * DAY).count() >= 24);
    }

    #[test]
    fn only_own_names_count() {
        let dir = tempfile::tempdir().unwrap();
        for n in ["1800000000", "01800000000", "x", "1800000001", "+5"] {
            fs::create_dir(dir.path().join(n)).unwrap();
        }
        assert_eq!(moments_in(dir.path()), [1_800_000_001, 1_800_000_000]);
    }

    #[test]
    fn the_reserve_fits_small_and_large_disks() {
        assert_eq!(reserve(20 * GIB), 5 * GIB);
        assert_eq!(reserve(100 * GIB), 10 * GIB);
        assert_eq!(reserve(4000 * GIB), 30 * GIB);
    }
}
