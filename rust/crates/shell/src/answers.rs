//! What the launcher knows besides applications: sums, units, pages of the
//! system settings and files of the user.

use std::cmp::Reverse;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use foxai_update_core::apps::{self, App};
use foxai_update_core::dock::Mode;

use crate::countdown::{clock, spoken, wanted};

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Copy(String),
    Start(App),
    Mode(Mode),
    Count(Duration, String),
    StopCount,
}

/// One line above the applications.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub text: String,
    /// What Enter does.
    pub hint: String,
    pub icon: String,
    pub act: Act,
}

/// Answers that need no search. `left`: what a countdown still has.
pub fn at_once(text: &str, settings: &[App], left: Option<Duration>) -> Vec<Answer> {
    let mut all = vec![];
    let result = convert(text).or_else(|| sum(text));
    // "2 saat dk" asks for minutes.
    if let Some((time, about)) = wanted(text).filter(|_| result.is_none()) {
        all.push(Answer {
            text: format!("{} geri say{}", spoken(time), if about.is_empty() { String::new() } else { format!(": {about}") }),
            hint: if left.is_some() { "Çalışan sayacın yerine" } else { "Enter başlatır" }.into(),
            icon: "chronometer".into(),
            act: Act::Count(time, about),
        });
    }
    if let Some(left) = left.filter(|_| text.trim().chars().count() >= 3 && "sayaci durdur".starts_with(&apps::fold(text.trim()))) {
        all.push(Answer {
            text: format!("Sayacı durdur ({} kaldı)", clock(left)),
            hint: "Hemen yapılır".into(),
            icon: "chronometer-pause".into(),
            act: Act::StopCount,
        });
    }
    if let Some(result) = result {
        all.push(Answer {
            text: format!("= {result}"),
            hint: "Enter kopyalar".into(),
            icon: "accessories-calculator".into(),
            // Without the separators, so that other programs can read it.
            act: Act::Copy(result.replace('.', "")),
        });
    }
    all.extend(signs(text).into_iter().map(|(sign, name)| Answer {
        text: format!("{sign}  {name}"),
        hint: "Enter kopyalar".into(),
        icon: "accessories-character-map".into(),
        act: Act::Copy(sign.into()),
    }));
    if let Some((name, icon, command, _)) = order(text) {
        all.push(Answer {
            text: (*name).into(),
            hint: if *icon == "system-lock-screen" || *icon == "system-suspend" { "Hemen yapılır" } else { "Önce sorulur" }.into(),
            icon: (*icon).into(),
            act: Act::Start(App::own("org.foxai.Shell.order", name, command.iter().map(|c| c.to_string()).collect())),
        });
    }
    all.extend(modes(text).into_iter().map(|mode| Answer {
        text: if mode == Mode::Normal { "Normal moda dön".into() } else { format!("{} geç", mode.label().replace("modu", "moduna")) },
        hint: "Hemen yapılır".into(),
        icon: "preferences-system-performance".into(),
        act: Act::Mode(mode),
    }));
    if text.trim().chars().count() >= 2 {
        all.extend(apps::search(settings, text).into_iter().take(2).filter_map(|i| settings.get(i)).map(|a| Answer {
            text: a.name.clone(),
            hint: "Sistem ayarı".into(),
            icon: a.icon.clone(),
            act: Act::Start(a.clone()),
        }));
    }
    all
}

const PROMPT: [&str; 6] = ["busctl", "--user", "call", "org.kde.LogoutPrompt", "/LogoutPrompt", "org.kde.LogoutPrompt"];
const fn prompt(what: &'static str) -> [&'static str; 7] {
    [PROMPT[0], PROMPT[1], PROMPT[2], PROMPT[3], PROMPT[4], PROMPT[5], what]
}
const OFF: [&str; 7] = prompt("promptShutDown");
const AGAIN: [&str; 7] = prompt("promptReboot");
const LEAVE: [&str; 7] = prompt("promptLogout");

