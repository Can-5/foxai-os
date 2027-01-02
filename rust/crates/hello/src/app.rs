//! State of the window.

use std::time::{Duration, Instant};

use eframe::egui;
use foxai_ui::bus::Ask;
use foxai_ui::{RESTART, Session, Worker};
use foxai_update_core::startup::Startup;

use crate::usage::Usage;
use crate::{pages, track};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Page {
    Update,
    History,
    Resources,
    Settings,
}

const PAGES: [(Page, &str); 4] = [
    (Page::Update, "Güncelleme"),
    (Page::History, "Geçmiş ve geri dönüş"),
    (Page::Resources, "Kaynak kullanımı"),
    (Page::Settings, "Güncelleme ayarları"),
];

/// Asked before something that cannot simply be clicked away.
pub enum Question {
    Restart,
    Rollback { id: String, kernel: String },
    Channel(&'static str),
}

/// What only this window knows.
#[derive(Default)]
pub struct View {
    pub question: Option<Question>,
    pub usage: Usage,
    pub search: String,
    /// Read once: it does not change until the next start.
    pub startup: Option<Result<Startup, String>>,
    /// The user asked for a report about problems.
    pub report: bool,
    measured: Option<Instant>,
}

pub struct App {
    session: Session,
    page: Page,
    view: View,
    worker: Worker,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        App { session: Session::new(cc), page: Page::Update, view: View::default(), worker: Worker::new(cc.egui_ctx.clone()) }
    }

    fn questions(&mut self, ctx: &egui::Context) {
        let Some(question) = &self.view.question else { return };
        let (title, text, yes) = match question {
            Question::Restart => (RESTART.0, RESTART.1.to_string(), RESTART.2),
            Question::Rollback { kernel, .. } => (
                "Önceki sisteme dönülsün mü?",
                format!("Yeniden başlatınca kernel {kernel} ile önceki sistem açılır. Belgeleriniz ve kullanıcı hesapları korunur. Güncellemeden sonra değiştirdiğiniz sistem ayarları ve kurduğunuz paketler orada olmaz."),
                "Önceki sisteme dön",
            ),
            Question::Channel(name) => (
                "Bu kernel kanalına geçilsin mi?",
                match *name {
                    "mainline" => "Mainline geliştirme sürümüdür ve NVIDIA sürücüsü derlenmeyebilir.",
                    _ => "LTS kerneli Fedora'dan değil, üçüncü taraf bir COPR deposundan gelir. Secure Boot açıksa önce FoxAI Driver'da bu bilgisayarın imza anahtarını tanıtın.",
                }
                .to_string(),
                "Kanala geç",
            ),
        };
        match foxai_ui::question(ctx, title, &text, yes) {
            Some(true) => match self.view.question.take() {
                Some(Question::Restart) => self.session.restart(),
                Some(Question::Rollback { id, .. }) => self.session.start("Önceki sistem seçiliyor", Ask::Rollback(id)),
                Some(Question::Channel(name)) => self.session.start("Kanal değiştiriliyor", Ask::Channel(name)),
                None => {}
            },
            Some(false) => self.view.question = None,
            None => {}
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.session.listen(ui);
        self.worker.listen(&mut self.session);
        if std::mem::take(&mut self.view.report) {
            self.worker.start(&mut self.session, "Rapor hazırlanıyor", crate::report::write);
        }
        let view = &mut self.view;
        if self.page == Page::Resources {
            view.startup.get_or_insert_with(|| Startup::read().map_err(|e| format!("{e:#}")));
            if view.measured.is_none_or(|t| t.elapsed() >= Duration::from_secs(2)) {
                view.measured = Some(Instant::now());
                view.usage.refresh();
            }
            ui.ctx().request_repaint_after(Duration::from_secs(2));
        }
        self.session.frame(ui, "FoxAI Hello", &PAGES, &mut self.page, |s, ui, page| match s.report.clone() {
            None => {
                ui.spinner();
            }
            Some(Err(e)) => pages::unreadable(s, ui, &e),
            Some(Ok(report)) => match page {
                Page::Update => pages::update(s, view, ui, &report, track::show),
                Page::History => pages::history(s, view, ui, &report),
                Page::Resources => pages::resources(view, ui),
                Page::Settings => pages::settings(s, view, ui, &report),
            },
        });
        let ctx = ui.ctx().clone();
        self.questions(&ctx);
    }
}
