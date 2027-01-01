//! FoxAI Privacy: who listens, what is remembered, and what networks learn.

mod now;
mod picture;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui::{self, RichText, Stroke, Ui, vec2};
use foxai_ui::bus::Ask;
use foxai_ui::theme::{self, palette};
use foxai_ui::{Session, Worker, choice, heading, main_button, question, quiet, row, switch, title};
use foxai_update_core::habits::{Habits, Trace};
use foxai_update_core::privacy::{self, Address, Choice, Dns};

use now::{Flatpak, RIGHTS, Sense, Users};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Page {
    Now,
    Traces,
    Network,
    Apps,
    Photos,
}

const PAGES: [(Page, &str); 5] = [
    (Page::Now, "Şu anda"), (Page::Traces, "İzler"), (Page::Network, "Ağ"), (Page::Apps, "Uygulama izinleri"), (Page::Photos, "Fotoğraflar"),
];

/// What the watching thread saw last. `None`: not looked yet.
type Seen = Arc<Mutex<Option<Result<Users, String>>>>;
type Apps = Arc<Mutex<Option<Result<Vec<Flatpak>, String>>>>;
/// Each photo, with its clean copy and the bytes that are gone.
type Photos = Vec<(PathBuf, Result<(PathBuf, usize), String>)>;

struct App {
    session: Session,
    worker: Worker,
    page: Page,
    seen: Seen,
    apps: Apps,
    habits: Habits,
    network: privacy::Now,
    asked: Option<Trace>,
    photos: Arc<Mutex<Photos>>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, photos: Vec<PathBuf>) -> App {
        let seen = Seen::default();
        // Ends with the window, when nobody else holds the place any more.
        let (weak, ctx) = (Arc::downgrade(&seen), cc.egui_ctx.clone());
        std::thread::spawn(move || {
            while let Some(place) = weak.upgrade() {
                let found = now::users().map_err(|e| format!("{e:#}"));
                let mut place = place.lock().unwrap_or_else(|e| e.into_inner());
                if place.as_ref() != Some(&found) {
                    *place = Some(found);
                    ctx.request_repaint();
                }
                drop(place);
                std::thread::sleep(Duration::from_secs(2));
            }
        });
        let mut app = App {
            session: Session::new(cc),
            worker: Worker::new(cc.egui_ctx.clone()),
            page: if photos.is_empty() { Page::Now } else { Page::Photos },
            seen,
            apps: Apps::default(),
            habits: Habits::now(),
            network: privacy::now(),
            asked: None,
            photos: Arc::default(),
        };
        app.clean(photos);
        app
    }

    fn clean(&mut self, photos: Vec<PathBuf>) {
        if photos.is_empty() {
            return;
        }
        let list = self.photos.clone();
        self.worker.start(&mut self.session, "Fotoğraflar temizleniyor", move || {
            for path in photos {
                let end = picture::clean_file(&path).map_err(|e| format!("{e:#}"));
                list.lock().unwrap_or_else(|e| e.into_inner()).push((path, end));
            }
            Ok(String::new())
        });
    }

    fn read_apps(&mut self) {
        let apps = self.apps.clone();
        self.worker.start(&mut self.session, "İzinler okunuyor", move || {
            let found = now::flatpaks().map_err(|e| format!("{e:#}"));
            *apps.lock().unwrap_or_else(|e| e.into_inner()) = Some(found);
            Ok(String::new())
        });
    }
}

