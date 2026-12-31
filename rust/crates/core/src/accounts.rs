//! User accounts. They live in `/etc`, which every system has for itself, but
//! own files in `/home` and `/var`, which all systems share. An account that
//! one system does not know is dangerous there: its number would be given to
//! the next new user, together with the files.
//!
//! The files are handled as bytes. Old ones may hold names that are not UTF-8.

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::state::write_atomic;
use crate::system::{run, text};

pub const FILES: [&str; 4] = ["etc/passwd", "etc/group", "etc/shadow", "etc/gshadow"];
/// Number ranges for containers. Only people have them.
const RANGES: [&str; 2] = ["etc/subuid", "etc/subgid"];
/// Names this root has had at the last shutdown. A name that is missing now but
/// stands here was deleted; one that does not was never known here.
const KNOWN: &str = "etc/foxai-update/people";
/// Numbers of people and their groups, as in login.defs.
const PEOPLE: RangeInclusive<u32> = 1000..=60000;

type Line<'a> = &'a [u8];

fn lines(file: &[u8]) -> impl Iterator<Item = Line<'_>> {
    file.split(|b| *b == b'\n').filter(|l| !l.is_empty())
}

fn field(line: Line<'_>, n: usize) -> &[u8] {
    line.split(|b| *b == b':').nth(n).unwrap_or_default()
}

fn name(line: Line<'_>) -> &[u8] {
    field(line, 0)
}

fn number(line: Line) -> Option<u32> {
    std::str::from_utf8(field(line, 2)).ok()?.parse().ok()
}

fn is_person(line: Line) -> bool {
    number(line).is_some_and(|n| PEOPLE.contains(&n))
}

fn join<'a>(lines: impl IntoIterator<Item = Line<'a>>) -> Vec<u8> {
    lines.into_iter().flat_map(|l| l.iter().copied().chain(*b"\n")).collect()
}

/// For an update: both the user and the update may have added lines. The
/// user's file wins, accounts that the update added are appended.
pub fn merge(base: &[u8], live: &[u8], next: &[u8]) -> Vec<u8> {
    let known: BTreeSet<Line> = lines(base).chain(lines(live)).map(name).collect();
    join(lines(live).chain(lines(next).filter(|l| !known.contains(name(l)))))
}

/// Merges one of [`FILES`] into a root that is not running.
pub fn merge_file(rel: &Path, base: &Path, live: &Path, next: &Path) -> Result<()> {
    let merged = merge(
        &read(&base.join(rel))?.unwrap_or_default(),
        &read(&live.join(rel))?.context("dosya yok")?,
        &read(&next.join(rel))?.unwrap_or_default(),
    );
    if rel.ends_with("passwd") || rel.ends_with("shadow") {
        require_root_account(&merged)?;
    }
    replace(&next.join(rel), &merged)
}

/// passwd or group of another system, `to`. People are as in `from`, the
/// running one, and stay when `from` never knew them. Everything else is left
/// alone; system accounts it lacks are added where their number is free. Names
/// in `gone` were deleted in `to` and do not come back.
fn returned(from: &[u8], to: &[u8], known: &BTreeSet<Line>, gone: &BTreeSet<Line>) -> Vec<u8> {
    let person = |who| lines(from).find(|l| is_person(l) && name(l) == who);
    // In place, so that nothing changes when there is nothing to change.
    let mut out: Vec<Line> = lines(to)
        .filter_map(|l| match person(name(l)) {
            _ if !is_person(l) => Some(l),
            None if known.contains(name(l)) => None,
            newer => newer.or(Some(l)),
        })
        .collect();
    let mut names: BTreeSet<Line> = out.iter().map(|l| name(l)).collect();
    let mut numbers: BTreeSet<u32> = out.iter().filter_map(|l| number(l)).collect();
    for line in lines(from) {
        let Some(n) = number(line) else { continue };
        // Two names may share a number on purpose, but only among people.
        if names.contains(name(line)) || gone.contains(name(line)) || (!is_person(line) && numbers.contains(&n)) {
            continue;
        }
        names.insert(name(line));
        numbers.insert(n);
        out.push(line);
    }
    join(out)
}