/// Name, icon, command and the words for it. Plasma itself asks before it
/// closes anything, so a slip of the finger loses no work.
type Order = (&'static str, &'static str, &'static [&'static str], &'static [&'static str]);
const ORDERS: [Order; 5] = [
    ("Bilgisayarı kapat", "system-shutdown", &OFF, &["kapat", "bilgisayari kapat", "shutdown", "poweroff"]),
    ("Yeniden başlat", "system-reboot", &AGAIN, &["yeniden baslat", "bastan baslat", "restart", "reboot"]),
    ("Oturumu kapat", "system-log-out", &LEAVE, &["oturumu kapat", "cikis yap", "logout"]),
    ("Ekranı kilitle", "system-lock-screen", &["loginctl", "lock-session"], &["kilitle", "ekrani kilitle", "lock"]),
    ("Uyku", "system-suspend", &["systemctl", "suspend"], &["uyku", "uyut", "uykuya al", "sleep", "suspend"]),
];

/// From the fourth letter on, so that "ka" does not offer to switch off.
fn order(text: &str) -> Option<&'static Order> {
    let text = apps::fold(text.trim());
    (text.chars().count() >= 4).then(|| ORDERS.iter().find(|o| o.3.iter().any(|w| w.starts_with(&text))))?
}

/// "oyun modu" and the like. The word alone could be a program or a file.
fn modes(text: &str) -> Option<Mode> {
    let text = apps::fold(text.trim());
    let (which, rest) = text.split_once(' ')?;
    (!rest.is_empty() && ["modu", "moduna gec", "moda don"].iter().any(|w| w.starts_with(rest))).then(|| Mode::parse(which))?
}

/// Signs that are hard to find on a keyboard, with their words as `fold`
/// leaves them.
const SIGNS: [(&str, &str); 45] = [
    ("₺", "lira"), ("€", "euro avro"), ("$", "dolar"), ("£", "sterlin"), ("¥", "yen"), ("°", "derece"), ("±", "arti eksi"),
    ("×", "carpi"), ("÷", "bolu"), ("≈", "yaklasik"), ("≠", "esit degil"), ("≤", "kucuk esit"), ("≥", "buyuk esit"), ("∞", "sonsuz"),
    ("√", "karekok"), ("π", "pi sayisi"), ("²", "kare"), ("³", "kup"), ("½", "yarim"), ("¼", "ceyrek"), ("‰", "binde"),
    ("→", "sag ok"), ("←", "sol ok"), ("↑", "yukari ok"), ("↓", "asagi ok"), ("✓", "tik onay"), ("✗", "carpi isareti"),
    ("•", "madde isareti"), ("…", "uc nokta"), ("–", "kisa cizgi"), ("—", "uzun cizgi"), ("«", "sol tirnak"), ("»", "sag tirnak"),
    ("©", "telif"), ("®", "tescilli"), ("™", "ticari marka"), ("§", "paragraf"), ("☎", "telefon"), ("★", "yildiz"), ("♥", "kalp"),
    ("☀", "gunes"), ("☁", "bulut"), ("♪", "nota"), ("😀", "gulen yuz"), ("👍", "begeni"),
];

/// The signs whose words all begin with what was written, at most three.
fn signs(text: &str) -> Vec<(&'static str, &'static str)> {
    let text = apps::fold(text.trim());
    if text.chars().count() < 3 {
        return vec![];
    }
    let fits = |words: &str| text.split_whitespace().all(|t| words.split(' ').any(|w| w.starts_with(t)));
    SIGNS.iter().filter(|(_, words)| fits(words)).take(3).copied().collect()
}

pub fn of_file(path: &Path, home: &Path) -> Answer {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let folder = path.parent().and_then(|p| p.strip_prefix(home).ok()).map(|p| p.display().to_string()).unwrap_or_default();
    Answer {
        hint: if folder.is_empty() { "Ev klasörü".into() } else { folder },
        icon: if path.is_dir() { "folder" } else { "text-x-generic" }.into(),
        act: Act::Start(App::own("org.foxai.Shell.file", &name, vec!["xdg-open".into(), path.to_string_lossy().into_owned()])),
        text: name,
    }
}