enum Act {
    Habits(Habits),
    Network(Choice),
    Right(String, usize, bool),
    Reset(String),
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if self.session.listen(ui) {
            self.network = privacy::now();
        }
        if self.worker.listen(&mut self.session) && !self.worker.busy() {
            self.habits = Habits::now();
        }
        let dropped: Vec<PathBuf> = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| p.is_absolute()).collect());
        if !dropped.is_empty() {
            self.page = Page::Photos;
            self.clean(dropped);
        }
        if self.page == Page::Apps && !self.worker.busy() && self.apps.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
            self.read_apps();
        }
        let mut act = None;
        let busy = self.worker.busy();
        let (seen, apps, habits, network, asked, photos) = (&self.seen, &self.apps, self.habits, &self.network, &mut self.asked, &self.photos);
        self.session.frame(ui, "FoxAI Privacy", &PAGES, &mut self.page, |_, ui, page| match page {
            Page::Now => now_page(ui, &seen.lock().unwrap_or_else(|e| e.into_inner())),
            Page::Traces => act = traces_page(ui, habits, busy, asked),
            Page::Network => act = network_page(ui, network),
            Page::Apps => act = apps_page(ui, &apps.lock().unwrap_or_else(|e| e.into_inner()), busy),
            Page::Photos => photos_page(ui, &mut photos.lock().unwrap_or_else(|e| e.into_inner())),
        });
        match act {
            Some(Act::Habits(new)) => {
                let old = std::mem::replace(&mut self.habits, new);
                self.worker.start(&mut self.session, "Ayar değiştiriliyor", move || new.apply(old).map(|()| String::new()));
            }
            Some(Act::Network(c)) => self.session.start("Ağ ayarı değiştiriliyor", Ask::Privacy(c.name())),
            Some(Act::Right(id, right, on)) => {
                self.worker.start(&mut self.session, "İzin değiştiriliyor", move || {
                    now::set_right(&id, right, on).map(|()| "Program yeniden açılınca geçerli olur".into())
                });
                self.read_apps();
            }
            Some(Act::Reset(id)) => {
                self.worker.start(&mut self.session, "İzinler geri alınıyor", move || now::reset(&id).map(|()| "Programın kendi izinlerine dönüldü".into()));
                self.read_apps();
            }
            None => {}
        }
        let Some(trace) = self.asked else { return };
        let (_, name, about) = Trace::ALL[Trace::ALL.iter().position(|t| t.0 == trace).unwrap_or(0)];
        if let Some(yes) = question(ui.ctx(), &format!("{name} silinsin mi?"), &format!("{about}{}", foxai_update_core::history::still_there()), "Sil") {
            self.asked = None;
            if yes {
                self.worker.start(&mut self.session, "Siliniyor", move || trace.forget());
            }
        }
    }
}

fn now_page(ui: &mut Ui, seen: &Option<Result<Users, String>>) {
    title(ui, "Şu anda");
    quiet(ui, "Mikrofonu, kamerayı ya da ekranı kullanan programlar. Liste iki saniyede bir yenilenir.");
    ui.add_space(8.0);
    let users = match seen {
        None => return quiet(ui, "Bakılıyor…"),
        Some(Err(e)) => {
            ui.label(RichText::new(format!("Ses ve görüntü hizmetine ulaşılamadı: {e}")).color(palette(ui).bad));
            return;
        }
        Some(Ok(users)) => users,
    };
    for (sense, name, none) in [
        (Sense::Microphone, "Mikrofon", "Dinleyen program görünmüyor"),
        (Sense::Camera, "Kamera", "Kamerayı açan program görünmüyor"),
        (Sense::Screen, "Ekran kaydı", "Ekranı alan program görünmüyor"),
    ] {
        let who: Vec<&str> = users.iter().filter(|(s, _)| *s == sense).map(|(_, n)| n.as_str()).collect();
        ui.separator();
        row(ui, |ui| {
            let p = palette(ui);
            ui.label(RichText::new(if who.is_empty() { "kapalı" } else { "kullanılıyor" }).color(if who.is_empty() { p.quiet } else { p.bad }));
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.label(RichText::new(name).font(theme::strong(theme::BODY)));
                quiet(ui, if who.is_empty() { none.to_string() } else { who.join(", ") });
            });
        });
    }
    ui.separator();
    quiet(ui, "Yalnızca sizin oturumunuzdaki programlar görülür ve kendini gizlemeye çalışan kötü niyetli bir program listede olmayabilir. Kameranın ışığı yanıyor ve burada bir şey yoksa başka bir kullanıcı ya da sistem kullanıyordur.");
}

