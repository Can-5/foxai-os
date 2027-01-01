//! Starting programs, each in a unit of its own under the user's systemd. So
//! they outlive the shell, and FoxAI Hello can show what each of them uses.

use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use foxai_update_core::apps::App;

pub fn start(app: &App, token: Option<&str>) {
    let mut command = Command::new("systemd-run");
    command.args(arguments(app, token)).stdin(Stdio::null());
    let name = app.name.clone();
    thread::spawn(move || {
        let why = match command.output() {
            Ok(o) if o.status.success() => return,
            Ok(o) => String::from_utf8_lossy(&o.stderr).trim().to_string(),
            Err(e) => e.to_string(),
        };
        eprintln!("{name} başlatılamadı: {why}");
        // Without this a click would seem to have done nothing.
        let title = format!("{name} başlatılamadı");
        let _ = Command::new("notify-send").args(["--app-name=FoxAI Shell", "--icon=dialog-error", "--", &title, &why]).status();
    });
}

fn arguments(app: &App, token: Option<&str>) -> Vec<String> {
    let moment = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut all: Vec<String> = ["--user", "--quiet", "--collect", "--slice=app.slice", "--property=Type=exec", "--property=ExitType=cgroup"].map(String::from).into();
    all.push(format!("--unit=app-{}@{moment:x}.service", unit_name(&app.id)));
    all.push(format!("--description={}", app.name));
    if let Some(t) = token {
        all.push(format!("--setenv=XDG_ACTIVATION_TOKEN={t}"));
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let folder = app.folder.clone().filter(|f| Path::new(f).is_dir()).unwrap_or(home);
    all.push(format!("--working-directory={folder}"));
    all.push("--".into());
    if app.terminal {
        all.extend(["konsole", "-e"].map(String::from));
    }
    // systemd would replace $NAME and ${NAME} in arguments.
    all.extend(app.command.iter().map(|a| a.replace('$', "$$")));
    all
}

/// As systemd-escape writes it.
fn unit_name(id: &str) -> String {
    id.bytes()
        .enumerate()
        .map(|(i, b)| match b {
            b'.' if i > 0 => ".".into(),
            b'_' | b':' => (b as char).to_string(),
            _ if b.is_ascii_alphanumeric() => (b as char).to_string(),
            _ => format!("\\x{b:02x}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_names_are_escaped() {
        assert_eq!(unit_name("org.kde.dolphin"), "org.kde.dolphin");
        assert_eq!(unit_name("google-chrome"), "google\\x2dchrome");
        assert_eq!(unit_name("a/../b@c"), "a\\x2f..\\x2fb\\x40c");
    }
}