/// Files and folders whose names contain all words, the best first. Ends when
/// `current` moves on from `mine`, and in any case after a moment.
pub fn files(home: &Path, text: &str, most: usize, current: &Arc<AtomicU64>, mine: u64) -> Vec<PathBuf> {
    // Whoever still types would only make this start over and over.
    std::thread::sleep(Duration::from_millis(120));
    let text = apps::fold(text.trim());
    let words: Vec<&str> = text.split_whitespace().collect();
    if text.chars().count() < 3 {
        return vec![];
    }
    let end = Instant::now() + Duration::from_millis(1500);
    let mut found: Vec<(u8, usize, Reverse<std::time::SystemTime>, PathBuf)> = vec![];
    // Near folders first: what a person looks for is seldom deep down.
    let mut open = std::collections::VecDeque::from([(home.to_path_buf(), 0)]);
    while let Some((dir, depth)) = open.pop_front() {
        if current.load(Ordering::Relaxed) != mine || Instant::now() > end {
            break;
        }
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name();
            let Some(name) = name.to_str().filter(|n| !n.starts_with('.')) else { continue };
            let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
            if is_dir && depth < 12 && !matches!(name, "node_modules" | "target" | "__pycache__") {
                open.push_back((e.path(), depth + 1));
            }
            let low = apps::fold(name);
            if !words.iter().all(|w| low.contains(w)) {
                continue;
            }
            let rank = match () {
                _ if low.starts_with(&text) => 0,
                _ if low.contains(&text) => 1,
                _ => 2,
            };
            let time = e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            found.push((rank, depth, Reverse(time), e.path()));
        }
    }
    found.sort();
    found.into_iter().take(most).map(|f| f.3).collect()
}

/// Length, weight and so on, each with its value in the first unit's terms.
/// Words are written the way `fold` leaves them.
const UNITS: [&[(&[&str], f64)]; 6] = [
    &[(&["m", "metre"], 1.0), (&["km", "kilometre"], 1000.0), (&["cm", "santimetre", "santim"], 0.01), (&["mm", "milimetre"], 0.001),
      (&["mil", "mi", "mile", "miles"], 1609.344), (&["inc", "in", "inch", "\""], 0.0254), (&["ft", "fit", "feet", "foot"], 0.3048), (&["yd", "yarda", "yard"], 0.9144)],
    &[(&["g", "gr", "gram"], 1.0), (&["kg", "kilo", "kilogram"], 1000.0), (&["mg", "miligram"], 0.001), (&["ton"], 1e6),
      (&["lb", "lbs", "libre", "pound"], 453.59237), (&["oz", "ons", "ounce"], 28.349523125)],
    &[(&["l", "lt", "litre"], 1.0), (&["ml", "mililitre"], 0.001), (&["cl"], 0.01), (&["galon", "gal", "gallon"], 3.785411784)],
    &[(&["sn", "saniye", "s"], 1.0), (&["dk", "dakika", "min"], 60.0), (&["sa", "saat", "h"], 3600.0), (&["gun"], 86400.0), (&["hafta"], 604800.0)],
    &[(&["b", "bayt", "byte"], 1.0), (&["kb"], 1e3), (&["mb"], 1e6), (&["gb"], 1e9), (&["tb"], 1e12),
      (&["kib"], 1024.0), (&["mib"], 1048576.0), (&["gib"], 1073741824.0), (&["tib"], 1099511627776.0)],
    &[(&["km/s", "km/h", "kmh", "kmsa"], 1.0), (&["m/s"], 3.6), (&["mph"], 1.609344), (&["knot", "kn"], 1.852)],
];

