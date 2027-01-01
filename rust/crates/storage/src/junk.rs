//! Things that come back by themselves or that nobody uses any more.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use foxai_ui::bus::Ask;
use foxai_update_core::state::State;
use foxai_update_core::system::{STATE, run};
use foxai_update_core::tidy::{Junk, human, size_of};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Trash,
    Thumbnails,
    Runtimes,
    Systems,
    System(Junk),
}

pub struct Found {
    pub kind: Kind,
    pub size: u64,
    /// Where the size is not known beforehand.
    pub count: Option<usize>,
}

impl Found {
    pub fn any(&self) -> bool {
        // A few empty folders are nothing to clean.
        self.count.map_or(self.size > 100_000, |c| c > 0)
    }

    pub fn amount(&self) -> String {
        match self.count {
            _ if !self.any() => "temiz".into(),
            Some(n) => format!("{n} adet"),
            None => human(self.size),
        }
    }
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Trash => "Çöp kutusu",
            Kind::Thumbnails => "Önizleme resimleri",
            Kind::Runtimes => "Kullanılmayan Flatpak ortamları",
            Kind::Systems => "Eski sistemler",
            Kind::System(Junk::Packages) => "İndirilmiş paketler",
            Kind::System(Junk::Journal) => "Sistem günlüğü",
            Kind::System(Junk::Crashes) => "Çökme kayıtları",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Kind::Trash => "Ev klasöründen ve takılı disklerden çöpe attıklarınız.",
            Kind::Thumbnails => "Dosya yöneticisinin küçük resimleri. Gerektikçe yeniden yapılır.",
            Kind::Runtimes => "Hiçbir uygulamanın artık istemediği ortak parçalar.",
            Kind::Systems => "Çalışan sistem ve dönebileceğiniz son sağlıklı sistem kalır.",
            Kind::System(Junk::Packages) => "Kurulmuş güncellemelerin dosyaları. Gerekirse yeniden iner.",
            Kind::System(Junk::Journal) => "Eski kayıtlar silinir, son 100 MB kalır.",
            Kind::System(Junk::Crashes) => "Çöken programların bellek kopyaları. Yalnızca hata arayanlar kullanır.",
        }
    }

    pub fn action(self) -> &'static str {
        match self {
            Kind::Trash => "Çöpü boşalt",
            Kind::Thumbnails => "Resimleri sil",
            Kind::Runtimes => "Ortamları kaldır",
            Kind::Systems => "Eskileri sil",
            Kind::System(Junk::Packages) => "Paketleri sil",
            Kind::System(Junk::Journal) => "Günlüğü kısalt",
            Kind::System(Junk::Crashes) => "Kayıtları sil",
        }
    }

    pub fn warning(self) -> &'static str {
        match self {
            Kind::Trash => "Çöp kutusundaki dosyalar kalıcı olarak silinir. Takılı disklerin çöpü de boşalır.",
            Kind::Thumbnails => "Klasörler ilk açılışta biraz daha yavaş görünür.",
            Kind::Runtimes => "Uygulamalarınız ve verileri kalır.",
            Kind::Systems => "Daha eski sistemlere bir daha dönülemez.",
            Kind::System(Junk::Packages) => "Kurulu programlar etkilenmez.",
            Kind::System(Junk::Journal) => "Eski hataların nedeni sonradan aranamaz.",
            Kind::System(Junk::Crashes) => "Geçmiş çökmelerin nedeni sonradan aranamaz.",
        }
    }

    pub fn doing(self) -> &'static str {
        match self {
            Kind::Trash => "Çöp boşaltılıyor",
            Kind::Thumbnails => "Önizlemeler siliniyor",
            Kind::Runtimes => "Flatpak ortamları kaldırılıyor",
            Kind::Systems => "Eski sistemler siliniyor",
            Kind::System(_) => "Sistem dosyaları siliniyor",
        }
    }

    /// What the system service has to do.
    pub fn ask(self) -> Option<Ask> {
        match self {
            Kind::Systems => Some(Ask::Clean),
            Kind::System(j) => Some(Ask::Tidy(j.name())),
            _ => None,
        }
    }
}

/// How many the service would remove. Only it knows the next system, so this
/// may be one too many while another one than the running is chosen.
pub fn old_systems(running: &str) -> usize {
    State::load(Path::new(STATE)).map_or(0, |s| s.prunable(running, running).len())
}

pub fn find(home: &Path, old_systems: usize) -> Vec<Found> {
    let sized = |kind, size| Found { kind, size, count: None };
    let counted = |kind, n| Found { kind, size: 0, count: Some(n) };
    let mut all = vec![
        sized(Kind::Trash, size_of(&home.join(".local/share/Trash"))),
        sized(Kind::Thumbnails, size_of(&home.join(".cache/thumbnails"))),
    ];
    if let Some(n) = unused_runtimes() {
        all.push(counted(Kind::Runtimes, n));
    }
    all.push(counted(Kind::Systems, old_systems));
    all.extend(Junk::ALL.map(|(j, _)| sized(Kind::System(j), j.size())));
    all
}

/// Flatpak has no way to only ask, so it is answered "no". None without Flatpak.
fn unused_runtimes() -> Option<usize> {
    let mut child = Command::new("flatpak")
        .args(["uninstall", "--unused"])
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(b"n\nn\n");
    }
    let out = child.wait_with_output().ok()?;
    Some(count_lines(&String::from_utf8_lossy(&out.stdout)))
}

/// Lines such as " 1.   org.kde.Platform.Locale   6.9   r".
fn count_lines(text: &str) -> usize {
    text.lines()
        .filter_map(|l| l.trim_start().split_once('.'))
        .filter(|(n, rest)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && rest.starts_with([' ', '\t']))
        .count()
}

pub fn remove(kind: Kind, home: &Path) -> Result<String> {
    match kind {
        Kind::Trash => {
            run("gio", &["trash", "--empty"])?;
            Ok("Çöp kutusu boşaltıldı".into())
        }
        Kind::Thumbnails => {
            let folder = home.join(".cache/thumbnails");
            let size = size_of(&folder);
            // A link would lead to a place that is not ours to empty.
            if fs::symlink_metadata(&folder).is_ok_and(|m| m.is_dir()) {
                fs::remove_dir_all(&folder).with_context(|| folder.display().to_string())?;
            }
            Ok(format!("Önizlemeler silindi, {} açıldı", human(size)))
        }
        Kind::Runtimes => {
            run("flatpak", &["uninstall", "--unused", "--assumeyes", "--noninteractive"])?;
            Ok("Kullanılmayan Flatpak ortamları kaldırıldı".into())
        }
        Kind::Systems | Kind::System(_) => bail!("Bunu sistem servisi yapar"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flatpak_lists_are_counted() {
        let text = "\n        ID                       Branch   Op\n 1.     org.kde.Platform         6.9      r\n 2.\torg.kde.Platform.Locale 6.9 r\n\nProceed with these changes? [y/n]: n\n";
        assert_eq!(count_lines(text), 2);
        assert_eq!(count_lines("Nothing unused to uninstall\n"), 0);
    }

    #[test]
    fn a_linked_thumbnail_folder_is_left_alone() {
        let (home, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        fs::write(other.path().join("x"), "x").unwrap();
        fs::create_dir(home.path().join(".cache")).unwrap();
        std::os::unix::fs::symlink(other.path(), home.path().join(".cache/thumbnails")).unwrap();
        remove(Kind::Thumbnails, home.path()).unwrap();
        assert!(other.path().join("x").exists());
    }
}
