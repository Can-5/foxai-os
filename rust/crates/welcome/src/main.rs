//! FoxAI Welcome: a few short pages after the first sign-in. It changes only
//! what is pressed and can be closed on every page.

use std::path::PathBuf;

use eframe::egui::{self, Button, RichText, Sense, Stroke, Ui, pos2, vec2};
use foxai_ui::theme::{self, palette, rgb};
use foxai_ui::{Session, Worker, choice, heading, main_button, quiet, row, switch, title};
use foxai_ui::bus::Ask;
use foxai_update_core::dock::{Dock, Mode};
use foxai_update_core::habits::Habits;
use foxai_update_core::panel;
use foxai_update_core::parts::Part;
use foxai_update_core::look::{ACCENTS, Look, Tone};
use foxai_update_core::state::write_atomic;
use foxai_update_core::system::run;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Page {
    Hello,
    Use,
    Look,
    Desk,
    Parts,
    Privacy,
    Places,
}

const PAGES: [(Page, &str); 7] = [
    (Page::Hello, "Hoş geldiniz"),
    (Page::Use, "Kullanım"),
    (Page::Look, "Görünüm"),
    (Page::Desk, "Masaüstü"),
    (Page::Parts, "Programlar"),
    (Page::Privacy, "Gizlilik"),
    (Page::Places, "Ne nerede"),
];

struct App {
    session: Session,
    worker: Worker,
    page: Page,
    look: Look,
    habits: Habits,
    dock: Dock,
    /// Plasma's panel hides itself. None while it could not be asked.
    hidden: Option<bool>,
    /// Which sets of programs are there.
    parts: Vec<bool>,
}