/// shadow or gshadow that fits the list of `returned` accounts.
fn returned_secrets(from: &[u8], to: &[u8], old: &[u8], new: &[u8]) -> Vec<u8> {
    let find = |file, who| lines(file).find(|l| name(l) == who);
    // Lines the old system keeps for itself. Root's password follows people's.
    let own: BTreeSet<Line> =
        lines(old).filter(|l| !is_person(l) && name(l) != b"root").map(name).collect();
    join(lines(new).map(name).filter_map(|who| {
        if own.contains(who) { find(to, who).or_else(|| find(from, who)) } else { find(from, who).or_else(|| find(to, who)) }
    }))
}

/// Who belongs to a group is decided by people, so it comes along as well.
/// Members that `from` never knew stay.
fn with_members(from: &[u8], groups: &[u8], known: &BTreeSet<Line>) -> Vec<u8> {
    let split = |l: Line<'_>| l.iter().rposition(|b| *b == b':').map_or(l.len(), |i| i + 1);
    let mut out = Vec::new();
    for line in lines(groups) {
        out.extend_from_slice(&line[..split(line)]);
        let own = &line[split(line)..];
        match lines(from).find(|l| name(l) == name(line)) {
            None => out.extend_from_slice(own),
            Some(other) => {
                let theirs = &other[split(other)..];
                let mut members: Vec<Line> = theirs.split(|b| *b == b',').collect();
                members.extend(own.split(|b| *b == b',').filter(|m| !known.contains(m)));
                members.retain(|m| !m.is_empty());
                let mut seen = BTreeSet::new();
                members.retain(|m| seen.insert(*m));
                out.extend_from_slice(&members.join(&b","[..]));
            }
        }
        out.push(b'\n');
    }
    out
}

/// All names of users and groups of a root.
fn all_names(users: &[u8], groups: &[u8]) -> Vec<u8> {
    let names: BTreeSet<Line> = lines(users).chain(lines(groups)).map(name).collect();
    join(names)
}

/// Writes down who is known in this root.
pub fn remember(root: &Path) -> Result<()> {
    remember_with(root, [])
}

fn remember_with<'a>(root: &Path, gone: impl IntoIterator<Item = Line<'a>>) -> Result<()> {
    let users = read(&root.join(FILES[0]))?.context("passwd yok")?;
    let groups = read(&root.join(FILES[1]))?.context("group yok")?;
    let mut now = all_names(&users, &groups);
    now.extend(join(gone));
    let path = root.join(KNOWN);
    if read(&path)?.as_ref() != Some(&now) {
        write_atomic(&path, &now)?;
    }
    Ok(())
}

/// Gives the root `to` the people of the root `from`. Returns whether
/// anything had to change.
pub fn carry_back(from: &Path, to: &Path) -> Result<bool> {
    let need = |root: &Path, rel: &str| {
        read(&root.join(rel))?.with_context(|| format!("{rel} yok"))
    };
    let [passwd, group, shadow, gshadow] = FILES;
    let (from_users, to_users) = (need(from, passwd)?, need(to, passwd)?);
    let (from_groups, to_groups) = (need(from, group)?, need(to, group)?);
    let (from_shadow, to_shadow) = (need(from, shadow)?, need(to, shadow)?);
    let (from_gshadow, to_gshadow) = (need(from, gshadow)?, need(to, gshadow)?);
    require_root_account(&from_users)?;

    let mut known = read(&from.join(KNOWN))?.unwrap_or_default();
    known.extend(all_names(&from_users, &from_groups));
    let known: BTreeSet<Line> = lines(&known).collect();
    let to_names = all_names(&to_users, &to_groups);
    let to_known = read(&to.join(KNOWN))?.unwrap_or_default();
    let present: BTreeSet<Line> = lines(&to_names).collect();
    let gone: BTreeSet<Line> = lines(&to_known).filter(|n| !present.contains(n)).collect();
    let users = returned(&from_users, &to_users, &known, &gone);
    let groups = returned(&from_groups, &to_groups, &known, &gone);
    let secrets = returned_secrets(&from_shadow, &to_shadow, &to_users, &users);
    let group_secrets = returned_secrets(&from_gshadow, &to_gshadow, &to_groups, &groups);
    require_root_account(&users)?;
    require_root_account(&secrets)?;

    // Names before what refers to them, so a power cut leaves no loose end.
    let mut new = vec![
        (group, with_members(&from_groups, &groups, &known), to_groups),
        (gshadow, with_members(&from_gshadow, &group_secrets, &known), to_gshadow),
        (shadow, secrets, to_shadow),
        (passwd, users, to_users),
    ];
    for rel in RANGES {
        if let (Some(f), Some(t)) = (read(&from.join(rel))?, read(&to.join(rel))?) {
            new.push((rel, f, t));
        }
    }
    let mut changed = false;
    for (rel, now, before) in new {
        if now != before {
            replace(&to.join(rel), &now)?;
            changed = true;
        }
    }
    // Until `to` itself has told the others, it has to remember whom it deleted.
    let from_names = all_names(&from_users, &from_groups);
    let from_names: BTreeSet<Line> = lines(&from_names).collect();
    remember_with(to, gone.intersection(&from_names).copied())?;
    Ok(changed)
}