/// "5 km mil", "5 km kaç mil", "100 f c".
fn convert(text: &str) -> Option<String> {
    let text = apps::fold(text.trim());
    let at = text.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | ' ')))?;
    let value = number(text[..at].trim().strip_prefix('-').unwrap_or(text[..at].trim()).trim())?;
    let value = if text.starts_with('-') { -value } else { value };
    let mut words = text[at..].split_whitespace().filter(|w| !matches!(*w, "kac" | "ne" | "kadar" | "eder" | "=" | "to" | "?"));
    let (from, to) = (words.next()?, words.next()?);
    if words.next().is_some() {
        return None;
    }
    let degrees = |u: &str| match u {
        "c" | "°c" | "santigrat" | "celsius" => Some('c'),
        "f" | "°f" | "fahrenhayt" | "fahrenheit" => Some('f'),
        "k" | "kelvin" => Some('k'),
        _ => None,
    };
    if let (Some(a), Some(b)) = (degrees(from), degrees(to)) {
        let c = match a {
            'f' => (value - 32.0) / 1.8,
            'k' => value - 273.15,
            _ => value,
        };
        let out = match b {
            'f' => c * 1.8 + 32.0,
            'k' => c + 273.15,
            _ => c,
        };
        // Nothing is colder than that.
        return (c >= -273.15).then_some(out).and_then(|v| written(v, 10)).map(|n| format!("{n} {}", if b == 'k' { "K".into() } else { format!("°{}", b.to_ascii_uppercase()) }));
    }
    UNITS.iter().find_map(|kind| {
        let find = |u: &str| kind.iter().find(|(names, _)| names.contains(&u)).map(|(_, v)| *v);
        written(value * find(from)? / find(to)?, 10).map(|n| format!("{n} {to}"))
    })
}

/// A sum, if the text is one. A lone number is none.
fn sum(text: &str) -> Option<String> {
    let text = text.trim().trim_start_matches('=').trim_end_matches('=').trim();
    if !text.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let mut p = Parser { rest: text.chars().filter(|c| !c.is_whitespace()).collect(), at: 0, worked: false };
    let value = p.add()?;
    (p.at == p.rest.len() && p.worked).then(|| written(value.0, 15))?
}

struct Parser {
    rest: Vec<char>,
    at: usize,
    /// Something was calculated.
    worked: bool,
}

impl Parser {
    fn take(&mut self, signs: &[char]) -> Option<char> {
        let c = *self.rest.get(self.at).filter(|c| signs.contains(c))?;
        self.at += 1;
        Some(c)
    }

    /// The value, and whether it was written as a bare percentage.
    fn add(&mut self) -> Option<(f64, bool)> {
        let (mut left, mut percent) = self.multiply()?;
        while let Some(sign) = self.take(&['+', '-', '−']) {
            let (right, of_left) = self.multiply()?;
            // 200+18% means 236, as on a pocket calculator.
            let right = if of_left { left * right } else { right };
            left = if sign == '+' { left + right } else { left - right };
            percent = false;
            self.worked = true;
        }
        Some((left, percent))
    }

    fn multiply(&mut self) -> Option<(f64, bool)> {
        let (mut left, mut percent) = self.sign()?;
        while let Some(sign) = self.take(&['*', 'x', 'X', '×', '·', '/', '÷', ':']) {
            let right = self.sign()?.0;
            left = if matches!(sign, '/' | '÷' | ':') { left / right } else { left * right };
            percent = false;
            self.worked = true;
        }
        Some((left, percent))
    }

    fn sign(&mut self) -> Option<(f64, bool)> {
        if self.take(&['-', '−']).is_some() {
            return self.sign().map(|(v, p)| (-v, p));
        }
        let base = self.part()?;
        if self.take(&['^']).is_some() {
            self.worked = true;
            return Some((base.0.powf(self.sign()?.0), false));
        }
        Some(base)
    }

    fn part(&mut self) -> Option<(f64, bool)> {
        // Turkish writes the sign in front: %18.
        if self.take(&['%']).is_some() {
            self.worked = true;
            return Some((self.part()?.0 / 100.0, true));
        }
        let value = if self.take(&['√']).is_some() {
            self.worked = true;
            self.part()?.0.sqrt()
        } else if self.take(&['(']).is_some() {
            let inner = self.add()?.0;
            self.take(&[')'])?;
            inner
        } else {
            let start = self.at;
            while self.rest.get(self.at).is_some_and(|c| c.is_ascii_digit() || matches!(c, '.' | ',')) {
                self.at += 1;
            }
            number(&self.rest[start..self.at].iter().collect::<String>())?
        };
        if self.take(&['%']).is_some() {
            self.worked = true;
            return Some((value / 100.0, true));
        }
        Some((value, false))
    }
}

