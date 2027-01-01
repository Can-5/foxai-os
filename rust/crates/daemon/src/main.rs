//! `foxai-updated`: lets a window without rights ask for updates.
//!
//! D-Bus starts it on the first call and it leaves when nobody needs it, so it
//! costs no memory between uses. It decides nothing about updates itself: it
//! asks polkit, then runs `foxai-update`.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use foxai_update_core::report::{BUS_NAME, BUS_PATH, Report};
use zbus::blocking::{Connection, connection};
use zbus::message::Header;
use zbus::zvariant::Value;
use zbus::{fdo, interface};

const TOOL: &str = "/usr/bin/foxai-update";
const IDLE: Duration = Duration::from_secs(60);

struct Shared {
    /// One job at a time.
    working: AtomicBool,
    /// Calls that wait for a password.
    asking: AtomicU32,
    start: Instant,
    /// Milliseconds after `start` of the last sign of life.
    last_use: AtomicU64,
    bus: OnceLock<Connection>,
}

impl Shared {
    fn touch(&self) {
        self.last_use.store(self.start.elapsed().as_millis() as u64, Ordering::Relaxed);
    }

    fn idle_for(&self) -> Duration {
        self.start.elapsed() - Duration::from_millis(self.last_use.load(Ordering::Relaxed))
    }

    fn emit(&self, signal: &str, body: &(impl zbus::export::serde::Serialize + zbus::zvariant::DynamicType)) {
        if let Some(bus) = self.bus.get()
            && let Err(e) = bus.emit_signal(None::<&str>, BUS_PATH, BUS_NAME, signal, body)
        {
            eprintln!("Sinyal gönderilemedi: {e}");
        }
    }
}

/// Keeps the service alive while somebody types a password, also when the call
/// ends early.
struct Asking<'a>(&'a Shared);

impl Asking<'_> {
    fn new(shared: &Shared) -> Asking<'_> {
        shared.asking.fetch_add(1, Ordering::AcqRel);
        Asking(shared)
    }
}

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        self.0.touch();
        self.0.asking.fetch_sub(1, Ordering::AcqRel);
    }
}

struct Service(Arc<Shared>);

#[interface(name = "org.foxai.Update1")]
impl Service {
    /// Open to everyone: versions and history, nothing private.
    fn get_report(&self) -> fdo::Result<String> {
        self.0.touch();
        let report = Report::collect().map_err(|e| fdo::Error::Failed(format!("{e:#}")))?;
        serde_json::to_string(&report).map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    #[zbus(property)]
    fn working(&self) -> bool {
        self.0.working.load(Ordering::Acquire)
    }

    async fn check(&self, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        self.job("org.foxai.update.check", &["denetle"], &h, c).await
    }

    async fn prepare(&self, force: bool, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        let args: &[&str] = if force { &["hazirla", "--zorla"] } else { &["hazirla"] };
        self.job("org.foxai.update.prepare", args, &h, c).await
    }

    async fn rollback(&self, id: &str, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        // The tool checks that it exists; here it only must not look like an option.
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit() || b == b'-') || id.starts_with('-') {
            return Err(fdo::Error::InvalidArgs("Geçersiz kurulum adı".into()));
        }
        self.job("org.foxai.update.rollback", &["geri-al", id], &h, c).await
    }

    async fn clean(&self, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        self.job("org.foxai.update.prepare", &["temizle"], &h, c).await
    }

    async fn set_channel(&self, name: &str, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        let channel = foxai_update_core::channel::Channel::parse(name).map_err(invalid)?;
        self.job("org.foxai.update.configure", &["kanal", channel.name()], &h, c).await
    }

    async fn set_mode(&self, name: &str, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        let mode = foxai_update_core::policy::Mode::parse(name).map_err(invalid)?;
        self.job("org.foxai.update.configure", &["kip", mode.name()], &h, c).await
    }

    async fn pause(&self, days: u32, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        self.job("org.foxai.update.configure", &["duraklat", &days.to_string()], &h, c).await
    }

    /// "nvidia" or "nouveau", into the next system.
    async fn set_driver(&self, name: &str, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        let wish = foxai_update_core::driver::Wish::parse(name).map_err(invalid)?;
        self.job("org.foxai.update.driver", &["surucu", wish.name()], &h, c).await
    }

    /// The last line of the job holds the code for the next start.
    async fn enroll_key(&self, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        self.job("org.foxai.update.key", &["anahtar"], &h, c).await
    }

    async fn protect(&self, name: &str, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        let fix = foxai_update_core::security::Fix::parse(name).map_err(invalid)?;
        self.job("org.foxai.update.protect", &["guvenlik", fix.name()], &h, c).await
    }

    /// What networks learn about this computer, in fixed words.
    async fn set_privacy(&self, name: &str, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        let choice = foxai_update_core::privacy::Choice::parse(name).map_err(invalid)?;
        self.job("org.foxai.update.privacy", &["gizlilik", choice.name()], &h, c).await
    }

    /// A snapshot of `/home` now. It costs next to nothing, and only the
    /// timer deletes for space, so a person at the computer needs no password.
    async fn take_moment(&self, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        self.job("org.foxai.update.moment", &["dosyalar", "al"], &h, c).await
    }

    /// Zero stands for all of them. They hold the files of every user.
    async fn forget_moment(&self, moment: u64, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        let which = if moment == 0 { "hepsi".to_string() } else { moment.to_string() };
        self.job("org.foxai.update.history", &["dosyalar", "sil", &which], &h, c).await
    }

