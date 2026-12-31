//! The recovery menu: plain text, for a machine whose desktop does not start.
//! It offers only what the boot menu would offer anyway, and no shell.

use std::io::{BufRead, Write, stdin, stdout};
use std::path::Path;

use anyhow::Result;
use foxai_update_core::boot;
use foxai_update_core::report::Report;
use foxai_update_core::state::{Deployment, State, Status};
use foxai_update_core::system::{self, STATE};

pub fn run() -> Result<()> {
    let mut lines = stdin().lock().lines();
    loop {
        // Clears the screen; boot messages would bury the menu.
        print!("\x1b[2J\x1b[H");
        println!("FoxAI OS kurtarma\n");
        let good = show()?;
        println!("\n  g  Güncelleme geçmişini göster");
        println!("  y  Yeniden başlat");
        println!("  k  Bilgisayarı kapat");
        print!("\nSeçiminiz: ");
        stdout().flush()?;
        let Some(line) = lines.next() else { return Ok(()) };
        let choice = line?;
        let result = match choice.trim() {
            "y" => return system::run("systemctl", &["reboot"]).map(drop),
            "k" => return system::run("systemctl", &["poweroff"]).map(drop),
            "g" => history(),
            "" => continue,
            n => match n.parse::<usize>().ok().and_then(|n| good.get(n.checked_sub(1)?)) {
                Some(d) => boot::rollback(Some(&d.id)).map(|_| {
                    println!("\nBundan sonra {} açılacak. Yeniden başlatmak için y seçin.", name(d));
                }),
                None => {
                    println!("\nBöyle bir seçenek yok: {n}");
                    Ok(())
                }
            },
        };
        if let Err(e) = result {
            println!("\nYapılamadı: {e:#}");
        }
        print!("\nDevam etmek için Enter tuşuna basın");
        stdout().flush()?;
        if lines.next().is_none() {
            return Ok(());
        }
    }
}

fn name(d: &Deployment) -> String {
    format!("kernel {} ({})", d.kernel, d.id)
}

fn show() -> Result<Vec<Deployment>> {
    let report = Report::collect()?;
    let default = system::grub_get("saved_entry").unwrap_or_default();
    let (good, other): (Vec<Deployment>, Vec<Deployment>) =
        report.deployments.into_iter().partition(|d| d.status == Status::Good);
    if good.is_empty() {
        println!("Kayıtlı sağlıklı sistem yok.");
    } else {
        println!("Her açılışta kullanılacak sistemi seçin:");
    }
    for (i, d) in good.iter().enumerate() {
        let mark = if default == foxai_update_core::bls::entry_id(&d.id) { "  (şu anki seçim)" } else { "" };
        println!("  {}  {}{mark}", i + 1, name(d));
    }
    for d in other {
        println!("  -  {}: {} {}", name(&d), d.status.label(), d.reason.unwrap_or_default());
    }
    Ok(good)
}

fn history() -> Result<()> {
    println!();
    for e in State::load(Path::new(STATE))?.history.iter().rev().take(15) {
        println!("  {}  {}", e.id, e.text);
    }
    Ok(())
}
