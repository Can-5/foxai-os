//! FoxAI Driver: the devices of this computer, the drivers that serve them,
//! and the graphics driver that Fedora does not ship.

use eframe::egui::{self, Align, Button, Layout, RichText, Ui};
use foxai_ui::bus::Ask;
use foxai_ui::theme::{self, palette};
use foxai_ui::{RESTART, Session, heading, main_button, question, quiet, title};
use foxai_update_core::driver::Wish;
use foxai_update_core::hardware::{self, Device, Surroundings};
use foxai_update_core::report::Report;
use foxai_update_core::signing::Key;
use foxai_update_core::state::Status;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Page {
    Graphics,
    Devices,
}

enum Question {
    Restart,
    Install,
    Remove,
}

struct Computer {
    devices: Vec<Device>,
    around: Surroundings,
}

impl Computer {
    fn read() -> Computer {
        Computer { devices: hardware::scan(), around: hardware::surroundings() }
    }
}

struct App {
    session: Session,
    page: Page,
    computer: Computer,
    question: Option<Question>,
    /// The key was asked for in this window; its answer holds the code.
    asked_key: bool,
    code: Option<String>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> App {
        App {
            session: Session::new(cc),
            page: Page::Graphics,
            computer: Computer::read(),
            question: None,
            asked_key: false,
            code: None,
        }
    }

