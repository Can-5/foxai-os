//! FoxAI Welcome: four short pages after the first sign-in. It changes only
//! what is pressed and can be closed on every page.

use std::path::PathBuf;

use eframe::egui::{self, Button, RichText, Sense, Stroke, Ui, pos2, vec2};
use foxai_ui::theme::{self, palette, rgb};
use foxai_ui::{Session, Worker, choice, heading, main_button, quiet, row, switch, title};
use foxai_update_core::habits::Habits;
use foxai_update_core::look::{ACCENTS, Look, Tone};
use foxai_update_core::state::write_atomic;
use foxai_update_core::system::run;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Page {
    Hello,
    Look,
    Privacy,
    Places,
}

const PAGES: [(Page, &str); 4] =
    [(Page::Hello, "Hoş geldiniz"), (Page::Look, "Görünüm"), (Page::Privacy, "Gizlilik"), (Page::Places, "Ne nerede")];

struct App {
    session: Session,
    worker: Worker,
    page: Page,
    look: Look,
    habits: Habits,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> App {
        App {
            session: Session::alone(cc),
            worker: Worker::new(cc.egui_ctx.clone()),
            page: Page::Hello,
            look: Look::now(),
            habits: Habits::now(),
        }
    }

    fn start(&mut self, program: &str) {
        if let Err(e) = run("systemd-run", &["--user", "--quiet", "--collect", "--", program]) {
            self.session.notice = Some((format!("{program} açılamadı: {e:#}"), true));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.session.listen(ui);
        if self.worker.listen(&mut self.session) && !self.worker.busy() {
            self.look = Look::now();
            self.habits = Habits::now();
        }
        let (mut look, mut habits) = (self.look.clone(), self.habits);
        let (mut next, mut program) = (None, None);
        let busy = self.worker.busy();
        self.session.frame(ui, "FoxAI OS", &PAGES, &mut self.page, |_, ui, page| {
            match page {
                Page::Hello => hello_page(ui),
                Page::Look => look_page(ui, &mut look),
                Page::Privacy => privacy_page(ui, &mut habits, busy, &mut program),
                Page::Places => program = places_page(ui),
            }
            ui.add_space(20.0);
            let place = PAGES.iter().position(|p| p.0 == page).unwrap_or(0);
            ui.horizontal(|ui| match PAGES.get(place + 1) {
                Some((to, name)) => {
                    if main_button(ui, &format!("Sonraki: {name}"), true).clicked() {
                        next = Some(*to);
                    }
                }
                None => {
                    if main_button(ui, "Kullanmaya başla", true).clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            });
        });
        self.page = next.unwrap_or(self.page);
        if look != self.look {
            let old = std::mem::replace(&mut self.look, look.clone());
            self.worker.start(&mut self.session, "Görünüm değiştiriliyor", move || look.apply(&old).map(|()| String::new()));
        }
        if habits != self.habits {
            let old = std::mem::replace(&mut self.habits, habits);
            self.worker.start(&mut self.session, "Ayar değiştiriliyor", move || habits.apply(old).map(|()| String::new()));
        }
        if let Some(program) = program {
            self.start(program);
        }
    }
}

/// The trail of the fox, which draws itself once.
fn trail(ui: &mut Ui) {
    let p = palette(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let still = ui.style().animation_time == 0.0;
    // Read before: the context is locked while its data is open.
    let (now, id) = (ui.input(|i| i.time), ui.scope_id().with("trail"));
    let start = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || now));
    let t = if still { 1.0 } else { ((now - start) / 1.4).clamp(0.0, 1.0) as f32 };
    let grown = 1.0 - (1.0 - t).powi(3);
    const STEPS: usize = 72;
    for i in 0..15 {
        let n = i as f32;
        let (from, to) = (0.80 + n * 0.012, 0.10 + n.powf(1.2) * 0.030);
        let points = (0..=(STEPS as f32 * grown) as usize).map(|s| {
            let x = s as f32 / STEPS as f32;
            let k = x * x * (3.0 - 2.0 * x);
            pos2(rect.left() + x * rect.width(), rect.top() + (from + (to - from) * k) * rect.height())
        });
        let stroke = if i == 5 { Stroke::new(3.0, rgb(0xE8743B)) } else { Stroke::new(1.0, p.blue.gamma_multiply(0.45)) };
        painter.add(egui::Shape::line(points.collect(), stroke));
    }
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
}

fn hello_page(ui: &mut Ui) {
    title(ui, "FoxAI OS'a hoş geldiniz");
    ui.add(egui::Label::new("Bilgisayarınız hazır. İsterseniz birkaç dakikada kendinize göre ayarlayın, isterseniz pencereyi kapatıp başlayın. Burada basmadığınız hiçbir şey değişmez.").wrap());
    ui.add_space(8.0);
    trail(ui);
    heading(ui, "Bilmeniz iyi olur");
    for (name, text) in [
        ("Güncellemeler geri alınabilir", "Yeni sistem yanda hazırlanır ve bir kez denenir. Düzgün açılmazsa bilgisayar eskisine kendisi döner."),
        ("Dosyalarınızın geçmişi tutulur", "Saatte bir kayıt alınır. Sildiğiniz ya da bozduğunuz dosyayı FoxAI Backup'ta bulursunuz. Bu, diskin bozulmasına karşı yedek değildir."),
        ("Hiçbir şey dışarı gönderilmez", "FoxAI programları kullanımınız hakkında bilgi yollamaz."),
    ] {
        ui.separator();
        ui.label(RichText::new(name).font(theme::strong(theme::BODY)));
        quiet(ui, text);
    }
}

fn look_page(ui: &mut Ui, look: &mut Look) {
    title(ui, "Görünüm");
    quiet(ui, "Seçtiğiniz anda değişir. Duvar kâğıdı, dock ve yazı boyutu FoxAI Style'dadır.");
    heading(ui, "Tema");
    if let Some(t) = choice(ui, Some(look.tone), &[(Tone::Light, "Açık"), (Tone::Dark, "Koyu"), (Tone::Auto, "Gündüz açık, gece koyu")]) {
        look.tone = t;
    }
    heading(ui, "Renk");
    let now = look.accent.unwrap_or(ACCENTS[0].0);
    if let Some(c) = choice(ui, Some(now), &ACCENTS) {
        look.accent = Some(c);
    }
    heading(ui, "Yazı boyutu");
    if let Some(t) = choice(ui, Some(look.text), &[(10, "Normal"), (12, "Büyük"), (14, "Çok büyük")]) {
        look.text = t;
    }
}

fn privacy_page(ui: &mut Ui, habits: &mut Habits, busy: bool, program: &mut Option<&'static str>) {
    title(ui, "Gizlilik");
    quiet(ui, "Bunların hepsi yalnızca bu bilgisayarda tutulur. Daha fazlası FoxAI Privacy'dedir.");
    ui.add_space(6.0);
    for (on, name, about) in [
        (&mut habits.recent, "Açtığım dosyaları hatırla", "Başlatıcıda son dosyalar görünür."),
        (&mut habits.clipboard, "Pano geçmişini oturumlar arasında sakla", "Kopyaladığınız parolalar da bu geçmişe girer."),
        (&mut habits.lock, "Ekranı kendiliğinden kilitle", "Dokunulmayınca ve uykudan dönünce parola sorulur."),
    ] {
        ui.separator();
        if switch(ui, *on, !busy, name, about) {
            *on = !*on;
        }
    }
    ui.separator();
    if ui.button("FoxAI Privacy'yi aç").clicked() {
        *program = Some("foxai-privacy");
    }
}

fn places_page(ui: &mut Ui) -> Option<&'static str> {
    let mut open = None;
    title(ui, "Ne nerede");
    quiet(ui, "Programlar, dosyalar ve ayarlar için Meta (Windows) tuşuna basıp yazmaya başlayın.");
    ui.add_space(6.0);
    for (program, name, about) in [
        ("foxai-hello", "FoxAI Hello", "Güncellemeler ve eski sisteme dönüş"),
        ("foxai-store", "FoxAI Store", "Yeni programlar"),
        ("foxai-driver", "FoxAI Driver", "NVIDIA ve öteki aygıtların sürücüleri"),
        ("foxai-backup", "FoxAI Backup", "Silinen dosyalar, USB diske şifreli yedek"),
        ("foxai-storage", "FoxAI Storage", "Diskte yer açma"),
        ("foxai-style", "FoxAI Style", "Renk, duvar kâğıdı, dock"),
        ("foxai-security", "FoxAI Security", "Güvenlik duvarı ve açık kapılar"),
        ("foxai-time", "FoxAI Time", "Hangi programda ne kadar kaldığınız, siz açarsanız"),
    ] {
        // Each of them can be removed.
        let there = PathBuf::from("/usr/bin").join(program).exists();
        ui.separator();
        row(ui, |ui| {
            if ui.add_enabled(there, Button::new(if there { "Aç" } else { "Kurulu değil" })).clicked() {
                open = Some(program);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.label(RichText::new(name).font(theme::strong(theme::BODY)));
                quiet(ui, about);
            });
        });
    }
    open
}

fn main() -> eframe::Result {
    // Started by the session: only once for each user.
    if std::env::args().nth(1).as_deref() == Some("--ilk") {
        let done = foxai_update_core::dock::folder().with_file_name("foxai-welcome");
        if done.exists() {
            return Ok(());
        }
        // Written before, so that a fault cannot bring the window each time.
        if let Err(e) = write_atomic(&done, b"1\n") {
            eprintln!("{}: {e:#}", done.display());
            return Ok(());
        }
        foxai_update_core::dock::wait_for_desktop();
    }
    foxai_ui::open("org.foxai.Welcome", "FoxAI OS", App::new)
}