fn traces_page(ui: &mut Ui, now: Habits, busy: bool, asked: &mut Option<Trace>) -> Option<Act> {
    let mut new = now;
    title(ui, "İzler");
    quiet(ui, "Masaüstünün sizin hakkınızda tuttukları. Hepsi bu bilgisayarda durur.");
    heading(ui, "Sil");
    for (trace, name, about) in Trace::ALL {
        ui.separator();
        row(ui, |ui| {
            if ui.add_enabled(!busy, egui::Button::new("Sil")).clicked() {
                *asked = Some(trace);
            }
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.label(RichText::new(name).font(theme::strong(theme::BODY)));
                ui.add(egui::Label::new(RichText::new(about).color(palette(ui).quiet)).wrap());
            });
        });
    }
    heading(ui, "Bundan sonra");
    for (on, name, about) in [
        (&mut new.recent, "Açtığım dosyaları hatırla", "Kapalıyken başlatıcıda ve dosya pencerelerinde yeni dosya listelenmez. Açık programlar yeniden başlayınca geçerli olur."),
        (&mut new.clipboard, "Pano geçmişini oturumlar arasında sakla", "Kapalıyken geçmiş oturumla birlikte silinir."),
        (&mut new.index, "Dosyaların içinde aramayı hazır tut", "Kapalıyken Dolphin'de arama daha yavaş olur."),
        (&mut new.report, "KDE'ye kullanım bilgisi gönder", "FoxAI OS'ta kapalı gelir."),
        (&mut new.lock, "Ekranı kendiliğinden kilitle", "Belirlenen süre dokunulmayınca ve uykudan dönünce parola sorulur."),
    ] {
        ui.separator();
        if switch(ui, *on, !busy, name, about) {
            *on = !*on;
        }
    }
    if new.lock {
        ui.horizontal(|ui| {
            ui.label("Kilitlenme süresi");
            if let Some(m) = choice(ui, Some(new.minutes), &[(2, "2 dk"), (5, "5 dk"), (10, "10 dk"), (30, "30 dk")]) {
                new.minutes = m;
            }
        });
    }
    (new != now && !busy).then_some(Act::Habits(new))
}

fn network_page(ui: &mut Ui, now: &privacy::Now) -> Option<Act> {
    let mut act = None;
    title(ui, "Ağ");
    quiet(ui, "Değişiklik için yönetici parolanız sorulur.");
    heading(ui, "Site adlarını kim çözsün?");
    let names = [(Dns::Network, "Bağlandığım ağ"), (Dns::Quad9, "Quad9"), (Dns::Cloudflare, "Cloudflare"), (Dns::Mullvad, "Mullvad")];
    if let Some(dns) = choice(ui, Some(now.dns), &names) {
        act = Some(Act::Network(Choice::Dns(dns)));
    }
    quiet(ui, "Bir sunucu seçtiğinizde sorular şifreli gider; ağın sahibi hangi siteyi sorduğunuzu bu yoldan göremez, seçtiğiniz sunucu görür. Cevap gelmezse eski ayara dönülür. Otel ve kafe giriş sayfaları açılmazsa \"Bağlandığım ağ\"ı seçin.");
    heading(ui, "Wi-Fi adresi");
    if let Some(a) = choice(ui, Some(now.address), &[(Address::PerNetwork, "Her ağda başka"), (Address::EachTime, "Her bağlantıda yeni")]) {
        act = Some(Act::Network(Choice::Address(a)));
    }
    quiet(ui, "\"Her bağlantıda yeni\" seçiliyken modem sizi her gelişinizde yeni bir cihaz sanar: donanım adresi, IPv6 adresi ve DHCP kimliği değişir, bilgisayarın adı verilmez. Cihaz listesine göre izin veren ağlarda yeniden onay gerekebilir.");
    ui.add_space(12.0);
    ui.separator();
    if switch(ui, now.name, true, "Modeme bilgisayarın adını söyle", "Kapalıyken modemin cihaz listesinde adınız görünmez. Aynı ağdaki cihazlar adı yazıcı arama (Avahi) ve KDE Connect üzerinden yine görebilir.") {
        act = Some(Act::Network(Choice::Name(!now.name)));
    }
    act
}

