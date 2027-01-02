//! The four pages.

use eframe::egui::{self, Align, Button, Layout, RichText, Ui};
use foxai_update_core::changes::Changes;
use foxai_update_core::channel::Channel;
use foxai_update_core::check::Package;
use foxai_update_core::policy::Mode;
use foxai_update_core::report::Report;
use foxai_update_core::startup::{Startup, seconds};
use foxai_update_core::state::Status;

use foxai_ui::bus::Ask;
use foxai_ui::theme::{self, palette};
use foxai_ui::{Session, heading, main_button, quiet, title};

use crate::app::{Question, View};

pub fn unreadable(s: &mut Session, ui: &mut Ui, error: &str) {
    title(ui, "Güncelleme durumu okunamadı");
    ui.label(error);
    if ui.button("Yeniden dene").clicked() {
        s.bus.ask(Ask::Report);
    }
}

pub fn update(s: &mut Session, view: &mut View, ui: &mut Ui, r: &Report, track: impl Fn(&mut Ui, &Report)) {
    let free = s.job.is_none();
    let a = &r.available;
    let staged = r.restart_needed;
    title(
        ui,
        match () {
            _ if staged => "Güncelleme hazır",
            _ if a.checked == 0 => "Güncellemeler henüz denetlenmedi",
            _ if a.is_empty() => "Sistem güncel",
            _ if a.security() > 0 => "Güvenlik güncellemeleri var",
            _ => "Yeni güncellemeler var",
        },
    );
    quiet(
        ui,
        match a.checked {
            0 => "Depolara sormak için denetleyin.".to_string(),
            t => match r.last_update() {
                Some(last) => format!("Son denetim: {}. Son güncelleme: {}", s.day(t), s.day(last)),
                None => format!("Son denetim: {}", s.day(t)),
            },
        },
    );
    if let Some(why) = &r.unsupported {
        let p = palette(ui);
        ui.add_space(6.0);
        ui.label(RichText::new(format!("Bu bilgisayarda güncelleme hazırlanamaz: {why}.")).color(p.bad));
    }
    if let Some(new) = &a.kernel_new {
        quiet(ui, match r.approvals.tested_on(new) {
            Some(date) => format!("FoxAI OS kernel {new} sürümünü {date} tarihinde sanal makinede denedi."),
            None => format!("FoxAI OS kernel {new} sürümünü henüz denemedi. Sağlıklı açılmazsa bu sisteme dönülür."),
        });
    }
    let kernel = a.kernel_new.as_deref().unwrap_or(&r.kernel);
    if let Some(about) = r.upstream.about(kernel) {
        quiet(ui, about);
    }
    ui.add_space(14.0);
    track(ui, r);
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let can_build = free && r.unsupported.is_none();
        if staged {
            if main_button(ui, "Yeniden başlat", free).clicked() {
                view.question = Some(Question::Restart);
            }
        } else if !a.is_empty() && main_button(ui, "Güncellemeyi hazırla", can_build).clicked() {
            s.start("Güncelleme hazırlanıyor", Ask::Prepare { force: false });
        }
        if ui.add_enabled(free, Button::new("Şimdi denetle")).clicked() {
            s.start("Depolara soruluyor", Ask::Check);
        }
    });
    if !staged && !a.is_empty() && r.unsupported.is_none() {
        quiet(ui, "Hazırlarken bilgisayarı kullanmaya devam edebilirsiniz, çalışan sistem değişmez.");
    }

    if a.checked == 0 {
        return;
    }
    if a.fedora.len() + a.foxai.len() > 8 {
        ui.add_space(12.0);
        ui.add(egui::TextEdit::singleline(&mut view.search).hint_text("Paket ara").desired_width(260.0).margin(8.0));
    } else {
        view.search.clear();
    }
    let names = if staged {
        ["Bu güncellemedeki Fedora paketleri", "Bu güncellemedeki FoxAI paketleri"]
    } else {
        ["Fedora güncellemeleri", "FoxAI güncellemeleri"]
    };
    packages(ui, names[0], &a.fedora, &view.search, "Fedora paketleri güncel.");
    packages(ui, names[1], &a.foxai, &view.search, "FoxAI deposundan bekleyen paket yok.");
}

fn packages(ui: &mut Ui, name: &str, list: &[Package], search: &str, none: &str) {
    const LIMIT: usize = 200;
    let p = palette(ui);
    heading(ui, &if list.is_empty() { name.to_string() } else { format!("{name} ({})", list.len()) });
    if list.is_empty() {
        quiet(ui, none);
        return;
    }
    let search = search.trim().to_lowercase();
    let mut found: Vec<&Package> = list.iter().filter(|k| k.name.to_lowercase().contains(&search)).collect();
    if found.is_empty() {
        quiet(ui, format!("Adında \"{search}\" geçen paket yok."));
        return;
    }
    found.sort_by_key(|k| (!k.security, k.name.clone()));
    ui.spacing_mut().interact_size.y = 22.0;
    egui::Grid::new(name).num_columns(3).min_row_height(22.0).spacing([24.0, 5.0]).show(ui, |ui| {
        for k in found.iter().take(LIMIT) {
            ui.label(&k.name);
            ui.label(RichText::new(&k.version).color(p.quiet));
            ui.label(RichText::new(if k.security { "Güvenlik" } else { "" }).color(p.fox));
            ui.end_row();
        }
    });
    if found.len() > LIMIT {
        quiet(ui, format!("ve {} paket daha, bulmak için arayın", found.len() - LIMIT));
    }
}