    async fn keep_history(&self, on: bool, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        self.job("org.foxai.update.history", &["dosyalar", if on { "ac" } else { "kapat" }], &h, c).await
    }

    /// Removes what the system can do without.
    async fn tidy(&self, name: &str, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        let junk = foxai_update_core::tidy::Junk::parse(name).map_err(invalid)?;
        self.job("org.foxai.update.tidy", &["yer-ac", junk.name()], &h, c).await
    }

    /// Installs or removes one of the fixed sets of programs.
    async fn set_part(&self, name: &str, on: bool, #[zbus(header)] h: Header<'_>, #[zbus(connection)] c: &zbus::Connection) -> fdo::Result<()> {
        let part = foxai_update_core::parts::Part::parse(name).map_err(invalid)?;
        self.job("org.foxai.update.parts", &["parca", if on { "ekle" } else { "cikar" }, part.name()], &h, c).await
    }

    /// One line of what is being done.
    #[zbus(signal)]
    async fn progress(emitter: &zbus::object_server::SignalEmitter<'_>, line: &str) -> zbus::Result<()>;

    /// A job ended. `error` is empty when it went well.
    #[zbus(signal)]
    async fn finished(emitter: &zbus::object_server::SignalEmitter<'_>, error: &str) -> zbus::Result<()>;
}

fn invalid(e: anyhow::Error) -> fdo::Error {
    fdo::Error::InvalidArgs(format!("{e:#}"))
}

impl Service {
    async fn job(&self, action: &str, args: &[&str], header: &Header<'_>, bus: &zbus::Connection) -> fdo::Result<()> {
        {
            let _asking = Asking::new(&self.0);
            authorize(bus, header, action).await?;
        }
        if self.0.working.swap(true, Ordering::AcqRel) {
            return Err(fdo::Error::Failed("Başka bir işlem sürüyor".into()));
        }
        let shared = self.0.clone();
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        thread::spawn(move || {
            let error = match run(&shared, &args) {
                Ok(()) => String::new(),
                Err(e) => format!("{e:#}"),
            };
            shared.touch();
            shared.working.store(false, Ordering::Release);
            shared.emit("Finished", &(error.as_str(),));
        });
        Ok(())
    }
}

fn run(shared: &Shared, args: &[String]) -> Result<()> {
    // An unattended computer must not fall asleep half-way. Closing the lid or
    // choosing to sleep still works.
    let mut child = Command::new("systemd-inhibit")
        .args(["--what=idle", "--who=FoxAI OS", "--why=Sistem güncellemesi hazırlanıyor", TOOL])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stderr = child.stderr.take();
    let errors = thread::spawn(move || {
        stderr.map(|e| std::io::read_to_string(e).unwrap_or_default()).unwrap_or_default()
    });
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines() {
            shared.touch();
            shared.emit("Progress", &(line?.trim_start_matches("· "),));
        }
    }
    let status = child.wait()?;
    let errors = errors.join().unwrap_or_default();
    if !status.success() {
        anyhow::bail!("{}", errors.trim().trim_start_matches("Hata: "));
    }
    Ok(())
}

/// Asks polkit about the caller, who may be shown a password window.
async fn authorize(bus: &zbus::Connection, header: &Header<'_>, action: &str) -> fdo::Result<()> {
    let sender = header.sender().ok_or_else(|| fdo::Error::AccessDenied("Gönderen bilinmiyor".into()))?;
    let subject = ("system-bus-name", HashMap::from([("name", Value::from(sender.as_str()))]));
    let details: HashMap<&str, &str> = HashMap::new();
    const ALLOW_INTERACTION: u32 = 1;
    let reply = bus
        .call_method(
            Some("org.freedesktop.PolicyKit1"),
            "/org/freedesktop/PolicyKit1/Authority",
            Some("org.freedesktop.PolicyKit1.Authority"),
            "CheckAuthorization",
            &(subject, action, details, ALLOW_INTERACTION, ""),
        )
        .await
        .map_err(|e| fdo::Error::AccessDenied(format!("Yetki sorulamadı: {e}")))?;
    let (allowed, _, _): (bool, bool, HashMap<String, String>) = reply
        .body()
        .deserialize()
        .map_err(|e| fdo::Error::AccessDenied(format!("Yetki yanıtı anlaşılmadı: {e}")))?;
    if allowed { Ok(()) } else { Err(fdo::Error::AccessDenied("Bu işlem için izin verilmedi".into())) }
}

fn main() -> ExitCode {
    match serve() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Hata: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn serve() -> Result<()> {
    let shared = Arc::new(Shared {
        working: AtomicBool::new(false),
        asking: AtomicU32::new(0),
        start: Instant::now(),
        last_use: AtomicU64::new(0),
        bus: OnceLock::new(),
    });
    let bus = connection::Builder::system()?
        .serve_at(BUS_PATH, Service(shared.clone()))?
        .name(BUS_NAME)?
        .build()?;
    let _ = shared.bus.set(bus);
    loop {
        thread::sleep(Duration::from_secs(5));
        let busy = shared.working.load(Ordering::Acquire) || shared.asking.load(Ordering::Acquire) > 0;
        if !busy && shared.idle_for() > IDLE {
            return Ok(());
        }
    }
}
