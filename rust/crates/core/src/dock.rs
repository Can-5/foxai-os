//! What the user set for the dock. FoxAI Style writes it, the dock reads it.

use std::fs;
use std::path::PathBuf;

use anyhow::Result;

use crate::state::write_atomic;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dock {
    /// Size of an icon in logical pixels.
    pub icon: u32,
    /// Leaves the screen until the pointer comes to its edge.
    pub hide: bool,
    /// On each screen, or only on the first.
    pub everywhere: bool,
    /// Counts for FoxAI Time which program is in front.
    pub count: bool,
    /// There is a dock at all. Without it Plasma's panel has the task bar.
    pub shown: bool,
    /// The island at the top of the screen.
    pub island: bool,
    /// The start board on the desktop, behind all windows.
    pub home: bool,
    pub mode: Mode,
}

/// What the computer is used for now. The shell holds what belongs to a mode,
/// so all of it ends with the mode, or with the shell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Normal,
    Game,
    Code,
    Laptop,
}

impl Mode {
    pub const ALL: [(Mode, &str, &str, &str); 4] = [
        (Mode::Normal, "normal", "Normal", "Plasma'nın kendi ayarları geçerlidir."),
        (Mode::Game, "oyun", "Oyun modu", "Bildirimler susar, ekran kararmaz, bilgisayar uyumaz. Performans profili olan bilgisayarlarda işlemci tam hızda çalışır."),
        (Mode::Code, "kodlama", "Kodlama modu", "Uzun derlemeler yarıda kalmasın diye bilgisayar kendiliğinden uyumaz. Ekran yine kararabilir."),
        (Mode::Laptop, "laptop", "Laptop modu", "Pil uzun gitsin diye işlemci tasarruf eder. Adada pil yüzdesi hep görünür."),
    ];

    pub fn name(self) -> &'static str {
        Mode::ALL.iter().find(|m| m.0 == self).map_or("", |m| m.1)
    }

    pub fn label(self) -> &'static str {
        Mode::ALL.iter().find(|m| m.0 == self).map_or("", |m| m.2)
    }

    pub fn parse(name: &str) -> Option<Mode> {
        Mode::ALL.iter().find(|m| m.1 == name).map(|m| m.0)
    }
}

pub const ICONS: [(u32, &str); 4] = [(32, "Küçük"), (40, "Orta"), (52, "Büyük"), (64, "Çok büyük")];

impl Default for Dock {
    fn default() -> Dock {
        Dock { icon: 40, hide: false, everywhere: true, count: false, shown: true, island: false, home: false, mode: Mode::Normal }
    }
}

/// What was answered in the installer. It holds for everyone who has not chosen
/// for themselves. Installations older than 0.6.0 have no such file.
const SYSTEM: &str = "/etc/foxai/masaustu";

pub fn asked_by_installer() -> bool {
    std::path::Path::new(SYSTEM).exists()
}

/// Until Plasma's panel stands, or half a minute. A window that is placed
/// before it ends up with its title under the panel.
pub fn wait_for_desktop() {
    let there = || {
        let bus = zbus::blocking::Connection::session().ok()?;
        zbus::blocking::fdo::DBusProxy::new(&bus).ok()?.name_has_owner("org.kde.plasmashell".try_into().ok()?).ok()
    };
    for _ in 0..30 {
        let found = there() == Some(true);
        std::thread::sleep(std::time::Duration::from_secs(if found { 3 } else { 1 }));
        if found {
            return;
        }
    }
}

/// `~/.config/foxai-shell`
pub fn folder() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    base.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")).join("foxai-shell")
}

impl Dock {
    pub fn load() -> Dock {
        let system = Dock::parse(Dock::default(), &fs::read_to_string(SYSTEM).unwrap_or_default());
        let mut d = Dock::parse(system, &fs::read_to_string(folder().join("ayar")).unwrap_or_default());
        // 0.3.0 kept this one in a file of its own.
        d.everywhere &= !folder().join("tek-ekran").exists();
        d
    }

    /// Saves what differs from `old` and leaves the rest as it is by now: the
    /// launcher, FoxAI Style and FoxAI Welcome may all be open.
    pub fn change(self, old: Dock) -> Result<()> {
        self.over(old, Dock::load()).save()
    }

    fn over(self, old: Dock, now: Dock) -> Dock {
        fn pick<T: PartialEq>(new: T, old: T, now: T) -> T {
            if new == old { now } else { new }
        }
        Dock {
            icon: pick(self.icon, old.icon, now.icon),
            hide: pick(self.hide, old.hide, now.hide),
            everywhere: pick(self.everywhere, old.everywhere, now.everywhere),
            count: pick(self.count, old.count, now.count),
            shown: pick(self.shown, old.shown, now.shown),
            island: pick(self.island, old.island, now.island),
            home: pick(self.home, old.home, now.home),
            mode: pick(self.mode, old.mode, now.mode),
        }
    }

    pub fn save(&self) -> Result<()> {
        write_atomic(&folder().join("ayar"), self.text().as_bytes())?;
        let _ = fs::remove_file(folder().join("tek-ekran"));
        Ok(())
    }

    fn text(&self) -> String {
        format!(
            "simge={}\ngizlen={}\nbutun-ekranlar={}\nsure={}\ngorunsun={}\nada={}\npano={}\nmod={}\n",
            self.icon, self.hide, self.everywhere, self.count, self.shown, self.island, self.home, self.mode.name()
        )
    }

    /// Lines it does not know change nothing.
    fn parse(mut d: Dock, text: &str) -> Dock {
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let yes = value.trim() == "true";
            match key.trim() {
                "simge" => d.icon = value.trim().parse().unwrap_or(d.icon).clamp(24, 96),
                "gizlen" => d.hide = yes,
                "butun-ekranlar" => d.everywhere = yes,
                "sure" => d.count = yes,
                "gorunsun" => d.shown = yes,
                "ada" => d.island = yes,
                "pano" => d.home = yes,
                "mod" => d.mode = Mode::parse(value.trim()).unwrap_or_default(),
                _ => {}
            }
        }
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_writes_only_what_it_changed() {
        let old = Dock::default();
        // Meanwhile the launcher began the game mode.
        let now = Dock { mode: Mode::Game, ..old };
        let new = Dock { island: true, ..old };
        assert_eq!(new.over(old, now), Dock { mode: Mode::Game, island: true, ..old });
    }

    #[test]
    fn settings_round_trip() {
        let d = Dock { icon: 52, hide: true, everywhere: false, count: true, shown: false, island: true, home: true, mode: Mode::Game };
        let parse = |text: &str| Dock::parse(Dock::default(), text);
        assert_eq!(parse(&d.text()), d);
        assert_eq!(parse(""), Dock::default());
        assert_eq!(parse("simge=9999\ngizlen=yes\nx\n=\n").icon, 96);
        assert_eq!(parse("simge=-1").icon, 40);
        // A file of an older version has neither: the dock stays.
        let old = parse("simge=40\nmod=yok\n");
        assert!(old.shown && !old.island && !old.home && old.mode == Mode::Normal);
    }

    #[test]
    fn the_installer_answers_until_the_user_chooses() {
        let system = Dock::parse(Dock::default(), "gorunsun=true\nada=true\npano=true\n");
        assert!(system.island && system.home);
        let user = Dock::parse(system, "ada=false\n");
        assert!(!user.island && user.home);
    }
}