pub fn history(s: &mut Session, view: &mut View, ui: &mut Ui, r: &Report) {
    let p = palette(ui);
    let free = s.job.is_none();
    title(ui, "Geçmiş ve geri dönüş");
    quiet(ui, "Her güncelleme ayrı bir sistemdir. Sağlıklı olanlardan birine dönebilirsiniz.");
    if r.deployments.is_empty() {
        ui.add_space(12.0);
        ui.label("Henüz kayıtlı sistem yok. İlk güncellemeyi hazırladığınızda bugünkü sistem de buraya eklenir.");
        return;
    }
    heading(ui, "Sistemler");
    for d in &r.deployments {
        let running = Some(&d.id) == r.running.as_ref();
        ui.separator();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(format!("Kernel {}", d.kernel.trim_end_matches(".x86_64"))).font(theme::strong(theme::BODY)));
                let created = s.day(d.created);
                let (state, color) = match d.status {
                    _ if running && d.status == Status::Good => ("çalışıyor", p.blue),
                    Status::Staged | Status::Trial => (d.status.label(), p.fox),
                    Status::Failed => (d.status.label(), p.bad),
                    _ => (d.status.label(), p.quiet),
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(created).color(p.quiet));
                    ui.label(RichText::new(state).color(color));
                });
                for text in d.reason.iter().chain(&d.notes) {
                    quiet(ui, text.clone());
                }
                if !d.changes.0.is_empty() {
                    egui::CollapsingHeader::new(d.changes.summary()).id_salt(&d.id).show(ui, |ui| changes(ui, &d.id, &d.changes));
                }
            });
            if d.status == Status::Good && !running {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add_enabled(free, Button::new("Bu sisteme dön")).clicked() {
                        view.question = Some(Question::Rollback { id: d.id.clone(), kernel: d.kernel.clone() });
                    }
                });
            }
        });
    }
    ui.separator();
    if ui.add_enabled(free, Button::new("Gerekmeyenleri sil")).on_hover_text("Çalışan sistem ve dönebileceğiniz son sağlıklı sistem kalır").clicked() {
        s.start("Eski sistemler siliniyor", Ask::Clean);
    }

    heading(ui, "Bir sorun mu var?");
    quiet(ui, "Rapor; sürümleri, aygıtları, çalışmayan servisleri ve son olayları yazar. Adlar ve ağ adresleri çıkarılır, hiçbir yere gönderilmez. Okuyup kendiniz paylaşırsınız.");
    if ui.add_enabled(free, Button::new("Sorun raporu hazırla")).clicked() {
        view.report = true;
    }

    heading(ui, "Olaylar");
    ui.spacing_mut().interact_size.y = 22.0;
    egui::Grid::new("events").num_columns(2).min_row_height(22.0).spacing([24.0, 6.0]).show(ui, |ui| {
        for e in &r.history {
            let when = s.day(e.time);
            ui.label(RichText::new(when).color(p.quiet));
            ui.add(egui::Label::new(&e.text).wrap());
            ui.end_row();
        }
    });
}

fn changes(ui: &mut Ui, id: &str, all: &Changes) {
    let p = palette(ui);
    egui::ScrollArea::vertical().id_salt((id, "list")).max_height(260.0).show(ui, |ui| {
        ui.spacing_mut().interact_size.y = 20.0;
        egui::Grid::new((id, "changes")).num_columns(3).min_row_height(20.0).spacing([20.0, 4.0]).show(ui, |ui| {
            for c in &all.0 {
                ui.label(&c.name);
                let or = |v: &str, none: &str| if v.is_empty() { none.to_string() } else { v.to_string() };
                ui.label(RichText::new(or(&c.old, "yeni")).color(p.quiet));
                ui.label(RichText::new(or(&c.new, "kaldırıldı")).color(if c.new.is_empty() { p.bad } else { p.quiet }));
                ui.end_row();
            }
        });
    });
}

