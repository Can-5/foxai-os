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
}

pub const ICONS: [(u32, &str); 4] = [(32, "Küçük"), (40, "Orta"), (52, "Büyük"), (64, "Çok büyük")];

impl Default for Dock {
    fn default() -> Dock {
        Dock { icon: 40, hide: false, everywhere: true, count: false }
    }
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
        let mut d = Dock::parse(&fs::read_to_string(folder().join("ayar")).unwrap_or_default());
        // 0.3.0 kept this one in a file of its own.
        d.everywhere &= !folder().join("tek-ekran").exists();
        d
    }

    pub fn save(&self) -> Result<()> {
        write_atomic(&folder().join("ayar"), self.text().as_bytes())?;
        let _ = fs::remove_file(folder().join("tek-ekran"));
        Ok(())
    }

    fn text(&self) -> String {
        format!("simge={}\ngizlen={}\nbutun-ekranlar={}\nsure={}\n", self.icon, self.hide, self.everywhere, self.count)
    }

    /// Lines it does not know change nothing.
    fn parse(text: &str) -> Dock {
        let mut d = Dock::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let yes = value.trim() == "true";
            match key.trim() {
                "simge" => d.icon = value.trim().parse().unwrap_or(d.icon).clamp(24, 96),
                "gizlen" => d.hide = yes,
                "butun-ekranlar" => d.everywhere = yes,
                "sure" => d.count = yes,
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
    fn settings_round_trip() {
        let d = Dock { icon: 52, hide: true, everywhere: false, count: true };
        assert_eq!(Dock::parse(&d.text()), d);
        assert_eq!(Dock::parse(""), Dock::default());
        assert_eq!(Dock::parse("simge=9999\ngizlen=yes\nx\n=\n").icon, 96);
        assert_eq!(Dock::parse("simge=-1").icon, 40);
    }
}