/// Turkish numbers: a comma before the fraction, points between thousands. A
/// point that cannot stand between thousands is read as a comma: 3.5.
fn number(text: &str) -> Option<f64> {
    if !text.contains(|c: char| c.is_ascii_digit()) || text.contains('-') || text.matches(',').count() > 1 {
        return None;
    }
    let (whole, part) = text.split_once(',').map_or((text, None), |(w, p)| (w, Some(p)));
    let groups: Vec<&str> = whole.split('.').collect();
    let thousands = groups.len() > 1
        && (1..=3).contains(&groups[0].len())
        && !groups[0].starts_with('0')
        && groups[1..].iter().all(|g| g.len() == 3);
    let plain = match part {
        Some(p) if groups.len() == 1 || thousands => format!("{}.{p}", groups.concat()),
        None if thousands => groups.concat(),
        None if groups.len() <= 2 => whole.to_string(),
        _ => return None,
    };
    if plain == "." { None } else { plain.parse().ok() }
}

/// As people write it here: 1.234,5, with so many digits that count. None for
/// what is no number.
fn written(value: f64, digits: usize) -> Option<String> {
    if !value.is_finite() || value.abs() >= 1e15 {
        return None;
    }
    // More than fifteen would show what binary fractions add at the end.
    let whole_digits = if value.abs() < 1.0 { 0 } else { value.abs().log10() as usize + 1 };
    let places = match value.abs() {
        v if v != 0.0 && v < 1e-3 => 15,
        _ => digits.saturating_sub(whole_digits).clamp(0, 10),
    };
    let text = format!("{value:.places$}");
    // Better no answer than a wrong zero.
    if value != 0.0 && !text.contains(|c: char| matches!(c, '1'..='9')) {
        return None;
    }
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    let (minus, text) = text.strip_prefix('-').map_or(("", text), |t| ("-", t));
    let (whole, part) = text.split_once('.').unwrap_or((text, ""));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    if !part.is_empty() {
        out = format!("{out},{part}");
    }
    Some(if out == "0" { out } else { format!("{minus}{out}") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums() {
        for (text, want) in [
            ("2+3*4", "14"), ("(2+3)*4", "20"), ("2^3^2", "512"), ("-2^2", "-4"), ("10/4", "2,5"), ("1,5 + 1.5", "3"),
            ("1.250,50 x 2", "2.501"), ("1.000+1", "1.001"), ("200+18%", "236"), ("200+%18", "236"), ("200*18%", "36"), ("%18*200", "36"),
            ("0,1+0,2", "0,3"), ("12 × 12 =", "144"), ("√16+1", "5"), ("1/3", "0,3333333333"), ("-5--3", "-2"), ("5-5", "0"),
            ("0.125*8", "1"), ("1000000*3", "3.000.000"), ("1/8000", "0,000125"), ("123456789012*0,01", "1.234.567.890,12"), ("99999999999*1,5", "149.999.999.998,5"),
            ("12345678901,25+1", "12.345.678.902,25"), ("2^0,5", "1,4142135624"), ("1,1*1,1", "1,21"),
        ] {
            assert_eq!(sum(text).as_deref(), Some(want), "{text}");
        }
    }

    #[test]
    fn what_is_no_sum_gets_no_answer() {
        for text in ["", "5", "3,5", "firefox", "7zip", "2+", "1/0", "(2+3", "2+3)", "1,2,3+1", "..+1", "9^999", "c++", "1.2.3+1", "-", "%", "1/10^16"] {
            assert_eq!(sum(text), None, "{text}");
        }
        assert_eq!(sum(&"(".repeat(64)), None);
        assert_eq!(sum(&format!("{}1", "-".repeat(63))), None);
    }

    #[test]
    fn units() {
        for (text, want) in [
            ("5 km mil", "3,106855961 mil"), ("5km kaç m", "5.000 m"), ("100 f c", "37,77777778 °C"), ("-40 c f", "-40 °F"), ("0 c k", "273,15 K"),
            ("2 saat dk", "120 dk"), ("3 gün saat", "72 saat"), ("1 gib mb", "1.073,741824 mb"), ("72 kg lb kaç", "158,7328288 lb"), ("1,5 İNÇ cm", "3,81 cm"),
        ] {
            assert_eq!(convert(text).as_deref(), Some(want), "{text}");
        }
        for text in ["5 km", "5 km kg", "km mil", "5 elma armut", "5 km mil m", "", "-500 c k", "--5 c f"] {
            assert_eq!(convert(text), None, "{text}");
        }
    }

    #[test]
    fn a_copied_result_has_no_separators() {
        let all = at_once("1000*1000,5", &[], None);
        assert_eq!((all[0].text.as_str(), &all[0].act), ("= 1.000.500", &Act::Copy("1000500".into())));
    }

    #[test]
    fn a_countdown_is_offered_and_can_be_stopped() {
        let acts = |t: &str, left| at_once(t, &[], left).into_iter().map(|a| a.act).collect::<Vec<_>>();
        let minutes = |n: u64| Duration::from_secs(n * 60);
        assert_eq!(acts("10 dk çay", None), [Act::Count(minutes(10), "çay".into())]);
        assert_eq!(acts("2 saat dk", None), [Act::Copy("120 dk".into())]);
        assert_eq!(acts("sayaç", Some(minutes(1))), [Act::StopCount]);
        assert!(acts("sayaç", None).is_empty() && acts("sa", Some(minutes(1))).is_empty());
    }

    #[test]
    fn orders_need_a_clear_word() {
        let name = |t: &str| order(t).map(|o| o.0);
        assert_eq!(name("Kapat"), Some("Bilgisayarı kapat"));
        assert_eq!(name("yeniden başlat"), Some("Yeniden başlat"));
        assert_eq!(name("KİLİTLE"), Some("Ekranı kilitle"));
        assert_eq!(name("oturumu"), Some("Oturumu kapat"));
        for text in ["", "ka", "kap", "kapatma", "firefox", "uy"] {
            assert_eq!(name(text), None, "{text}");
        }
        // Nothing that ends a session may run without Plasma's question.
        assert!(ORDERS[..3].iter().all(|o| o.2[3] == "org.kde.LogoutPrompt" && o.2[6].starts_with("prompt")));
    }

    #[test]
    fn modes_need_both_words() {
        assert_eq!((modes("oyun mod"), modes("Normal moda dön"), modes("laptop modu")), (Some(Mode::Game), Some(Mode::Normal), Some(Mode::Laptop)));
        assert!([modes("oyun"), modes("oyun "), modes("oyun klasörü"), modes("uçak modu")].iter().all(Option::is_none));
    }

    #[test]
    fn signs_are_found_by_their_words() {
        let find = |t: &str| signs(t).iter().map(|s| s.0).collect::<String>();
        assert_eq!((find("derece").as_str(), find("sağ ok").as_str(), find("lira").as_str()), ("°", "→", "₺"));
        assert!(find("ok").is_empty() && find("firefox").is_empty());
        assert!(SIGNS.iter().all(|(_, w)| *w == apps::fold(w)));
        assert_eq!(at_once("derece", &[], None)[0].act, Act::Copy("°".into()));
    }

    #[test]
    fn files_are_found_by_all_words_and_near_ones_come_first() {
        let dir = tempfile::tempdir().unwrap();
        for f in ["Belgeler/derin", "node_modules", ".gizli"] {
            std::fs::create_dir_all(dir.path().join(f)).unwrap();
        }
        for f in ["Belgeler/derin/Fatura Ocak.pdf", "Belgeler/Ocak ayı faturası.pdf", "node_modules/fatura ocak.js", ".gizli/fatura ocak", "Ödev.txt"] {
            std::fs::write(dir.path().join(f), "").unwrap();
        }
        let now = Arc::new(AtomicU64::new(1));
        let names = |t: &str| files(dir.path(), t, 5, &now, 1).iter().map(|p| p.file_name().unwrap().to_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(names("fatura ocak"), ["Fatura Ocak.pdf", "Ocak ayı faturası.pdf"]);
        assert_eq!(names("odev"), ["Ödev.txt"]);
        assert!(names("od").is_empty());
        assert!(files(dir.path(), "odev", 5, &now, 0).is_empty());
    }
}