    fn questions(&mut self, ctx: &egui::Context) {
        let Some(q) = &self.question else { return };
        let (head, text, yes) = match q {
            Question::Restart => RESTART,
            Question::Install => (
                "NVIDIA sürücüsü kurulsun mu?",
                "Sürücü kapalı kaynaklıdır ve Fedora'nın tanımladığı RPM Fusion deposundan gelir. Yeni bir sistem kopyasına kurulur, bekleyen güncellemeler de içindedir. Yeniden başlatınca denenir; ekran kartı çalışmazsa bu sisteme kendiliğinden dönülür.",
                "Sürücüyü kur",
            ),
            Question::Remove => (
                "NVIDIA sürücüsü kaldırılsın mı?",
                "Kart, kernelin kendi sürücüsüyle (nouveau) çalışır. Oyunlarda belirgin biçimde yavaşlar, CUDA çalışmaz. Yeniden başlatınca denenir.",
                "Sürücüyü kaldır",
            ),
        };
        match question(ctx, head, text, yes) {
            Some(true) => match self.question.take() {
                Some(Question::Restart) => self.session.restart(),
                Some(Question::Install) => self.session.start("Sürücü hazırlanıyor", Ask::Driver("nvidia")),
                Some(Question::Remove) => self.session.start("Sürücü kaldırılıyor", Ask::Driver("nouveau")),
                None => {}
            },
            Some(false) => self.question = None,
            None => {}
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if self.session.listen(ui) {
            self.computer = Computer::read();
        }
        if self.asked_key && self.session.job.is_none() {
            self.asked_key = false;
            if let Some((text, false)) = &self.session.notice {
                self.code = text.rsplit(' ').next().filter(|c| c.len() == 8).map(String::from);
                self.session.notice = None;
            }
        }
        const PAGES: [(Page, &str); 2] = [(Page::Graphics, "Ekran kartı"), (Page::Devices, "Aygıtlar")];
        let (computer, code, asked) = (&self.computer, &self.code, &mut self.asked_key);
        let mut ask = None;
        self.session.frame(ui, "FoxAI Driver", &PAGES, &mut self.page, |s, ui, page| match page {
            Page::Graphics => graphics(s, ui, computer, code.as_deref(), asked, &mut ask),
            Page::Devices => devices(ui, computer),
        });
        if ask.is_some() {
            self.question = ask;
        }
        let ctx = ui.ctx().clone();
        self.questions(&ctx);
    }
}

fn graphics(s: &mut Session, ui: &mut Ui, c: &Computer, code: Option<&str>, asked: &mut bool, ask: &mut Option<Question>) {
    let p = palette(ui);
    let report: Option<Report> = s.report.clone().and_then(Result::ok);
    let free = s.job.is_none() && report.as_ref().is_some_and(|r| r.unsupported.is_none());
    // Only the service, being root, can ask about the key.
    let key = report.as_ref().map_or(Key::Unknown, |r| r.key);
    title(ui, "Ekran kartı");
    let cards: Vec<&Device> = c.devices.iter().filter(|d| d.kind == hardware::Kind::Graphics).collect();
    if cards.is_empty() {
        ui.label("Ekran kartı bulunamadı.");
    }
    for card in &cards {
        row(ui, &card.name, &driver_text(card), if card.missing_driver() { p.bad } else { p.quiet });
    }
    if !c.around.screens.is_empty() {
        row(ui, "Bağlı ekranlar", &c.around.screens.join(", "), p.quiet);
    }
    if let Some(Report { unsupported: Some(why), .. }) = &report {
        ui.add_space(6.0);
        ui.label(RichText::new(format!("Bu bilgisayarda sürücü değiştirilemez: {why}.")).color(p.bad));
    }

    heading(ui, "NVIDIA sürücüsü");
    let Some(card) = cards.iter().find(|d| d.is_nvidia_card()) else {
        ui.label("Bu bilgisayarda NVIDIA kartı yok. Intel ve AMD kartlarının sürücüleri kernel ve Mesa ile gelir, güncellemelerle yenilenir.");
        return;
    };
    let waiting = report.as_ref().and_then(|r| r.deployments.iter().find(|d| d.status == Status::Staged));
    if let Some(wish) = waiting.and_then(|d| d.wish) {
        ui.label(match wish {
            Wish::Nvidia => "Sürücü hazır. Yeniden başlatınca denenecek.",
            Wish::Nouveau => "Sürücünün kaldırıldığı sistem hazır. Yeniden başlatınca denenecek.",
        });
        ui.add_space(6.0);
        if main_button(ui, "Yeniden başlat", s.job.is_none()).clicked() {
            *ask = Some(Question::Restart);
        }
    } else if card.driver.as_deref() == Some("nvidia") {
        ui.label("Kurulu ve çalışıyor. Her kernel güncellemesinde yeni kernel için derlenir; derlenemezse güncelleme durur.");
        ui.add_space(6.0);
        if ui.add_enabled(free, Button::new("Sürücüyü kaldır")).clicked() {
            *ask = Some(Question::Remove);
        }
    } else if !card.current_nvidia_driver_fits() {
        ui.label("NVIDIA'nın güncel sürücüsü bu kartı desteklemiyor. Kart, kernelin kendi sürücüsü (nouveau) ile çalışmaya devam eder.");
    } else if key == Key::Missing {
        ui.label("Secure Boot açık. Sürücü bu bilgisayarın kendi anahtarıyla imzalanır, bu yüzden önce anahtarı tanıtın.");
    } else {
        ui.label("Kurulu değil. Oyunlar ve CUDA için önerilir.");
        ui.add_space(6.0);
        if main_button(ui, "Sürücüyü kur", free).clicked() {
            *ask = Some(Question::Install);
        }
    }

    heading(ui, "Secure Boot anahtarı");
    match (code, key) {
        (Some(code), _) => {
            ui.label("Bu kodu bir kâğıda yazın, sonra bilgisayarı yeniden başlatın:");
            ui.label(RichText::new(code).font(theme::strong(32.0)).color(p.blue));
            ui.label("Mavi ekran gelince sırayla Enroll MOK, Continue ve Yes seçin, kodu yazıp Enter'a basın, sonra Reboot seçin. Kod bir kez geçerlidir.");
            ui.add_space(6.0);
            if ui.add_enabled(s.job.is_none(), Button::new("Yeniden başlat")).clicked() {
                *ask = Some(Question::Restart);
            }
            return;
        }
        (None, Key::Enrolled) => {
            ui.label("Bu bilgisayarın anahtarı tanınıyor. Sürücüler ve LTS kerneli onunla imzalanır.");
            return;
        }
        (None, Key::Pending) => {
            ui.label("Anahtar yeniden başlatmada onayınızı bekliyor. Kodu unuttuysanız yenisini isteyin.");
        }
        (None, Key::Unknown) => {
            ui.label("Durumu okunamadı.");
            return;
        }
        (None, Key::Missing) => {
            ui.label("Tanıtılmadı. Yeniden başlatmada çıkan mavi ekranda bir kod yazarak onaylarsınız.");
        }
        (None, Key::NotNeeded) => {
            ui.label("Secure Boot kapalı, şu anda gerekmiyor. Sonradan açacaksanız anahtarı önceden tanıtabilirsiniz.");
        }
    }
    ui.add_space(6.0);
    let button = Button::new(if key == Key::Pending { "Yeni kod iste" } else { "Anahtarı tanıt" });
    if ui.add_enabled(s.job.is_none(), button).clicked() {
        *asked = true;
        s.start("Anahtar hazırlanıyor", Ask::Key);
    }
}

fn devices(ui: &mut Ui, c: &Computer) {
    let p = palette(ui);
    let missing = c.devices.iter().filter(|d| d.missing_driver()).count();
    title(ui, if missing == 0 { "Bütün aygıtların sürücüsü var" } else { "Sürücüsüz aygıt var" });
    quiet(ui, "Her kernel güncellemesinde bu aygıtların yeni kernelde de sürücüsü olduğu denetlenir. Ekran kartı, ağ ya da disk sürücüsüz kalacaksa güncelleme durur.");
    let mut last = None;
    for d in &c.devices {
        if last != Some(d.kind) {
            heading(ui, d.kind.label());
            last = Some(d.kind);
        }
        row(ui, &d.name, &driver_text(d), if d.missing_driver() { p.bad } else { p.quiet });
    }
    if !c.around.printers.is_empty() {
        heading(ui, "Tanımlı yazıcılar");
        for name in &c.around.printers {
            row(ui, name, "CUPS", p.quiet);
        }
    }
    heading(ui, "Uyku ve uyanma");
    let a = &c.around;
    match &a.sleep {
        None => {
            ui.label("Bu bilgisayar uyuyamıyor.");
        }
        Some(kind) => {
            row(ui, "Uyku türü", kind, p.quiet);
            let color = if a.sleep_failed > 0 { p.bad } else { p.quiet };
            row(ui, "Bu açılıştan beri", &format!("{} başarılı, {} başarısız", a.slept, a.sleep_failed), color);
            if let (true, Some(culprit)) = (a.sleep_failed > 0, &a.sleep_culprit) {
                row(ui, "Son engelleyen aygıt", culprit, p.bad);
            }
        }
    }
}

fn driver_text(d: &Device) -> String {
    match &d.driver {
        Some(name) => name.clone(),
        None if d.missing_driver() => "sürücü yok".into(),
        None => "sürücü gerekmez".into(),
    }
}

fn row(ui: &mut Ui, name: &str, value: &str, color: egui::Color32) {
    ui.spacing_mut().interact_size.y = 24.0;
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).color(color));
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(name).truncate());
            });
        });
    });
}

fn main() -> eframe::Result {
    foxai_ui::open("org.foxai.Driver", "FoxAI Driver", App::new)
}
