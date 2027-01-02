//! `foxai-update`: the command people and systemd use.

mod menu;

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use foxai_update_core::boot::{self, Verdict};
use foxai_update_core::channel::Channel;
use foxai_update_core::check::{self, Available};
use foxai_update_core::deploy::{self, Outcome};
use foxai_update_core::driver::Wish;
use foxai_update_core::hardware;
use foxai_update_core::history;
use foxai_update_core::news::news;
use foxai_update_core::parts::Part;
use foxai_update_core::policy::{self, Mode, Policy};
use foxai_update_core::privacy::Choice;
use foxai_update_core::report::Report;
use foxai_update_core::security::{self, Fix, Level};
use foxai_update_core::signing;
use foxai_update_core::startup::{Startup, seconds};
use foxai_update_core::state::{State, Status, write_atomic};
use foxai_update_core::system::{self, STATE};
use foxai_update_core::tidy::{Junk, human};
use foxai_update_core::upstream::Upstream;

const HELP: &str = "\
FoxAI OS güncelleme aracı

  foxai-update durum [--json]        Kurulu sistemler ve bekleyen güncelleme
  foxai-update kanallar              Kernel kanalları ve şu anki sürümleri
  foxai-update kanal <ad>            Kernel kanalını seçer (stable, testing, mainline, lts)
  foxai-update denetle               Bekleyen güncellemeleri depolara sorar
  foxai-update hazirla [--zorla]     Güncellemeyi ayrı bir kopyada hazırlar
  foxai-update geri-al [kurulum]     Önceki sağlıklı sisteme döner
  foxai-update kip <ad>              Kendiliğinden ne yapılacağı (bildir, guvenlik, hazirla, kapali)
  foxai-update duraklat <gün>        Otomatik güncellemeyi duraklatır, 0 sürdürür
  foxai-update aygitlar              Aygıtlar ve sürücüleri
  foxai-update surucu <ad>           Ekran kartı sürücüsünü değiştirir (nvidia, nouveau)
  foxai-update anahtar               Secure Boot için bu bilgisayarın imza anahtarını tanıtır
  foxai-update guvenlik [düzeltme]   Koruma durumu; duvar, portlar, selinux, ssh düzeltilebilir
  foxai-update gizlilik [seçenek]    Ağ gizliliği; seçenekler yazılmazsa listelenir
  foxai-update temizle               Gerekmeyen eski kurulumları siler
  foxai-update dosyalar              Ev klasörlerinin geçmiş kayıtları
  foxai-update dosyalar al           Şimdi bir kayıt alır
  foxai-update dosyalar sil <kayıt>  Bir kaydı siler; hepsi yazılırsa tümünü
  foxai-update dosyalar ac | kapat   Saatlik kayıtları açar ya da kapatır
  foxai-update yer-ac [ad]           Silinebilecek sistem dosyaları (paketler, gunluk, cokme)
  foxai-update parca [ekle|cikar <ad>]  Program kümeleri (ofis, kodlama, oyun, klavye, uygulamalar)
  foxai-update kurtarma              Metin ekranında kurtarma menüsü
  foxai-update gecmis                Yapılanların listesi
  foxai-update fark [kurulum]        Bir güncellemenin değiştirdiği paketler
  foxai-update acilis                Son açılışın süresi ve en yavaş servisler
  foxai-update rapor                 Yardım isterken paylaşılacak, kişisel bilgi içermeyen özet

Hazırlanan güncelleme bilgisayar yeniden başlayınca bir kez denenir. Sağlıklı
açılmazsa eski sistem kendiliğinden geri gelir.
";

/// How long a trial may take to become healthy. A unit drop-in can change it.
const HEALTH_LIMIT: u64 = 240;
const PRIVATE: &str = "FOXAI_UPDATE_PRIVATE";

