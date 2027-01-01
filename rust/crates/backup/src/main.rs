//! FoxAI Backup: the hourly history of the home folder, and encrypted backups
//! on a removable disk.

mod disk;
mod files;
mod outside;
mod past;

use std::path::{Path, PathBuf};

use eframe::egui::Ui;
use foxai_ui::bus::Ask;
use foxai_ui::{Session, question};
use foxai_update_core::history;

use files::Files;
use outside::Outside;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Page {
    Files,
    Deleted,
    Outside,
    Settings,
}

const PAGES: [(Page, &str); 4] = [
    (Page::Files, "Eski halleri"),
    (Page::Deleted, "Silinenler"),
    (Page::Outside, "USB diske yedek"),
    (Page::Settings, "Geçmiş ayarları"),
];

/// Who uses the window, and where their files are.
#[derive(Clone)]
pub struct Person {
    pub name: String,
    pub home: PathBuf,
}

struct App {
    session: Session,
    page: Page,
    files: Files,
    outside: Outside,
    forget: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> App {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let name = foxai_update_core::system::run("id", &["-un"]).unwrap_or_default().trim().to_string();
        let person = Person { name, home };
        let mut files = Files::new(person.clone());
        files.open(foxai_ui::folder_argument(&person.home).unwrap_or_default());
        App {
            session: Session::new(cc),
            page: Page::Files,
            files,
            outside: Outside::new(person),
            forget: false,
        }
    }
}

impl eframe::App for App {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.outside.close();
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if self.session.listen(ui) {
            self.files.look();
            self.outside.look();
        }
        self.files.listen(&mut self.session);
        self.outside.listen(&mut self.session);
        let (files, outside, forget) = (&mut self.files, &mut self.outside, &mut self.forget);
        self.session.frame(ui, "FoxAI Backup", &PAGES, &mut self.page, |s, ui, page| match page {
            Page::Files => files.browse(s, ui),
            Page::Deleted => files.deleted(s, ui),
            Page::Outside => outside.show(s, ui),
            Page::Settings => files.settings(s, ui, forget),
        });
        if !self.forget {
            return;
        }
        let text = "Bütün kullanıcıların dosyalarının eski halleri silinir ve diskte tuttukları yer açılır. Bugünkü dosyalarınıza dokunulmaz. Geri alınamaz.";
        if let Some(yes) = question(ui.ctx(), "Bütün geçmiş silinsin mi?", text, "Geçmişi sil") {
            self.forget = false;
            if yes {
                self.session.start("Geçmiş siliniyor", Ask::ForgetMoment(0));
            }
        }
    }
}

/// Shows a folder in the file manager.
pub fn show_in_files(path: &Path) {
    let path = path.to_path_buf();
    std::thread::spawn(move || {
        let _ = std::process::Command::new("xdg-open").arg(path).status();
    });
}

/// The home folder within a snapshot, when there is a history of it.
pub fn past_home(moment: u64, home: &Path) -> Option<PathBuf> {
    Some(history::folder_of(moment).join(home.strip_prefix("/home").ok().filter(|p| !p.as_os_str().is_empty())?))
}

fn main() -> eframe::Result {
    foxai_ui::open("org.foxai.Backup", "FoxAI Backup", App::new)
}