/// What a page wants to be done.
#[derive(Default)]
struct Wish {
    program: Option<&'static str>,
    part: Option<(Part, bool)>,
    hide: Option<bool>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> App {
        App {
            session: Session::new(cc),
            worker: Worker::new(cc.egui_ctx.clone()),
            page: Page::Hello,
            look: Look::now(),
            habits: Habits::now(),
            dock: Dock::load(),
            hidden: panel::hides().ok(),
            parts: installed(),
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
        // After each job of the service there is a new report.
        if self.session.listen(ui) {
            self.parts = installed();
        }
        if self.worker.listen(&mut self.session) && !self.worker.busy() {
            self.look = Look::now();
            self.habits = Habits::now();
            self.dock = Dock::load();
            self.hidden = panel::hides().ok();
        }
        let (mut look, mut habits) = (self.look.clone(), self.habits);
        let (mut next, mut wish, mut dock) = (None, Wish::default(), self.dock);
        let (hidden, parts) = (self.hidden, self.parts.clone());
        let busy = self.worker.busy();
        self.session.frame(ui, "FoxAI OS", &PAGES, &mut self.page, |s, ui, page| {
            match page {
                Page::Hello => hello_page(ui),
                Page::Use => use_page(ui, &mut dock, &parts, s.job.is_some(), &mut wish),
                Page::Look => look_page(ui, &mut look),
                Page::Desk => desk_page(ui, &mut dock, hidden, busy, &mut wish),
                Page::Parts => parts_page(ui, &parts, s.job.is_some(), &mut wish),
                Page::Privacy => privacy_page(ui, &mut habits, busy, &mut wish.program),
                Page::Places => wish.program = places_page(ui),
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
        if dock != self.dock {
            let old = std::mem::replace(&mut self.dock, dock);
            self.worker.start(&mut self.session, "Masaüstü değiştiriliyor", move || {
                dock.change(old)?;
                let told = reload();
                if dock.shown != old.shown {
                    panel::with_tasks(!dock.shown)?;
                }
                if dock.island != old.island {
                    panel::with_clock(!dock.island)?;
                }
                told.map(|()| String::new())
            });
        }
        if let Some(hide) = wish.hide {
            self.hidden = Some(hide);
            self.worker.start(&mut self.session, "Panel değiştiriliyor", move || panel::hide(hide).map(|()| String::new()));
        }
        if let Some((part, on)) = wish.part {
            self.session.start(if on { "Programlar kuruluyor" } else { "Programlar kaldırılıyor" }, Ask::Part(part.name(), on));
        }
        if let Some(program) = wish.program {
            self.start(program);
        }
    }
}

fn installed() -> Vec<bool> {
    Part::ALL.iter().map(|p| p.0.installed()).collect()
}

/// The shell reads its settings again.
fn reload() -> anyhow::Result<()> {
    run("busctl", &["--user", "call", "org.foxai.Shell", "/org/foxai/Shell", "org.foxai.Shell1", "Reload"])
        .map(drop)
        .map_err(|_| anyhow::anyhow!("Kaydedildi, FoxAI Shell yeniden başlayınca geçerli olur"))
}

fn has(parts: &[bool], part: Part) -> bool {
    Part::ALL.iter().position(|p| p.0 == part).and_then(|i| parts.get(i)).copied().unwrap_or(false)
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

fn use_page(ui: &mut Ui, dock: &mut Dock, parts: &[bool], busy: bool, wish: &mut Wish) {
    title(ui, "Bilgisayarı ne için kullanacaksınız?");
    quiet(ui, "Mod hemen başlar ve siz değiştirene kadar sürer. Başlatıcıya \"oyun modu\" ya da \"normal mod\" yazarak da geçersiniz. Ayarlarınız değişmez, moddan çıkınca her şey eski haline döner.");
    for (mode, _, name, about) in Mode::ALL {
        ui.separator();
        if ui.add(egui::RadioButton::new(dock.mode == mode, RichText::new(name).font(theme::strong(theme::BODY)))).clicked() {
            dock.mode = mode;
        }
        quiet(ui, about);
    }
    let part = match dock.mode {
        Mode::Game => Part::Game,
        Mode::Code => Part::Code,
        _ => return,
    };
    if has(parts, part) {
        return;
    }
    let Some((_, _, name, about, size)) = Part::ALL.iter().find(|p| p.0 == part) else { return };
    heading(ui, "Bu mod için programlar");
    quiet(ui, format!("{about}. Diskte {size} yer tutar, kurulum için parolanız sorulur."));
    if ui.add_enabled(!busy, Button::new(format!("{name} kur"))).clicked() {
        wish.part = Some((part, true));
    }
}

fn desk_page(ui: &mut Ui, dock: &mut Dock, hidden: Option<bool>, busy: bool, wish: &mut Wish) {
    title(ui, "Masaüstü");
    quiet(ui, "İstediğinizi açın, istemediğinizi kapatın. Hepsi hemen değişir ve geri alınır.");
    ui.add_space(6.0);
    for (on, name, about) in [
        (&mut dock.shown, "Dock", "Altta duran program çubuğu. Kapatınca başlat menüsü ve görev çubuğu üstteki panele gelir."),
        (&mut dock.island, "Ada", "Üstte ortada duran küçük siyah ada: saat, çalan müzik, süren işler ve pil. Tıklayınca açılır, müziği oradan durdurursunuz."),
    ] {
        ui.separator();
        if switch(ui, *on, !busy, name, about) {
            *on = !*on;
        }
    }
    ui.separator();
    let Some(hidden) = hidden else {
        quiet(ui, "Plasma paneline şu anda ulaşılamıyor.");
        return;
    };
    if switch(ui, !hidden, !busy, "Üst panel", "Bildirimler, ağ ve ses buradadır. Kapalıyken gizlenir, işaretçiyi üst kenara götürünce çıkar.") {
        wish.hide = Some(!hidden);
    }
}

fn parts_page(ui: &mut Ui, parts: &[bool], busy: bool, wish: &mut Wish) {
    title(ui, "Programlar");
    quiet(ui, "Diskte yer kalsın diye bunlar kurulumla gelmez ya da tek tıkla kaldırılır. Değişiklik için parolanız sorulur ve internet gerekir.");
    ui.add_space(6.0);
    for (i, (part, _, name, about, size)) in Part::ALL.into_iter().enumerate() {
        let there = parts.get(i).copied().unwrap_or(false);
        ui.separator();
        row(ui, |ui| {
            if ui.add_enabled(!busy, Button::new(if there { "Kaldır" } else { "Kur" })).clicked() {
                wish.part = Some((part, !there));
            }
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.label(RichText::new(name).font(theme::strong(theme::BODY)));
                quiet(ui, format!("{about}, {size}"));
            });
        });
        if part == Part::Keys && there {
            quiet(ui, "Her programda ses çıkması için MechKeys klavyenize erişim ister. Bu erişim açıkken çalıştırdığınız her program tuşları okuyabilir; program bunu size anlatır ve kararı size bırakır.");
            if ui.button("MechKeys'i aç").clicked() {
                wish.program = Some("mechkeys-desktop");
            }
        }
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