fn main() -> ExitCode {
    match real_main() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Hata: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn real_main() -> Result<()> {
    let args: Vec<String> =
        std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if let ["hazirla" | "hazırla" | "geri-al" | "kanal" | "denetle" | "kip" | "duraklat" | "temizle" | "otomatik" | "kurtarma" | "surucu" | "sürücü" | "anahtar", ..] | ["dosyalar" | "yer-ac" | "yer-aç" | "parca" | "parça", _, ..] = args.as_slice() {
        system::require_root()?;
    }
    match args.as_slice() {
        [] | ["yardim" | "yardım" | "--help" | "-h"] => print!("{HELP}"),
        ["--version"] => println!("foxai-update {}", env!("CARGO_PKG_VERSION")),
        ["durum"] => status()?,
        ["durum", "--json"] => {
            println!("{}", serde_json::to_string_pretty(&Report::collect()?)?);
        }
        ["gecmis" | "geçmiş"] => history()?,
        ["fark"] => difference(None)?,
        ["fark", id] => difference(Some(id))?,
        ["acilis" | "açılış"] => startup()?,
        ["rapor"] => print!("{}", foxai_update_core::trouble::text()?),
        ["kanallar"] => channels()?,
        ["kanal", name] => {
            let channel = Channel::parse(name)?;
            channel.choose()?;
            println!("Kernel kanalı: {} ({})", channel.name(), channel.source());
        }
        ["hazirla" | "hazırla"] => stage(false, None)?,
        ["hazirla" | "hazırla", "--zorla"] => stage(true, None)?,
        ["surucu" | "sürücü", name] => stage(false, Some(Wish::parse(name)?))?,
        ["anahtar"] => {
            let code = signing::request()?;
            println!(
                "Bilgisayarı yeniden başlatın. Mavi ekranda Enroll MOK, Continue, Yes seçin ve şu kodu yazın: {code}"
            );
        }
        ["aygitlar" | "aygıtlar"] => devices(),
        ["guvenlik" | "güvenlik"] => protection()?,
        ["guvenlik" | "güvenlik", fix] => println!("{}", Fix::parse(fix)?.apply()?),
        ["gizlilik"] => {
            let now = foxai_update_core::privacy::now();
            for (choice, name) in Choice::ALL {
                let on = [Choice::Dns(now.dns), Choice::Address(now.address), Choice::Name(now.name)].contains(&choice);
                println!("{} {name}", if on { "*" } else { " " });
            }
        }
        ["gizlilik", choice] => println!("{}", Choice::parse(choice)?.apply()?),
        ["geri-al"] => rollback(None)?,
        ["geri-al", id] => rollback(Some(id))?,
        ["temizle"] => {
            private_mounts()?;
            let gone = boot::prune()?;
            println!("Silinen kurulum: {}", gone.deleted.len());
            for id in gone.kept {
                println!("{id} silinmedi, içinde ayrı bir Btrfs alt birimi var");
            }
        }
        ["denetle"] => println!("{}", check::check()?.summary()),
        ["kip", name] => {
            let mut policy = Policy::load()?;
            policy.mode = Mode::parse(name)?;
            policy.save()?;
            println!("Otomatik güncelleme kipi: {}", policy.mode.name());
        }
        ["duraklat", days] => {
            let mut policy = Policy::load()?;
            policy.pause(days.parse().context("Gün sayısı bekleniyordu")?)?;
            policy.save()?;
            println!("{}", if policy.paused() { "Otomatik güncelleme duraklatıldı" } else { "Otomatik güncelleme sürüyor" });
        }
        ["dosyalar"] => moments(),
        ["dosyalar", "al"] => println!("Kayıt alındı: {}", history::take(false)?),
        // What the timer runs.
        ["dosyalar", "otomatik"] => match (history::unsupported(), history::enabled()) {
            (Some(why), _) => println!("{why}"),
            (None, true) => println!("Kayıt alındı: {}", history::take(true)?),
            (None, false) => {
                history::expire()?;
                println!("Dosya geçmişi kapalı");
            }
        },
        ["dosyalar", on @ ("ac" | "aç" | "kapat")] => {
            history::enable(*on != "kapat")?;
            println!("Dosya geçmişi: {}", if history::enabled() { "açık" } else { "kapalı" });
        }
        ["dosyalar", "sil", which] => {
            let which = match *which {
                "hepsi" => None,
                m => Some(m.parse().context("Kayıt adı bir sayıdır")?),
            };
            println!("Silinen kayıt: {}", history::forget(which)?);
        }
        ["yer-ac" | "yer-aç"] => {
            for (junk, name) in Junk::ALL {
                println!("{name:<10} {}", human(junk.size()));
            }
        }
        ["yer-ac" | "yer-aç", name] => println!("Açılan yer: {}", human(Junk::parse(name)?.remove()?)),
        ["parca" | "parça"] => {
            for (part, name, title, about, size) in Part::ALL {
                println!("{} {name:<12} {title}: {about} ({size})", if part.installed() { "*" } else { " " });
            }
        }
        ["parca" | "parça", what @ ("ekle" | "cikar" | "çıkar"), name] => println!("{}", Part::parse(name)?.set(*what == "ekle")?),
        ["kurtarma"] => {
            private_mounts()?;
            menu::run()?;
        }
        // For the user's session, started by a path unit.
        ["bildir"] => notify()?,
        ["otomatik"] => automatic()?,
        ["finalize"] => {
            // The unit also stops when the package is removed. Only a real
            // shutdown may choose the next system.
            if !shutting_down() {
                println!("Bilgisayar kapanmıyor, bir şey seçilmedi");
                return Ok(());
            }
            private_mounts()?;
            match boot::finalize()? {
                Some(id) => println!("Sonraki açılışta denenecek: {id}"),
                None => println!("Denenecek güncelleme yok"),
            }
        }
        ["boot-check"] => boot_check()?,
        _ => bail!("Anlaşılmadı: {}\n\n{HELP}", args.join(" ")),
    }
    Ok(())
}

fn shutting_down() -> bool {
    // The command answers with an error code for every state but "running".
    Command::new("systemctl")
        .arg("is-system-running")
        .output()
        .is_ok_and(|o| o.stdout.trim_ascii() == b"stopping")
}

/// Starts itself again in its own mount namespace. Whatever happens, no mount
/// is left behind and the running system never sees one.
fn private_mounts() -> Result<()> {
    if std::env::var_os(PRIVATE).is_some() {
        return Ok(());
    }
    let err = Command::new("unshare")
        .args(["--mount", "--propagation", "private", "--"])
        .arg(std::env::current_exe()?)
        .args(std::env::args_os().skip(1))
        .env(PRIVATE, "1")
        .exec();
    bail!("unshare başlatılamadı: {err}")
}

fn stage(force: bool, wish: Option<Wish>) -> Result<()> {
    private_mounts()?;
    let channel = Channel::chosen()?;
    println!("Kernel kanalı: {} ({})", channel.name(), channel.source());
    match deploy::stage(channel, force, wish, &|s| println!("· {s}"))? {
        Outcome::Staged(id) => {
            println!("Hazır: {id}. Bilgisayar yeniden başlayınca denenecek.");
        }
        Outcome::NothingToDo => println!("Sistem zaten güncel."),
        Outcome::Rejected => println!(
            "Bu güncelleme daha önce denendi ve sağlıklı açılmadı, atlandı. \
             Yine de denemek için: foxai-update hazirla --zorla"
        ),
    }
    Ok(())
}

/// What the timer runs. A refusal is no error, the timer comes again.
fn automatic() -> Result<()> {
    let policy = Policy::load()?;
    if policy.mode == Mode::Off || policy.paused() {
        println!("Otomatik güncelleme kapalı ya da duraklatılmış");
        return Ok(());
    }
    if let Some(reason) = policy::busy() {
        println!("Ertelendi: {reason}");
        return Ok(());
    }
    // Only the first of the two runs, before and after unshare, has to look.
    if std::env::var_os(PRIVATE).is_none() {
        let found = check::check()?;
        println!("{}", found.summary());
        if found.is_empty() {
            return Ok(());
        }
    }
    let staged = State::load(Path::new(STATE))?.with_status(Status::Staged).is_some();
    if policy.prepares(Available::load()?.security()) && !staged {
        stage(false, None)?;
    }
    Ok(())
}

fn rollback(to: Option<&str>) -> Result<()> {
    private_mounts()?;
    let id = boot::rollback(to)?;
    println!("Yeniden başlatınca açılacak sistem: {id}");
    Ok(())
}

fn boot_check() -> Result<()> {
    let limit = std::env::var("FOXAI_UPDATE_HEALTH_LIMIT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(HEALTH_LIMIT);
    match boot::boot_check(Duration::from_secs(limit))? {
        Verdict::Nothing => {}
        Verdict::Confirmed(id) => println!("{id} sağlıklı, artık varsayılan"),
        Verdict::CameBack(id) => println!("{id} açılamadı, önceki sisteme dönüldü"),
        Verdict::NeverBegan(id) => println!("{id} denenmeden bilgisayar kapandı"),
        Verdict::Restart(reason) => {
            println!("Güncelleme sağlıklı değil ({reason}), önceki sisteme dönülüyor");
            system::run("systemctl", &["reboot"])?;
        }
    }
    Ok(())
}

fn notify() -> Result<()> {
    let Some(news) = news(&Report::collect()?) else { return Ok(()) };
    let folder = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state")))
        .context("Ev klasörü bilinmiyor")?;
    let told = folder.join("foxai-update/bildirilen");
    if std::fs::read_to_string(&told).is_ok_and(|t| t == news.key) {
        return Ok(());
    }
    let args = ["--app-name=FoxAI Hello", "--icon=org.foxai.Hello", "--", news.title, &news.text];
    system::run("notify-send", &args)?;
    // Only after it was shown.
    write_atomic(&told, news.key.as_bytes())
}

fn startup() -> Result<()> {
    let s = Startup::read()?;
    println!("Son açılış: {}", seconds(s.total()));
    for (name, time) in &s.parts {
        println!("  {name:<18} {}", seconds(*time));
    }
    println!("En yavaş servisler (yan yana çalışırlar, toplanmaz):");
    for slow in s.slow.iter().take(8) {
        println!("  {:<10} {}", seconds(slow.seconds), slow.name);
    }
    Ok(())
}

fn moments() {
    if let Some(why) = history::unsupported() {
        println!("{why}");
        return;
    }
    println!("Saatlik kayıt: {}", if history::enabled() { "açık" } else { "kapalı" });
    for m in history::moments() {
        let when = system::run("date", &["-d", &format!("@{m}"), "+%Y-%m-%d %H:%M"]).unwrap_or_default();
        println!("{m}  {}  {}", when.trim(), history::folder_of(m).display());
    }
}

fn devices() {
    for d in hardware::scan() {
        let driver = match &d.driver {
            Some(name) => name.as_str(),
            None if d.missing_driver() => "SÜRÜCÜ YOK",
            None => "sürücü gerekmez",
        };
        println!("{:<20} {}  [{driver}]", d.kind.label(), d.name);
    }
    let s = hardware::surroundings();
    if let Some(sleep) = s.sleep {
        println!("{:<20} {sleep}, bu açılışta {} başarılı, {} başarısız", "Uyku", s.slept, s.sleep_failed);
    }
    println!("{:<20} {}", "Bağlı ekranlar", if s.screens.is_empty() { "yok".into() } else { s.screens.join(", ") });
    println!("{:<20} {}", "İmza anahtarı", signing::Key::state().label());
}

fn protection() -> Result<()> {
    for f in security::inspect(&Available::load()?, &Policy::load()?) {
        let mark = match f.level {
            Level::Bad => "!!",
            Level::Note => " !",
            Level::Unknown => " ?",
            Level::Good => "ok",
        };
        println!("{mark}  {}: {}", f.title, f.text);
        if let Some(fix) = f.fix {
            println!("      {}: foxai-update guvenlik {}", fix.label(), fix.name());
        }
    }
    Ok(())
}

fn status() -> Result<()> {
    let state = State::load(Path::new(STATE))?;
    println!("Çalışan kernel: {}", system::run("uname", &["-r"])?.trim());
    println!("Kernel kanalı:  {}", Channel::chosen()?.name());
    if let Some(about) = Upstream::load().about(system::run("uname", &["-r"])?.trim()) {
        println!("{about}");
    }
    if state.deployments.is_empty() {
        println!("Henüz hazırlanmış güncelleme yok.");
        return Ok(());
    }
    let cmdline = std::fs::read_to_string("/proc/cmdline")?;
    let running = foxai_update_core::bls::subvol_of(&cmdline).unwrap_or_default();
    for d in state.deployments.iter().rev() {
        let mark = if d.subvol == running { "*" } else { " " };
        print!("{mark} {}  {}  {}", d.id, d.kernel, d.status.label());
        match &d.reason {
            Some(r) => println!(": {r}"),
            None => println!(),
        }
    }
    if state.with_status(Status::Staged).is_some() {
        println!("Yeniden başlatma gerekiyor.");
    }
    Ok(())
}

fn history() -> Result<()> {
    let state = State::load(Path::new(STATE))?;
    if state.history.is_empty() {
        println!("Geçmiş boş.");
    }
    for e in &state.history {
        let when = system::run("date", &["-d", &format!("@{}", e.time), "+%Y-%m-%d %H:%M"])?;
        println!("{}  {}  {}", when.trim(), e.id, e.text);
    }
    Ok(())
}

/// Of the update that waits, or else of the newest system.
fn difference(id: Option<&str>) -> Result<()> {
    let state = State::load(Path::new(STATE))?;
    let of = match id {
        Some(id) => Some(state.get(id).with_context(|| format!("{id} adında bir kurulum yok"))?),
        None => state.with_status(Status::Staged).or(state.deployments.last()),
    };
    let Some(d) = of else { bail!("Henüz hazırlanmış güncelleme yok") };
    if d.changes.0.is_empty() {
        println!("{} için değişiklik listesi yok", d.id);
        return Ok(());
    }
    println!("{}: {}", d.id, d.changes.summary());
    for c in &d.changes.0 {
        match (c.old.as_str(), c.new.as_str()) {
            ("", new) => println!("+ {} {new}", c.name),
            (old, "") => println!("- {} {old}", c.name),
            (old, new) => println!("  {} {old} -> {new}", c.name),
        }
    }
    Ok(())
}

fn channels() -> Result<()> {
    let chosen = Channel::chosen()?;
    for c in Channel::ALL {
        let mark = if c == chosen { "*" } else { " " };
        let version = c.latest().unwrap_or_else(|e| format!("okunamadı: {e:#}"));
        println!("{mark} {:<9} {version}  [{}]", c.name(), c.source());
    }
    let upstream = Upstream::load();
    if upstream.checked > 0 {
        println!("  kernel.org'daki en yeni kararlı sürüm: {}", upstream.stable);
    }
    Ok(())
}