pub fn resources(view: &mut View, ui: &mut Ui) {
    let p = palette(ui);
    let u = &view.usage;
    title(ui, "Kaynak kullanımı");
    let gib = |b: u64| format!("{:.1} GB", b as f64 / 1e9).replace('.', ",");
    ui.label(format!("{} belleğin {} kadarı kullanılıyor", gib(u.total), gib(u.used)));
    let bar = egui::ProgressBar::new(u.used as f32 / u.total.max(1) as f32).fill(p.blue).desired_height(8.0);
    ui.add(bar);
    if let Some(s) = &view.startup {
        startup(ui, s);
    }
    heading(ui, "Servisler ve uygulamalar");
    quiet(ui, "Dosya önbelleği sayılmaz. İşlemci oranı tek çekirdeğe göredir.");
    ui.add_space(4.0);
    ui.spacing_mut().interact_size.y = 22.0;
    egui::Grid::new("units").num_columns(3).min_row_height(22.0).spacing([28.0, 6.0]).show(ui, |ui| {
        ui.label(RichText::new("Ad").color(p.quiet));
        for head in ["Bellek", "İşlemci"] {
            number(ui, RichText::new(head).color(p.quiet));
        }
        ui.end_row();
        for unit in u.units.iter().take(40) {
            let ours = unit.name.starts_with("foxai") || unit.name.starts_with("org.foxai");
            let name = RichText::new(&unit.name);
            ui.label(if ours { name.color(p.blue) } else { name });
            for text in [
                format!("{:.0} MB", unit.memory as f64 / 1e6),
                format!("%{:.1}", unit.cpu).replace('.', ","),
            ] {
                number(ui, text);
            }
            ui.end_row();
        }
    });
}

fn startup(ui: &mut Ui, s: &Result<Startup, String>) {
    let p = palette(ui);
    heading(ui, "Son açılış");
    let s = match s {
        Ok(s) => s,
        Err(e) => return quiet(ui, e.clone()),
    };
    ui.label(format!("Bilgisayar {} içinde açıldı", seconds(s.total())));
    let parts: Vec<String> = s.parts.iter().map(|(name, time)| format!("{name} {}", seconds(*time))).collect();
    quiet(ui, parts.join(", "));
    let slow: Vec<_> = s.worth_a_look().take(6).collect();
    if slow.is_empty() {
        return quiet(ui, "Bir saniyeden uzun süren servis yok.");
    }
    ui.add_space(4.0);
    quiet(ui, "En yavaş servisler. Yan yana çalışırlar, süreleri toplanmaz.");
    egui::Grid::new("startup").num_columns(2).min_row_height(22.0).spacing([28.0, 6.0]).show(ui, |ui| {
        for one in slow {
            ui.label(&one.name);
            ui.label(RichText::new(seconds(one.seconds)).color(p.quiet));
            ui.end_row();
        }
    });
}

/// A right-aligned cell, so that digits stand below each other.
fn number(ui: &mut Ui, text: impl Into<egui::WidgetText>) {
    ui.allocate_ui_with_layout(egui::vec2(80.0, 20.0), Layout::right_to_left(Align::Center), |ui| ui.label(text));
}

pub fn settings(s: &mut Session, view: &mut View, ui: &mut Ui, r: &Report) {
    let free = s.job.is_none();
    title(ui, "Güncelleme ayarları");
    heading(ui, "Kernel kanalı");
    for (channel, about) in [
        (Channel::Stable, "Stable: Fedora'nın yayımladığı en yeni kararlı kernel"),
        (Channel::Testing, "Testing: Fedora'nın test ettiği sıradaki kararlı kernel"),
        (Channel::Mainline, "Mainline: Rawhide'dan geliştirme sürümü"),
        (Channel::Lts, "LTS: uzun süre desteklenen kernel, üçüncü taraf depo"),
    ] {
        let chosen = r.channel == channel.name();
        if ui.add_enabled(free, egui::RadioButton::new(chosen, about)).clicked() && !chosen {
            match channel {
                Channel::Mainline | Channel::Lts => view.question = Some(Question::Channel(channel.name())),
                _ => s.start("Kanal değiştiriliyor", Ask::Channel(channel.name())),
            }
        }
    }
    quiet(ui, "Yeni kanalın kerneli bir sonraki hazırlıkta kurulur.");
    for held in &r.approvals.held {
        ui.label(format!("FoxAI OS {} kernelini Stable ve LTS kanallarında durdurdu: {}", held.kernel, held.reason));
    }

    heading(ui, "Kendiliğinden ne yapılsın?");
    for (mode, name, about) in Mode::ALL {
        let chosen = r.policy.mode == mode;
        if ui.add_enabled(free, egui::RadioButton::new(chosen, about)).clicked() && !chosen {
            s.start("Ayar kaydediliyor", Ask::Mode(name));
        }
    }
    quiet(ui, "Oyun oynarken, pildeyken, kotalı bağlantıda ve yoğun işlerde beklenir. Yeniden başlatmaya her zaman siz karar verirsiniz.");

    heading(ui, "Duraklatma");
    if r.policy.paused() {
        let until = s.day(r.policy.paused_until);
        ui.label(format!("{until} tarihine kadar duraklatıldı. Güvenlik güncellemeleri de bekliyor."));
        if ui.add_enabled(free, Button::new("Sürdür")).clicked() {
            s.start("Ayar kaydediliyor", Ask::Pause(0));
        }
    } else {
        ui.horizontal(|ui| {
            for (days, text) in [(1, "1 gün duraklat"), (7, "1 hafta duraklat"), (30, "30 gün duraklat")] {
                if ui.add_enabled(free, Button::new(text)).clicked() {
                    s.start("Ayar kaydediliyor", Ask::Pause(days));
                }
            }
        });
    }
}
