//! What the desktop remembers about its user, and how to make it forget.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use crate::kconfig::{read, write};
use crate::system::{run, succeeds};

const RECENT: (&str, &str, &str) = ("kactivitymanagerd-pluginsrc", "Plugin-org.kde.ActivityManager.Resources.Scoring", "what-to-remember");

const GNOME: (&str, &str) = ("org.gnome.desktop.privacy", "remember-recent-files");
const SERVICE: &str = "plasma-kactivitymanagerd.service";

/// Settings as they are now. All are the user's own, nothing needs root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Habits {
    /// Plasma remembers opened files and programs.
    pub recent: bool,
    /// The clipboard's history is still there after signing in again.
    pub clipboard: bool,
    /// File search reads file names and contents beforehand.
    pub index: bool,
    /// The screen locks by itself and after sleep.
    pub lock: bool,
    /// Minutes until then.
    pub minutes: u32,
    /// Plasma reports how it is used to KDE.
    pub report: bool,
}

fn is(file: &str, group: &str, key: &str, default: bool) -> bool {
    read(file, group, key).map_or(default, |v| matches!(v.as_str(), "true" | "1" | "on" | "yes"))
}

impl Habits {
    pub fn now() -> Habits {
        Habits {
            recent: read(RECENT.0, RECENT.1, RECENT.2).as_deref() != Some("2"),
            clipboard: is("klipperrc", "General", "KeepClipboardContents", true),
            index: is("baloofilerc", "Basic Settings", "Indexing-Enabled", true),
            lock: is("kscreenlockerrc", "Daemon", "Autolock", true) && is("kscreenlockerrc", "Daemon", "LockOnResume", true),
            minutes: read("kscreenlockerrc", "Daemon", "Timeout").and_then(|m| m.parse().ok()).unwrap_or(5),
            report: read("PlasmaUserFeedback", "Global", "FeedbackLevel").and_then(|l| l.parse().ok()).unwrap_or(0) > 0,
        }
    }

    pub fn apply(self, old: Habits) -> Result<()> {
        let word = |on: bool| Some(if on { "true" } else { "false" });
        if self.recent != old.recent {
            write(RECENT.0, RECENT.1, RECENT.2, Some(if self.recent { "0" } else { "2" }))?;
            // The lists in file dialogs: KDE's own, and that of GTK programs.
            let wanted = if self.recent { None } else { Some("false") };
            write("kdeglobals", "RecentDocuments", "UseRecent", wanted)?;
            for file in ["gtk-3.0/settings.ini", "gtk-4.0/settings.ini"] {
                write(file, "Settings", "gtk-recent-files-enabled", wanted)?;
            }
            // Under Wayland GTK takes GNOME's setting instead of the files.
            if succeeds("gsettings", &["writable", GNOME.0, GNOME.1]) {
                if self.recent {
                    run("gsettings", &["reset", GNOME.0, GNOME.1])?;
                } else {
                    run("gsettings", &["set", GNOME.0, GNOME.1, "false"])?;
                }
            }
            // It reads its settings only when it starts.
            run("systemctl", &["--user", "try-restart", SERVICE])?;
        }
        if self.clipboard != old.clipboard {
            write("klipperrc", "General", "KeepClipboardContents", word(self.clipboard))?;
            // Otherwise this session would still be kept when it ends.
            let bus = zbus::blocking::Connection::session()?;
            bus.call_method(Some("org.kde.klipper"), "/klipper", Some("org.kde.klipper.klipper"), "reloadConfig", &())
                .context("Kaydedildi, pano bir sonraki oturumda değişir")?;
        }
        if self.index != old.index {
            run("balooctl6", &[if self.index { "enable" } else { "disable" }])?;
        }
        if (self.lock, self.minutes) != (old.lock, old.minutes) {
            write("kscreenlockerrc", "Daemon", "Autolock", word(self.lock))?;
            write("kscreenlockerrc", "Daemon", "LockOnResume", word(self.lock))?;
            write("kscreenlockerrc", "Daemon", "Timeout", Some(&self.minutes.to_string()))?;
            let bus = zbus::blocking::Connection::session()?;
            bus.call_method(Some("org.freedesktop.ScreenSaver"), "/ScreenSaver", Some("org.kde.screensaver"), "configure", &())
                .context("Kaydedildi, kilit bir sonraki oturumda değişir")?;
        }
        if self.report != old.report {
            write("PlasmaUserFeedback", "Global", "FeedbackLevel", Some(if self.report { "16" } else { "0" }))?;
        }
        Ok(())
    }
}