/// Whether somebody can be root here at all. The first thing that is wrong.
pub fn problem(root: &Path) -> Result<Option<String>> {
    for rel in ["etc/passwd", "etc/shadow"] {
        let file = read(&root.join(rel))?.unwrap_or_default();
        if require_root_account(&file).is_err() {
            return Ok(Some(format!("/{rel} içinde root hesabı yok")));
        }
    }
    Ok(None)
}

fn require_root_account(file: &[u8]) -> Result<()> {
    if !lines(file).any(|l| name(l) == b"root") {
        bail!("Hesap dosyasında root yok, yazılmadı");
    }
    Ok(())
}

/// Only a missing file is `None`; every other problem is an error.
fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("{} okunamadı", path.display())),
    }
}

/// Never leaves half a file. Owner, mode and SELinux label stay.
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".foxai-new");
    let tmp = PathBuf::from(tmp);
    run("cp", &["-a", "-T", &text(path), &text(&tmp)])?;
    fs::write(&tmp, bytes)?;
    fs::File::open(&tmp)?.sync_all()?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accounts_from_both_sides_survive() {
        let base = b"root:0\nold:1\n";
        let live = b"root:0\nayse:1000\n"; // the user removed "old"
        let next = b"root:0\nold:1\nnewd:990\n";
        assert_eq!(merge(base, live, next), b"root:0\nayse:1000\nnewd:990\n");
    }

    fn root(files: [&[u8]; 4]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("etc")).unwrap();
        for (rel, bytes) in FILES.iter().zip(files) {
            fs::write(dir.path().join(rel), bytes).unwrap();
        }
        dir
    }

    fn get(dir: &tempfile::TempDir, rel: &str) -> String {
        String::from_utf8_lossy(&fs::read(dir.path().join(rel)).unwrap()).into_owned()
    }

    #[test]
    fn a_name_that_is_not_utf8_loses_nobody() {
        let base = root([b"root:x:0:0\n", b"", b"", b""]);
        let live = root([b"root:x:0:0\neski:x:1500:1500:\xfcnal\n", b"", b"", b""]);
        let next = root([b"root:x:0:0\nnewd:x:990:990\n", b"", b"", b""]);
        merge_file(Path::new(FILES[0]), base.path(), live.path(), next.path()).unwrap();
        assert_eq!(
            fs::read(next.path().join(FILES[0])).unwrap(),
            b"root:x:0:0\neski:x:1500:1500:\xfcnal\nnewd:x:990:990\n"
        );
    }

    #[test]
    fn a_list_without_root_is_never_written() {
        let old = root([b"root:x:0:0\n", b"", b"root:!\n", b""]);
        let empty = root([b"", b"", b"", b""]);
        for rel in [FILES[0], FILES[2]] {
            assert!(merge_file(Path::new(rel), old.path(), empty.path(), old.path()).is_err());
        }
        assert!(carry_back(empty.path(), old.path()).is_err());
        assert_eq!(get(&old, FILES[0]), "root:x:0:0\n");
        assert!(problem(empty.path()).unwrap().is_some());
        assert_eq!(problem(old.path()).unwrap(), None);
    }

    #[test]
    fn going_back_brings_people_along() {
        // Since the update: mehmet is new, ali was deleted, ayse got a new
        // password and became an administrator, the update brought "newd" and
        // "clash", whose number the old system uses for "oldd".
        let new = root([
            b"root:x:0:0\nayse:x:1000:1000\nmehmet:x:1001:1001\nnewd:x:990:990\nclash:x:980:980\n",
            b"root:x:0:\nwheel:x:10:ayse\nayse:x:1000:\nmehmet:x:1001:\nnewd:x:990:\nclash:x:980:\n",
            b"root:R2\nayse:A2\nmehmet:M\nnewd:!\nclash:!\n",
            b"root:!::\nwheel:!::ayse\nayse:!::\nmehmet:!::\nnewd:!::\nclash:!::\n",
        ]);
        let old = root([
            b"root:x:0:0\noldd:x:980:980\nayse:x:1000:1000\nali:x:1002:1002\n",
            b"root:x:0:\nwheel:x:10:ali\noldd:x:980:\nayse:x:1000:\nali:x:1002:\n",
            b"root:R1\noldd:!\nayse:A1\nali:L\n",
            b"root:!::\nwheel:!::ali\noldd:!::\nayse:!::\nali:!::\n",
        ]);
        fs::create_dir(new.path().join("etc/foxai-update")).unwrap();
        fs::write(new.path().join(KNOWN), "root\nayse\nali\n").unwrap();
        assert!(carry_back(new.path(), old.path()).unwrap());
        assert_eq!(
            get(&old, FILES[0]),
            "root:x:0:0\noldd:x:980:980\nayse:x:1000:1000\nmehmet:x:1001:1001\nnewd:x:990:990\n"
        );
        assert_eq!(
            get(&old, FILES[1]),
            "root:x:0:\nwheel:x:10:ayse\noldd:x:980:\nayse:x:1000:\nmehmet:x:1001:\nnewd:x:990:\n"
        );
        assert_eq!(get(&old, FILES[2]), "root:R2\noldd:!\nayse:A2\nmehmet:M\nnewd:!\n");
        assert_eq!(
            get(&old, FILES[3]),
            "root:!::\nwheel:!::ayse\noldd:!::\nayse:!::\nmehmet:!::\nnewd:!::\n"
        );
        assert!(get(&old, KNOWN).contains("mehmet\n"));
        // A second time there is nothing left to do.
        assert!(!carry_back(new.path(), old.path()).unwrap());
    }

    #[test]
    fn a_system_that_never_knew_somebody_deletes_nobody() {
        // The old system was started once from the boot menu.
        let old = root([
            b"root:x:0:0\nayse:x:1000:1000\n",
            b"root:x:0:\nwheel:x:10:ayse\nayse:x:1000:\n",
            b"root:R\nayse:A\n",
            b"root:!::\nwheel:!::ayse\nayse:!::\n",
        ]);
        remember(old.path()).unwrap();
        let files: [&[u8]; 4] = [
            b"root:x:0:0\nayse:x:1000:1000\nmehmet:x:1001:1001\n",
            b"root:x:0:\nwheel:x:10:ayse,mehmet\nayse:x:1000:\nmehmet:x:1001:\n",
            b"root:R\nayse:A\nmehmet:M\n",
            b"root:!::\nwheel:!::ayse,mehmet\nayse:!::\nmehmet:!::\n",
        ];
        let new = root(files);
        assert!(!carry_back(old.path(), new.path()).unwrap());
        for (rel, before) in FILES.iter().zip(files) {
            assert_eq!(get(&new, rel).as_bytes(), before, "{rel}");
        }
    }

    #[test]
    fn who_was_deleted_before_a_power_cut_stays_deleted() {
        let with: [&[u8]; 4] = [
            b"root:x:0:0\nali:x:1002:1002\n",
            b"root:x:0:\nali:x:1002:\n",
            b"root:R\nali:L\n",
            b"root:!::\nali:!::\n",
        ];
        let without: [&[u8]; 4] = [b"root:x:0:0\n", b"root:x:0:\n", b"root:R\n", b"root:!::\n"];
        let (old, new) = (root(with), root(with));
        remember(old.path()).unwrap();
        remember(new.path()).unwrap();
        for (rel, bytes) in FILES.iter().zip(without) {
            fs::write(new.path().join(rel), bytes).unwrap();
        }
        // The old system runs once and does not know. Twice, to be sure.
        for _ in 0..2 {
            assert!(!carry_back(old.path(), new.path()).unwrap());
        }
        assert!(carry_back(new.path(), old.path()).unwrap());
        for (rel, bytes) in FILES.iter().zip(without) {
            assert_eq!(get(&old, rel).as_bytes(), bytes, "{rel}");
        }
    }
}
