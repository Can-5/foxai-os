//! Sets of programs that the installer leaves out to save room, brought or
//! removed in one step. The lists are fixed: nobody can name other packages.

use anyhow::{Context, Result, bail};

use crate::system::{lock, run, succeeds};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Office,
    Code,
    Game,
    Keys,
    Own,
}

impl Part {
    /// Part, name, title, what it is for, and roughly the room it takes.
    pub const ALL: [(Part, &str, &str, &str, &str); 5] = [
        (Part::Office, "ofis", "Ofis programları", "LibreOffice: yazı, tablo ve sunum", "yaklaşık 450 MB"),
        (Part::Code, "kodlama", "Kodlama araçları", "git, gcc, cmake, gdb, podman ve toolbox", "yaklaşık 450 MB"),
        (Part::Game, "oyun", "Oyun araçları", "GameMode, MangoHud ve gamescope", "yaklaşık 20 MB"),
        (Part::Keys, "klavye", "Mekanik klavye sesi", "MechKeys: yazarken mekanik klavye sesi çıkarır", "yaklaşık 10 MB"),
        (Part::Own, "uygulamalar", "FoxAI uygulamaları", "Evrak, Tutanak, Kroki, Buyur, SoundNest, TextForge ve Tezgâh", "yaklaşık 90 MB"),
    ];

    pub fn parse(name: &str) -> Result<Part> {
        match Part::ALL.iter().find(|p| p.1 == name) {
            Some(p) => Ok(p.0),
            None => bail!("'{name}' diye bir parça yok ({})", Part::ALL.map(|p| p.1).join(", ")),
        }
    }

    pub fn name(self) -> &'static str {
        Part::ALL.iter().find(|p| p.0 == self).map_or("", |p| p.1)
    }

    fn title(self) -> &'static str {
        Part::ALL.iter().find(|p| p.0 == self).map_or("", |p| p.2)
    }

    fn packages(self) -> &'static [&'static str] {
        match self {
            Part::Office => &["libreoffice-writer", "libreoffice-calc", "libreoffice-impress", "libreoffice-langpack-tr"],
            Part::Code => &["git", "gcc", "gcc-c++", "make", "cmake", "gdb", "podman", "toolbox"],
            Part::Game => &["gamemode", "mangohud", "gamescope"],
            Part::Keys => &["foxai-mechkeys"],
            Part::Own => &["foxai-evrak", "foxai-tutanak", "foxai-kroki", "foxai-tezgah", "foxai-buyur", "foxai-soundnest", "foxai-textforge"],
        }
    }

    /// All of it is there.
    pub fn installed(self) -> bool {
        let mut args = vec!["-q"];
        args.extend(self.packages());
        succeeds("rpm", &args)
    }

    /// Installs or removes the set in the running system, as the store does.
    /// An update that was prepared before goes stale with it.
    pub fn set(self, on: bool) -> Result<String> {
        let _lock = lock()?;
        let mut there: Vec<&str> = self.packages().iter().copied().filter(|p| succeeds("rpm", &["-q", p])).collect();
        // Older installations have all of LibreOffice. Its other parts would
        // keep the large common one.
        if self == Part::Office && !there.is_empty() {
            there.push("libreoffice*");
        }
        let args: Vec<&str> = if on {
            ["-y", "install"].into_iter().chain(self.packages().iter().copied()).collect()
        } else {
            if there.is_empty() {
                return Ok("Zaten kurulu değil".into());
            }
            ["-y", "remove"].into_iter().chain(there).collect()
        };
        run("dnf5", &args).with_context(|| format!("{} {}", self.title(), if on { "kurulamadı" } else { "kaldırılamadı" }))?;
        if self.installed() != on {
            bail!("DNF bitti ama {} {}", self.title(), if on { "kurulmadı" } else { "duruyor" });
        }
        Ok(format!("{} {}", self.title(), if on { "kuruldu" } else { "kaldırıldı" }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_nothing_else_is_taken() {
        for (p, name, ..) in Part::ALL {
            assert_eq!(Part::parse(name).unwrap(), p);
            assert_eq!(p.name(), name);
            assert!(p.packages().iter().all(|n| !n.starts_with('-') && !n.contains([' ', '*', '/'])));
        }
        for bad in ["", "bash", "--help", "ofis "] {
            assert!(Part::parse(bad).is_err(), "{bad}");
        }
    }
}
