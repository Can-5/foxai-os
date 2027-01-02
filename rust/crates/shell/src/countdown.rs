//! A countdown from the launcher: "10 dk çay". One at a time, in memory only.

use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use foxai_update_core::apps::fold;

const LONGEST: Duration = Duration::from_secs(24 * 3600);

#[derive(Debug, Clone, PartialEq)]
pub struct Countdown {
    /// By the clock on the wall, so that sleep counts too.
    end: SystemTime,
    pub about: String,
}

impl Countdown {
    pub fn new(time: Duration, about: String) -> Countdown {
        Countdown { end: SystemTime::now() + time, about }
    }

    pub fn left(&self, now: SystemTime) -> Duration {
        self.end.duration_since(now).unwrap_or_default()
    }
}

/// 9:41 or 1:02:03. Rounded up, so that it ends with 0:00.
pub fn clock(left: Duration) -> String {
    let s = left.as_millis().div_ceil(1000) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// "10 dakika", "1 saat 30 dakika"
pub fn spoken(time: Duration) -> String {
    let s = time.as_secs();
    let all = [(s / 3600, "saat"), (s / 60 % 60, "dakika"), (s % 60, "saniye")];
    all.iter().filter(|p| p.0 > 0).map(|(n, unit)| format!("{n} {unit}")).collect::<Vec<_>>().join(" ")
}

/// A time and what it is for: "10 dk", "1 saat 30 dk fırın", "sayaç 5 dk".
pub fn wanted(text: &str) -> Option<(Duration, String)> {
    let mut words = text.split_whitespace().peekable();
    words.next_if(|w| matches!(fold(w).as_str(), "sayac" | "kronometre" | "timer"));
    let mut all = 0_u64;
    while let Some(word) = words.peek() {
        let word = fold(word);
        let end = word.find(|c: char| !c.is_ascii_digit()).unwrap_or(word.len());
        let Ok(number) = word[..end].parse::<u64>() else { break };
        words.next();
        // "10dk" and "10 dk"
        let unit = if end < word.len() { word[end..].to_string() } else { fold(words.next()?) };
        let factor = match unit.as_str() {
            "sn" | "saniye" => 1,
            "dk" | "dakika" => 60,
            "sa" | "saat" => 3600,
            _ => return None,
        };
        all = all.checked_add(number.checked_mul(factor)?)?;
    }
    let time = Duration::from_secs(all);
    let about: String = words.collect::<Vec<_>>().join(" ").chars().take(40).collect();
    (!time.is_zero() && time <= LONGEST).then_some((time, about))
}

/// Says that the time is over, also while the game mode keeps others quiet.
pub fn ring(about: &str) {
    let text = if about.is_empty() { "Süre doldu".to_string() } else { format!("Süre doldu: {about}") };
    std::thread::spawn(move || {
        let done = Command::new("notify-send")
            .args(["--app-name=FoxAI Shell", "--icon=alarm-symbolic", "--urgency=critical", "--hint=string:sound-name:alarm-clock-elapsed", "--", &text])
            .stdin(Stdio::null())
            .status();
        if !done.as_ref().is_ok_and(|s| s.success()) {
            eprintln!("Sayaç bildirilemedi: {done:?}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_understood() {
        let want = |t: &str| wanted(t).map(|(d, a)| (d.as_secs(), a));
        for (text, seconds, about) in [
            ("10 dk", 600, ""), ("10dk çay", 600, "çay"), ("1 saat 30 dakika", 5400, ""), ("sayaç 45 sn", 45, ""),
            ("Sayaç 5 DK Fırına bak", 300, "Fırına bak"), ("24 saat", 86400, ""), ("2 dk 3 sn", 123, ""),
        ] {
            assert_eq!(want(text), Some((seconds, about.into())), "{text}");
        }
        for text in ["", "10", "dk", "0 dk", "25 saat", "10 km", "sayaç", "firefox", "-5 dk", "99999999999999999999 dk", "9999999999999999999 saat", "10 elma", "ı0 dk"] {
            assert_eq!(want(text), None, "{text}");
        }
    }

    #[test]
    fn the_time_that_is_left() {
        let s = Duration::from_secs;
        assert_eq!((clock(s(581)).as_str(), clock(s(3723)).as_str(), clock(s(0)).as_str()), ("9:41", "1:02:03", "0:00"));
        assert_eq!(clock(Duration::from_millis(9001)), "0:10");
        assert_eq!((spoken(s(5400)).as_str(), spoken(s(45)).as_str()), ("1 saat 30 dakika", "45 saniye"));
        let c = Countdown::new(s(60), String::new());
        assert_eq!(c.left(c.end + s(5)), Duration::ZERO);
        assert_eq!(c.left(c.end - s(5)), s(5));
    }
}