/// Deleted rows stay readable in the database's journal and in its free pages
/// until someone cleans up. Another program may have the database open.
fn scrub(database: &Path) -> Result<()> {
    const CLEAN: &str = "PRAGMA secure_delete=ON; VACUUM; PRAGMA wal_checkpoint(TRUNCATE);";
    if database.exists() {
        let file = database.to_str().context("Ev klasörünün adı okunamıyor")?;
        // Without the user's own settings for this program.
        let said = run("sqlite3", &["-init", "/dev/null", "-batch", "-bail", "-cmd", ".timeout 5000", "--", file, CLEAN])?;
        // The checkpoint answers "busy|pages|moved" instead of failing.
        if !said.lines().last().is_some_and(|l| l.starts_with("0|")) {
            bail!("{file} başka bir program tarafından kullanılıyor");
        }
    }
    Ok(())
}

/// Plasma's list of opened files with its two backups. The database itself has
/// to stay: it also holds the user's favourites.
fn scrub_activities(folder: &Path) -> Result<()> {
    run("systemctl", &["--user", "stop", SERVICE])?;
    let done = scrub(&folder.join("database")).and_then(|()| {
        for name in ["test-backup", "working-backup"] {
            match fs::remove_dir_all(folder.join(name)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Ok(())
    });
    // Also after a failure, or the start menu would stay without favourites.
    run("systemctl", &["--user", "start", SERVICE])?;
    done
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trace {
    Recent,
    Clipboard,
    Index,
}

impl Trace {
    pub const ALL: [(Trace, &str, &str); 3] = [
        (Trace::Recent, "Son açılan dosyalar", "Başlatıcıda ve dosya pencerelerinde görünen liste. Dosyalarınıza dokunulmaz. Programların kendi tuttuğu listeler kalır."),
        (Trace::Clipboard, "Pano geçmişi", "Kopyaladığınız yazılar ve resimler. Kopyalanmış parolalar da burada durabilir."),
        (Trace::Index, "Dosya arama dizini", "Dosyalarınızın adları ve içindeki sözcükler. Arama açıksa yeniden oluşur."),
    ];

    pub fn forget(self) -> Result<String> {
        let home = PathBuf::from(std::env::var_os("HOME").context("Ev klasörü bilinmiyor")?);
        let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or(home.join(".local/share"));
        match self {
            Trace::Recent => {
                let bus = zbus::blocking::Connection::session()?;
                // No name means every activity. A name that does not exist, such
                // as ":any", deletes nothing and is no error.
                let all = ("", 0i32, "everything");
                bus.call_method(
                    Some("org.kde.ActivityManager"),
                    "/ActivityManager/Resources/Scoring",
                    Some("org.kde.ActivityManager.ResourcesScoring"),
                    "DeleteRecentStats",
                    &all,
                )
                .context("Plasma listeyi silemedi")?;
                scrub_activities(&data.join("kactivitymanagerd/resources")).context("Liste silindi, eski kopyaları silinemedi")?;
                match fs::remove_file(data.join("recently-used.xbel")) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                    _ => {}
                }
                Ok("Son açılanlar listesi silindi".into())
            }
            Trace::Clipboard => {
                let bus = zbus::blocking::Connection::session()?;
                bus.call_method(Some("org.kde.klipper"), "/klipper", Some("org.kde.klipper.klipper"), "clearClipboardHistory", &())
                    .context("Pano geçmişi silinemedi")?;
                // The service answers before it has deleted the last row.
                std::thread::sleep(std::time::Duration::from_millis(500));
                scrub(&data.join("klipper/history3.sqlite")).context("Liste boşaltıldı, eski kopyaları silinemedi")?;
                Ok("Pano geçmişi silindi".into())
            }
            Trace::Index => {
                // "purge" starts the search again, so only where it is on.
                if succeeds("balooctl6", &["status"]) && Habits::now().index {
                    run("balooctl6", &["purge"])?;
                    return Ok("Dizin silindi, arama açık olduğu için yeniden oluşuyor".into());
                }
                match fs::remove_dir_all(data.join("baloo")) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                    _ => {}
                }
                Ok("Dosya arama dizini silindi".into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deleted_secret_is_gone_from_the_files() {
        let folder = std::env::temp_dir().join(format!("foxai-scrub-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("liste");
        // Left open and without a clean end, as by a running desktop.
        let make = "PRAGMA journal_mode=WAL; CREATE TABLE t (x); INSERT INTO t VALUES ('cokgizliparola');
DELETE FROM t; INSERT INTO t VALUES ('kalan');";
        let sql = [".dbconfig no_ckpt_on_close on", make];
        run("sqlite3", &["-init", "/dev/null", "-batch", "-bail", "-cmd", sql[0], file.to_str().unwrap(), sql[1]]).unwrap();
        let holds = |word: &str| {
            fs::read_dir(&folder).unwrap().any(|f| {
                let bytes = fs::read(f.unwrap().path()).unwrap();
                bytes.windows(word.len()).any(|w| w == word.as_bytes())
            })
        };
        assert!(holds("cokgizliparola"));
        scrub(&file).unwrap();
        let (secret, rest) = (holds("cokgizliparola"), holds("kalan"));
        fs::remove_dir_all(&folder).unwrap();
        assert!(!secret && rest);
    }
}