fn apps_page(ui: &mut Ui, apps: &Option<Result<Vec<Flatpak>, String>>, busy: bool) -> Option<Act> {
    let mut act = None;
    title(ui, "Uygulama izinleri");
    quiet(ui, "Flatpak programları kendi kutusunda çalışır. Kutunun nereye açıldığını burada seçersiniz. Öteki programlar sizin her dosyanıza ulaşabilir.");
    let apps = match apps {
        None => return None,
        Some(Err(e)) => {
            ui.label(RichText::new(format!("Flatpak okunamadı: {e}")).color(palette(ui).bad));
            return None;
        }
        Some(Ok(apps)) => apps,
    };
    if apps.is_empty() {
        ui.add_space(10.0);
        quiet(ui, "Flatpak programı kurulu değil. Discover'dan kurduklarınız burada görünür.");
    }
    for app in apps {
        ui.separator();
        let open = app.has.iter().filter(|h| **h).count();
        let head = RichText::new(&app.name).font(theme::strong(theme::BODY));
        egui::CollapsingHeader::new(head).id_salt(&app.id).show(ui, |ui| {
            for (i, right) in RIGHTS.iter().enumerate() {
                // Nobody has to offer this to a program that never asked.
                if right.on_request() && !app.has[i] && !app.changed {
                    continue;
                }
                if switch(ui, app.has[i], !busy, right.name, right.about) {
                    act = Some(Act::Right(app.id.clone(), i, !app.has[i]));
                }
            }
            if app.changed && ui.add_enabled(!busy, egui::Button::new("Programın kendi izinlerine dön")).clicked() {
                act = Some(Act::Reset(app.id.clone()));
            }
        });
        quiet(ui, format!("{} geniş izinden {open} tanesi açık", RIGHTS.len()));
    }
    act
}

fn photos_page(ui: &mut Ui, photos: &mut Photos) {
    let p = palette(ui);
    title(ui, "Fotoğraflar");
    quiet(ui, "Telefonlar fotoğrafın içine çekildiği yeri, saati ve telefonun modelini yazar. Burada bunlar silinmiş bir kopya çıkar, aslı olduğu gibi kalır. Resmin kendisinde görünenler ve bilerek piksellerin arasına gizlenenler silinmez.");
    ui.add_space(10.0);
    let over = ui.input(|i| !i.raw.hovered_files.is_empty());
    let frame = egui::Frame::new().fill(p.field).stroke(Stroke::new(if over { 2.5 } else { 1.0 }, if over { p.blue } else { p.line })).corner_radius(4.0).inner_margin(24.0);
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Fotoğrafları buraya bırakın").font(theme::strong(theme::BODY)));
            quiet(ui, "JPEG, PNG ve WebP. Dolphin'de sağ tıklayıp \"Yer bilgisini sil\" de diyebilirsiniz.");
        });
    });
    if photos.is_empty() {
        return;
    }
    ui.add_space(8.0);
    for (from, end) in photos.iter() {
        ui.separator();
        ui.spacing_mut().item_spacing = vec2(8.0, 3.0);
        let name = |p: &PathBuf| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match end {
            Ok((to, gone)) => {
                ui.label(RichText::new(name(to)).font(theme::strong(theme::BODY)));
                quiet(ui, if *gone == 0 { "Yer, saat ya da model bilgisi bulunmadı".into() } else { format!("{} bilgi silindi", foxai_update_core::tidy::human(*gone as u64)) });
            }
            Err(e) => {
                ui.label(RichText::new(name(from)).font(theme::strong(theme::BODY)));
                ui.label(RichText::new(format!("Temizlenemedi: {e}")).color(p.bad));
            }
        }
    }
    ui.add_space(8.0);
    if main_button(ui, "Listeyi boşalt", true).clicked() {
        photos.clear();
    }
}

fn main() -> eframe::Result {
    // Photos from Dolphin's menu. Words with a dash are no files of ours.
    let photos: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).filter(|p| p.is_absolute()).collect();
    foxai_ui::open("org.foxai.Privacy", "FoxAI Privacy", |cc| App::new(cc, photos))
}
