//! How long each program was in front, by day. Names of programs only: no
//! titles, no addresses. The dock writes it when the user has asked for it.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::state::write_atomic;
use crate::system::run;

/// Days that are kept, today included.
pub const KEEP: i64 = 30;
/// A program name that is longer is not one.
const NAME: usize = 200;

/// In place of windows that belong to no installed program: browsers put
/// addresses of sites into the names of some of theirs.
pub const OTHER: &str = "diger";

/// Seconds by program.
pub type Day = BTreeMap<String, u64>;

pub fn folder() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    base.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")).join("foxai-time")
}

/// "2027-01-01" in local time.
pub fn today() -> Result<String> {
    Ok(run("date", &["+%F"])?.trim().to_string())
}

fn is_day(name: &str) -> bool {
    name.len() == 10 && name.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() })
}

pub fn read(folder: &Path, day: &str) -> Day {
    if !is_day(day) {
        return Day::new();
    }
    let text = fs::read_to_string(folder.join(day)).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let (seconds, name) = l.split_once(' ')?;
            Some((name.to_string(), seconds.parse().ok()?))
        })
        .collect()
}

/// The days there are, the newest first.
pub fn days(folder: &Path) -> Vec<String> {
    let names = fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok());
    let mut all: Vec<String> = names.filter(|n| is_day(n)).collect();
    all.sort_by(|a, b| b.cmp(a));
    all
}

/// Adds to what the day already has and forgets days that are too old.
pub fn add(folder: &Path, day: &str, more: &Day) -> Result<()> {
    if !is_day(day) || more.is_empty() {
        return Ok(());
    }
    fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    let mut all = read(folder, day);
    for (name, seconds) in more {
        let name: String = name.chars().filter(|c| !c.is_control()).take(NAME).collect();
        let sum = all.entry(name).or_default();
        // A day has no more.
        *sum = sum.saturating_add(*seconds).min(86_400);
    }
    let text: String = all.iter().map(|(name, seconds)| format!("{seconds} {name}\n")).collect();
    let file = folder.join(day);
    write_atomic(&file, text.as_bytes())?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600))?;
    forget_old(folder, day)
}

/// Also called where nothing is counted any more, so that old days go then too.
pub fn forget_old(folder: &Path, today: &str) -> Result<()> {
    let Some(now) = number(today) else { return Ok(()) };
    for day in days(folder) {
        if number(&day).is_some_and(|d| d <= now - KEEP) {
            fs::remove_file(folder.join(day))?;
        }
    }
    Ok(())
}

/// Days in a row, for telling how far two dates are apart.
fn number(day: &str) -> Option<i64> {
    if !is_day(day) {
        return None;
    }
    let part = |r: std::ops::Range<usize>| day[r].parse::<i64>().ok();
    let (y, m, d) = (part(0..4)?, part(5..7)?, part(8..10)?);
    // The year begins in March here, so that the leap day is its last.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    Some(y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (m * 153 + 2) / 5 + d)
}

/// Deletes all of it.
pub fn forget(folder: &Path) -> Result<()> {
    for day in days(folder) {
        fs::remove_file(folder.join(day))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(items: &[(&str, u64)]) -> Day {
        items.iter().map(|(n, s)| (n.to_string(), *s)).collect()
    }

    #[test]
    fn times_add_up() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("zaman");
        add(&f, "2027-01-01", &day(&[("org.kde.dolphin", 60), ("a b\nc", 5)])).unwrap();
        add(&f, "2027-01-01", &day(&[("org.kde.dolphin", 30)])).unwrap();
        assert_eq!(read(&f, "2027-01-01"), day(&[("org.kde.dolphin", 90), ("a bc", 5)]));
        add(&f, "2027-01-01", &day(&[("org.kde.dolphin", u64::MAX)])).unwrap();
        assert_eq!(read(&f, "2027-01-01")["org.kde.dolphin"], 86_400);
        // Nobody else can read it.
        assert_eq!(fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(fs::metadata(f.join("2027-01-01")).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn old_days_go_and_other_files_stay() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("notlar"), "x").unwrap();
        for d in 1..=31 {
            add(dir.path(), &format!("2026-12-{d:02}"), &day(&[("a", 1)])).unwrap();
        }
        let left = days(dir.path());
        assert_eq!((left.len(), left[0].as_str(), left[29].as_str()), (30, "2026-12-31", "2026-12-02"));
        // Days on which the computer was off count as well.
        forget_old(dir.path(), "2027-01-29").unwrap();
        assert_eq!(days(dir.path()), ["2026-12-31"]);
        forget_old(dir.path(), "2027-01-30").unwrap();
        assert!(days(dir.path()).is_empty());
        // A clock that runs behind deletes nothing.
        add(dir.path(), "2027-02-01", &day(&[("a", 1)])).unwrap();
        forget_old(dir.path(), "2020-01-01").unwrap();
        assert_eq!(number("2028-03-01").unwrap() - number("2028-02-28").unwrap(), 2);
        assert_eq!(number("2027-01-01").unwrap() - number("2026-12-31").unwrap(), 1);
        forget(dir.path()).unwrap();
        assert!(days(dir.path()).is_empty() && dir.path().join("notlar").exists());
    }

    #[test]
    fn only_days_are_names_of_files() {
        let dir = tempfile::tempdir().unwrap();
        for bad in ["../../x-y", "2027-1-1", "", "2027-01-01/"] {
            add(&dir.path().join("z"), bad, &day(&[("a", 1)])).unwrap();
            assert!(read(dir.path(), bad).is_empty());
        }
        assert!(!dir.path().join("z").exists());
    }
}
