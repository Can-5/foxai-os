//! Encrypted backups on a removable disk, made by restic. The password is
//! written to its input, so it is neither in a file nor in the process list.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result, bail};
use foxai_update_core::system::{run, text};
use serde::Deserialize;

const FOLDER: &str = "FoxAI-Yedek";
/// What restic ends with when another program holds the backup.
const LOCKED: i32 = 11;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    pub name: String,
    pub path: PathBuf,
    pub free: u64,
}

#[derive(Deserialize)]
struct Mounts {
    #[serde(default)]
    filesystems: Vec<Mount>,
}

#[derive(Deserialize)]
struct Mount {
    target: String,
    avail: Option<u64>,
    options: String,
}

/// Disks the desktop has opened for this user, without read-only ones.
pub fn drives(user: &str) -> Vec<Drive> {
    let out = run("findmnt", &["--json", "--list", "--bytes", "-o", "TARGET,AVAIL,OPTIONS"]).unwrap_or_default();
    read_drives(&out, user)
}

fn read_drives(json: &str, user: &str) -> Vec<Drive> {
    let Ok(mounts) = serde_json::from_str::<Mounts>(json) else { return vec![] };
    let base = Path::new("/run/media").join(user);
    let mine = mounts.filesystems.into_iter().filter(|m| Path::new(&m.target).parent() == Some(&base) && m.options.split(',').any(|o| o == "rw"));
    mine.map(|m| Drive { name: m.target.rsplit('/').next().unwrap_or_default().into(), path: m.target.into(), free: m.avail.unwrap_or(0) })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Saved {
    pub id: String,
    /// "2027-01-01T14:05:09.123456+03:00"
    pub time: String,
    pub paths: Vec<PathBuf>,
}

impl Saved {
    /// "01.01.2027 14.05"
    pub fn when(&self) -> String {
        let t = &self.time;
        match (t.get(..4), t.get(5..7), t.get(8..10), t.get(11..13), t.get(14..16)) {
            (Some(y), Some(m), Some(d), Some(h), Some(min)) => format!("{d}.{m}.{y} {h}.{min}"),
            _ => t.clone(),
        }
    }
}

/// The program that works now, so that it can be stopped.
#[derive(Clone, Default)]
pub struct Stop(Arc<Mutex<(Option<u32>, bool)>>);

impl Stop {
    pub fn stop(&self) {
        if let Ok(mut now) = self.0.lock() {
            now.1 = true;
            if let Some(pid) = now.0 {
                // restic then removes its lock on the backup.
                let _ = run("kill", &["-INT", &pid.to_string()]);
            }
        }
    }

    fn set(&self, pid: Option<u32>) -> bool {
        self.0.lock().map(|mut now| { now.0 = pid; now.1 }).unwrap_or(true)
    }
}

/// The backups of one user on one disk.
#[derive(Clone)]
pub struct Store {
    path: PathBuf,
    password: String,
    pub stop: Stop,
}

impl Store {
    pub fn place(drive: &Path, user: &str) -> PathBuf {
        drive.join(FOLDER).join(user)
    }

    /// Names of all backups there, also of a user who had another name before.
    pub fn names(drive: &Path) -> Vec<String> {
        let all = std::fs::read_dir(drive.join(FOLDER)).into_iter().flatten().flatten();
        let mut names: Vec<String> = all.filter_map(|e| e.file_name().into_string().ok()).filter(|n| Store::exists(drive, n)).collect();
        names.sort();
        names
    }

    pub fn exists(drive: &Path, user: &str) -> bool {
        Store::place(drive, user).join("config").is_file()
    }

    /// Makes a new store or opens one. An error when the password is wrong.
    pub fn open(drive: &Path, user: &str, password: &str) -> Result<Store> {
        let store = Store { path: Store::place(drive, user), password: password.into(), stop: Stop::default() };
        if Store::exists(drive, user) {
            store.list()?;
        } else {
            if password.chars().count() < 8 {
                bail!("Parola en az 8 karakter olmalı");
            }
            store.clear_unfinished()?;
            std::fs::create_dir_all(&store.path)?;
            store.restic(&["init"], |_| {})?;
        }
        Ok(store)
    }

    /// A store whose making was cut short has a key and nothing else, and
    /// restic refuses to go on with it.
    fn clear_unfinished(&self) -> Result<()> {
        let has = |folder: &str| foxai_update_core::tidy::any_file(&self.path.join(folder));
        if has("data") || has("snapshots") || has("index") {
            bail!("{} içinde yedek var ama ayar dosyası eksik. Silinmedi, üzerine de yazılmadı", self.path.display());
        }
        if has("keys") {
            std::fs::remove_dir_all(self.path.join("keys"))?;
        }
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<Saved>> {
        let mut all: Vec<Saved> = vec![];
        self.restic(&["snapshots", "--json"], |line| {
            if let Ok(list) = serde_json::from_str(line) {
                all = list;
            }
        })?;
        all.reverse();
        Ok(all)
    }

    /// Saves the home folder. Returns what there is to say about it.
    pub fn save(&self, home: &Path, say: impl Fn(String)) -> Result<String> {
        let mut added = None;
        let skip: Vec<String> = [".cache", ".local/share/Trash", ".local/share/baloo"].iter().map(|f| format!("--exclude={}", escape(&text(&home.join(f))))).collect();
        let mut args = vec!["backup", "--json", "--one-file-system", "--exclude-caches"];
        args.extend(skip.iter().map(String::as_str));
        // restic stays in one subvolume, so each one within is named.
        let within: Vec<String> = foxai_update_core::tidy::nested(home).iter().filter_map(|p| p.to_str().map(String::from)).collect();
        let home = text(home);
        args.extend(["--", &home]);
        args.extend(within.iter().map(String::as_str));
        let code = self.restic_code(&args, |line| match serde_json::from_str::<Message>(line) {
            Ok(Message::Status { percent_done }) => say(format!("Yedekleniyor: %{:.0}", percent_done * 100.0)),
            Ok(Message::Summary { data_added }) => added = Some(data_added),
            _ => {}
        })?;
        let Some(added) = added else { bail!("Yedek tamamlanmadı") };
        say("Eski yedekler seyreltiliyor".into());
        let thin = ["forget", "--prune", "--group-by=host", "--keep-last=3", "--keep-daily=14", "--keep-weekly=8", "--keep-monthly=24"];
        let size = foxai_update_core::tidy::human(added);
        let mut said = format!("Yedek alındı, diske {size} eklendi.");
        if code == 3 {
            said.push_str(" Okunamayan bazı dosyalar yedekte yok.");
        }
        if let Err(e) = self.restic(&thin, |_| {}) {
            said.push_str(&format!(" Eski yedekler silinemedi: {e:#}"));
        }
        Ok(said)
    }

    /// Reads every byte of the backup again.
    pub fn check(&self) -> Result<()> {
        self.restic(&["check", "--read-data"], |_| {})
    }

    /// Folders and files directly in the saved home folder.
    pub fn contents(&self, saved: &Saved) -> Result<Vec<(String, bool)>> {
        let home = saved.paths.first().context("Bu yedek boş")?;
        let mut all = vec![];
        self.restic(&["ls", "--json", "--", &saved.id, &text(home)], |line| {
            if let Ok(Node { path, kind }) = serde_json::from_str(line)
                && path.parent() == Some(home)
                && let Some(name) = path.file_name()
            {
                all.push((name.to_string_lossy().into_owned(), kind == "dir"));
            }
        })?;
        all.sort_by_cached_key(|(n, folder)| (n.starts_with('.'), !folder, n.to_lowercase()));
        Ok(all)
    }

    /// Brings one folder or file, or everything, into `to`, a new folder.
    pub fn bring(&self, saved: &Saved, what: Option<(&str, bool)>, to: &Path, say: impl Fn(String)) -> Result<()> {
        let home = saved.paths.first().context("Bu yedek boş")?;
        std::fs::create_dir_all(to.parent().context("Hedef yok")?)?;
        std::fs::create_dir(to).with_context(|| format!("{} açılamadı", to.display()))?;
        let (source, only, target) = match what {
            None => (format!("{}:{}", saved.id, home.display()), None, to.to_path_buf()),
            Some((name, true)) => (format!("{}:{}", saved.id, home.join(name).display()), None, to.join(name)),
            Some((name, false)) => (format!("{}:{}", saved.id, home.display()), Some(format!("--include=/{}", escape(name))), to.to_path_buf()),
        };
        let target = format!("--target={}", target.display());
        let mut args = vec!["restore", "--json", "--verify", &target];
        args.extend(only.as_deref());
        args.extend(["--", &source]);
        let done = self.restic(&args, |line| {
            if let Ok(Message::Status { percent_done }) = serde_json::from_str(line) {
                say(format!("Geri getiriliyor: %{:.0}", percent_done * 100.0));
            }
        });
        // Empty: then it was never filled. Anything else stays.
        let nothing = std::fs::remove_dir(to).is_ok();
        done?;
        if nothing {
            // restic prints names that are no text in another way than they are.
            bail!("Hiçbir şey gelmedi. Adı okunamayan bir dosyaysa \"Tümünü geri getir\" ile gelir");
        }
        Ok(())
    }

    fn restic(&self, args: &[&str], line: impl FnMut(&str)) -> Result<()> {
        match self.restic_code(args, line)? {
            0 => Ok(()),
            _ => bail!("Bazı dosyalar okunamadı"),
        }
    }

    /// 0 or 3; the latter says that some files could not be read.
    fn restic_code(&self, args: &[&str], mut line: impl FnMut(&str)) -> Result<i32> {
        match self.once(args, &mut line)? {
            // A job that was cut off leaves its lock behind. "unlock" takes away
            // only locks of programs that no longer run.
            LOCKED => {
                self.once(&["unlock"], |_| {})?;
                match self.once(args, line)? {
                    LOCKED => bail!("Bu yedek şu anda başka bir işlemde. Başka bir bilgisayarda yarıda kaldıysa yarım saat sonra açılır"),
                    code => Ok(code),
                }
            }
            code => Ok(code),
        }
    }

    fn once(&self, args: &[&str], mut line: impl FnMut(&str)) -> Result<i32> {
        let mut child: Child = Command::new("restic")
            .arg("--no-cache")
            .arg("--repo")
            .arg(&self.path)
            .args(args)
            .env_remove("RESTIC_PASSWORD")
            .env_remove("RESTIC_PASSWORD_FILE")
            .env_remove("RESTIC_PASSWORD_COMMAND")
            .env_remove("RESTIC_REPOSITORY")
            .env_remove("RESTIC_REPOSITORY_FILE")
            .env("RESTIC_PROGRESS_FPS", "2")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("restic başlatılamadı")?;
        if self.stop.set(Some(child.id())) {
            let _ = child.kill();
        }
        if let Some(mut input) = child.stdin.take() {
            // It may have ended already; its message says why.
            let _ = writeln!(input, "{}", self.password);
        }
        let errors = child.stderr.take();
        let errors = thread::spawn(move || errors.and_then(|e| std::io::read_to_string(e).ok()).unwrap_or_default());
        if let Some(out) = child.stdout.take() {
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                line(&l);
            }
        }
        let status = child.wait()?;
        let stopped = self.stop.set(None);
        let errors = errors.join().unwrap_or_default();
        match status.code() {
            _ if stopped => bail!("Durduruldu"),
            Some(code @ 0) => Ok(code),
            Some(code @ 3) if args[0] == "backup" => Ok(code),
            Some(12) => bail!("Parola yanlış"),
            Some(LOCKED) => Ok(LOCKED),
            _ => bail!("{}", last_words(&errors)),
        }
    }
}

fn last_words(errors: &str) -> String {
    let line = errors.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("restic bir açıklama yazmadan durdu");
    // With --json its errors are objects as well.
    let message = serde_json::from_str::<serde_json::Value>(line).ok();
    let inner = message.as_ref().and_then(|v| v.get("message").or_else(|| v.pointer("/error/message"))).and_then(|m| m.as_str());
    inner.unwrap_or(line).trim_start_matches("Fatal: ").chars().take(400).collect()
}

#[derive(Deserialize)]
#[serde(tag = "message_type", rename_all = "snake_case")]
enum Message {
    Status { percent_done: f64 },
    Summary { data_added: u64 },
}

#[derive(Deserialize)]
struct Node {
    path: PathBuf,
    #[serde(rename = "type")]
    kind: String,
}

/// Names are patterns for restic; this makes each sign stand for itself.
fn escape(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if matches!(c, '*' | '?' | '[' | ']' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_writable_disks_of_this_user_are_offered() {
        let json = r#"{"filesystems":[
            {"target":"/","avail":5,"options":"rw"},
            {"target":"/run/media/ali/USB DISK","avail":9000,"options":"rw,nosuid"},
            {"target":"/run/media/ali/CD","avail":0,"options":"ro"},
            {"target":"/run/media/ayse/X","avail":1,"options":"rw"}]}"#;
        let found = read_drives(json, "ali");
        assert_eq!(found, [Drive { name: "USB DISK".into(), path: "/run/media/ali/USB DISK".into(), free: 9000 }]);
        assert!(read_drives("", "ali").is_empty());
    }

    #[test]
    fn messages_are_understood() {
        assert_eq!(last_words("x\n{\"message_type\":\"exit_error\",\"code\":1,\"message\":\"Fatal: disk dolu\"}\n"), "disk dolu");
        assert_eq!(last_words("Fatal: olmadı\n\n"), "olmadı");
        let s = Saved { id: "a".into(), time: "2027-01-02T14:05:09.1+03:00".into(), paths: vec![] };
        assert_eq!(s.when(), "02.01.2027 14.05");
        assert_eq!(escape("a[1]*"), "a\\[1\\]\\*");
    }

    /// On Btrfs, where the tests are built, and with the real restic.
    #[test]
    fn subvolumes_within_are_saved_too() {
        let Some(base) = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf())) else { return };
        let dir = tempfile::tempdir_in(base).unwrap();
        let (home, usb) = (dir.path().join("ev"), dir.path().join("usb"));
        fs::create_dir_all(home.join("is")).unwrap();
        fs::create_dir(&usb).unwrap();
        let made = Command::new("btrfs").args(["-q", "subvolume", "create"]).arg(home.join("is/proje")).status().is_ok_and(|s| s.success());
        if !made || Command::new("restic").arg("version").output().is_err() {
            eprintln!("Btrfs ya da restic yok, atlandı");
            return;
        }
        fs::write(home.join("is/proje/kod.rs"), vec![b'x'; 300_000]).unwrap();
        fs::write(home.join("is/yan.txt"), "yan").unwrap();
        assert!(foxai_update_core::tidy::size_of(&home) >= 300_000);
        let store = Store::open(&usb, "ali", "uzun parola").unwrap();
        store.save(&home, |_| {}).unwrap();
        let saved = store.list().unwrap();
        assert_eq!(saved[0].paths.first(), Some(&home));
        assert_eq!(store.contents(&saved[0]).unwrap(), [("is".into(), true)]);
        let to = dir.path().join("gelen/1");
        store.bring(&saved[0], Some(("is", true)), &to, |_| {}).unwrap();
        assert_eq!(fs::read(to.join("is/proje/kod.rs")).unwrap().len(), 300_000);
        assert_eq!(fs::read_to_string(to.join("is/yan.txt")).unwrap(), "yan");
        fs::remove_dir_all(home.join("is/proje")).unwrap();
    }

    /// A lock whose program was killed, a first start that was cut short, and
    /// a name that is no text.
    #[test]
    fn accidents_do_not_lock_anybody_out() {
        use std::os::unix::ffi::OsStrExt;
        if Command::new("restic").arg("version").output().is_err() {
            eprintln!("restic yok, atlandı");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (home, usb) = (dir.path().join("ev"), dir.path().join("usb"));
        fs::create_dir(&home).unwrap();
        fs::create_dir(&usb).unwrap();
        fs::write(home.join("a.txt"), "a").unwrap();
        fs::write(home.join("veri"), (0..40_000_000_u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect::<Vec<_>>()).unwrap();
        fs::write(home.join(std::ffi::OsStr::from_bytes(b"resim\xfe.jpg")), "r").unwrap();
        let store = Store::open(&usb, "ali", "uzun parola").unwrap();
        let place = Store::place(&usb, "ali");
        fs::remove_file(place.join("config")).unwrap();
        let store = { drop(store); Store::open(&usb, "ali", "uzun parola").unwrap() };
        store.save(&home, |_| {}).unwrap();
        assert_eq!(Store::names(&usb), ["ali"]);

        let locks = || fs::read_dir(place.join("locks")).unwrap().count();
        let mut check = Command::new("restic").args(["--no-cache", "-r"]).arg(&place).args(["check", "--read-data"])
            .env("RESTIC_PASSWORD", "uzun parola").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        for _ in 0..1000 {
            if locks() > 0 {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(5));
        }
        check.kill().unwrap();
        check.wait().unwrap();
        assert_eq!(locks(), 1, "the lock is what this test is about");
        let store = Store::open(&usb, "ali", "uzun parola").unwrap();
        store.check().unwrap();

        let saved = store.list().unwrap();
        let odd = store.contents(&saved[0]).unwrap().into_iter().find(|(n, _)| n.starts_with("resim")).unwrap().0;
        let to = dir.path().join("gelen/1");
        assert!(store.bring(&saved[0], Some((&odd, false)), &to, |_| {}).is_err());
        assert!(!to.exists());
        store.bring(&saved[0], None, &to, |_| {}).unwrap();
        assert!(to.join(std::ffi::OsStr::from_bytes(b"resim\xfe.jpg")).exists());

        fs::remove_file(place.join("config")).unwrap();
        assert!(Store::open(&usb, "ali", "uzun parola").is_err());
        assert!(fs::read_dir(place.join("snapshots")).unwrap().count() > 0);
    }

    /// With the real restic, where it is installed.
    #[test]
    fn a_backup_comes_back_as_it_was() {
        if Command::new("restic").arg("version").output().is_err() {
            eprintln!("restic yok, atlandı");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (home, usb) = (dir.path().join("ev $HOME [1]"), dir.path().join("usb"));
        for f in ["Belgeler/alt", ".cache", ".local/share/Trash"] {
            fs::create_dir_all(home.join(f)).unwrap();
        }
        fs::create_dir(&usb).unwrap();
        fs::write(home.join("Belgeler/alt/ş.txt"), "içerik").unwrap();
        fs::write(home.join("not [1]*.txt"), "tek").unwrap();
        fs::write(home.join("not 1x.txt"), "başka").unwrap();
        fs::write(home.join(".cache/cop"), "x").unwrap();

        assert!(Store::open(&usb, "ali", "kisa").is_err());
        assert!(!Store::exists(&usb, "ali"));
        let store = Store::open(&usb, "ali", "uzun parola").unwrap();
        assert!(Store::exists(&usb, "ali"));
        let said = store.save(&home, |_| {}).unwrap();
        assert!(said.starts_with("Yedek alındı") && !said.contains("silinemedi"), "{said}");
        let Err(e) = Store::open(&usb, "ali", "yanlış parola") else { panic!("yanlış parola kabul edildi") };
        assert_eq!(e.to_string(), "Parola yanlış");

        let saved = store.list().unwrap();
        assert_eq!(saved.len(), 1);
        let names = store.contents(&saved[0]).unwrap();
        assert_eq!(names, [("Belgeler".into(), true), ("not 1x.txt".into(), false), ("not [1]*.txt".into(), false), (".local".into(), true)]);
        let to = dir.path().join("gelen/1");
        store.bring(&saved[0], Some(("Belgeler", true)), &to, |_| {}).unwrap();
        assert_eq!(fs::read_to_string(to.join("Belgeler/alt/ş.txt")).unwrap(), "içerik");
        let to = dir.path().join("gelen/2");
        store.bring(&saved[0], Some(("not [1]*.txt", false)), &to, |_| {}).unwrap();
        assert_eq!(fs::read_dir(&to).unwrap().count(), 1);
        assert_eq!(fs::read_to_string(to.join("not [1]*.txt")).unwrap(), "tek");
        // An existing folder is never written into.
        assert!(store.bring(&saved[0], None, &to, |_| {}).is_err());
        store.check().unwrap();
        // The password is in none of the files.
        assert!(!Command::new("grep").args(["-rqa", "uzun parola"]).arg(&usb).status().unwrap().success());

        // Damage is noticed.
        let data = Store::place(&usb, "ali").join("data");
        let pack = fs::read_dir(data).unwrap().flatten().flat_map(|d| fs::read_dir(d.path()).unwrap().flatten()).next().unwrap().path();
        let mut bytes = fs::read(&pack).unwrap();
        bytes[3] ^= 0xff;
        let _ = fs::remove_file(&pack);
        fs::write(&pack, bytes).unwrap();
        assert!(store.check().is_err());
    }
}
