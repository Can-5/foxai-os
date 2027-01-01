//! The pages of the file history.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use eframe::egui::{self, Align, Button, ComboBox, Layout, RichText, Ui};
use foxai_ui::bus::Ask;
use foxai_ui::theme::{self, palette};
use foxai_ui::{Session, heading, main_button, quiet, row, title};
use foxai_update_core::history;
use foxai_update_core::tidy::human;

use crate::past::{Change, Entry, Past};
use crate::{Person, past_home, show_in_files};

/// More lines than this make a slow window and help nobody.
const MOST: usize = 500;

pub struct Files {
    person: Person,
    moments: Vec<u64>,
    chosen: Option<u64>,
    enabled: bool,
    unsupported: Option<String>,
    folder: PathBuf,
    /// Of the chosen moment and folder.
    list: Option<Result<Vec<Entry>, String>>,
    only_changes: bool,
    search: Option<(Arc<AtomicBool>, Receiver<Vec<Entry>>)>,
    gone: Option<(u64, Vec<Entry>)>,
    copying: Option<Receiver<Result<PathBuf, String>>>,
    last: Option<PathBuf>,
}

impl Files {
    pub fn new(person: Person) -> Files {
        Files {
            person,
            moments: vec![],
            chosen: None,
            enabled: false,
            unsupported: None,
            folder: PathBuf::new(),
            list: None,
            only_changes: false,
            search: None,
            gone: None,
            copying: None,
            last: None,
        }
    }

    pub fn open(&mut self, folder: PathBuf) {
        self.folder = folder;
    }

    /// Reads anew what there is.
    pub fn look(&mut self) {
        self.moments = history::moments();
        self.enabled = history::enabled();
        self.unsupported = history::unsupported();
        if self.chosen.is_none_or(|c| !self.moments.contains(&c)) {
            self.chosen = self.moments.first().copied();
            self.gone = None;
        }
        self.list = None;
    }

    pub fn listen(&mut self, s: &mut Session) {
        if let Some(found) = self.search.as_ref().and_then(|(_, r)| r.try_recv().ok()) {
            self.search = None;
            self.gone = self.chosen.map(|c| (c, found));
        }
        if let Some(end) = self.copying.as_ref().and_then(|r| r.try_recv().ok()) {
            self.copying = None;
            s.own = None;
            s.notice = Some(match end {
                Ok(to) => {
                    let text = format!("Geri getirildi: {}", to.display());
                    self.last = Some(to);
                    (text, false)
                }
                Err(e) => (e, true),
            });
            self.list = None;
            self.gone = None;
        }
    }

    fn past(&self) -> Option<Past> {
        Some(Past { old: past_home(self.chosen?, &self.person.home)?, now: self.person.home.clone() })
    }

    /// What stands in the way of showing a history. True when nothing does.
    fn ready(&mut self, s: &mut Session, ui: &mut Ui) -> bool {
        if let Some(why) = &self.unsupported {
            title(ui, "Dosya geçmişi yok");
            ui.label(why);
            return false;
        }
        if self.chosen.and_then(|c| past_home(c, &self.person.home)).is_some_and(|p| p.is_dir()) {
            return true;
        }
        title(ui, "Henüz geçmiş yok");
        ui.label(if self.enabled {
            "Her saat başına bir kayıt alınır. İsterseniz ilkini şimdi alın."
        } else {
            "Saatlik kayıtlar kapalı. Geçmiş ayarlarından açabilir ya da şimdi bir kayıt alabilirsiniz."
        });
        ui.add_space(8.0);
        self.take(s, ui);
        false
    }

    fn take(&self, s: &mut Session, ui: &mut Ui) {
        if main_button(ui, "Şimdi kaydet", s.job.is_none()).clicked() {
            s.start("Kayıt alınıyor", Ask::TakeMoment);
        }
    }

    fn moment_box(&mut self, s: &mut Session, ui: &mut Ui) {
        let shown = self.chosen.map(|c| s.day(c)).unwrap_or_default();
        ComboBox::from_id_salt("moment").selected_text(shown).width(190.0).show_ui(ui, |ui| {
            for m in self.moments.clone() {
                if ui.selectable_label(self.chosen == Some(m), s.day(m)).clicked() {
                    self.chosen = Some(m);
                    self.list = None;
                    if let Some((stop, _)) = self.search.take() {
                        stop.store(true, Ordering::Relaxed);
                    }
                }
            }
        });
    }

    pub fn browse(&mut self, s: &mut Session, ui: &mut Ui) {
        if !self.ready(s, ui) {
            return;
        }
        let Some(past) = self.past() else { return };
        title(ui, "Dosyalarınızın eski halleri");
        quiet(ui, "Geri getirilen dosya bugünkünün üzerine yazılmaz, yanına tarihiyle konur.");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            self.moment_box(s, ui);
            ui.checkbox(&mut self.only_changes, "Yalnızca silinen ve değişenler");
        });
        ui.add_space(4.0);
        let mut go: Option<PathBuf> = None;
        ui.horizontal_wrapped(|ui| {
            if ui.link("Ev klasörü").clicked() {
                go = Some(PathBuf::new());
            }
            let mut so_far = PathBuf::new();
            for part in &self.folder {
                so_far.push(part);
                ui.label("/");
                if ui.link(part.to_string_lossy()).clicked() {
                    go = Some(so_far.clone());
                }
            }
        });
        let list = self.list.get_or_insert_with(|| past.list(&self.folder).map_err(|e| format!("{e:#}")));
        match list {
            Err(e) => {
                ui.label(format!("Bu klasör o tarihte yoktu ya da okunamıyor. {e}"));
            }
            Ok(list) => {
                let only = self.only_changes;
                let shown: Vec<Entry> = list.iter().filter(|e| !only || e.folder || e.change != Change::Same).cloned().collect();
                if shown.is_empty() {
                    ui.add_space(8.0);
                    ui.label(if only { "Burada silinen ya da değişen dosya yok." } else { "Bu klasör boştu." });
                }
                let (opened, wanted) = self.rows(s, ui, &shown, false);
                go = opened.or(go);
                if let Some(path) = wanted {
                    self.restore(s, ui, past, path);
                }
            }
        }
        if let Some(folder) = go {
            self.folder = folder;
            self.list = None;
        }
    }

    /// The folder that was opened, and what should come back.
    fn rows(&self, s: &mut Session, ui: &mut Ui, list: &[Entry], whole_path: bool) -> (Option<PathBuf>, Option<PathBuf>) {
        let p = palette(ui);
        let (mut go, mut wanted) = (None, None);
        for e in list.iter().take(MOST) {
            ui.separator();
            row(ui, |ui| {
                let button = Button::new("Geri getir");
                // A folder that is still there is opened instead.
                let may = e.change != Change::Same;
                if may {
                    let r = ui.add_enabled(self.copying.is_none(), button);
                    if r.on_hover_text(format!("{} geri getir", e.name)).clicked() {
                        wanted = Some(e.path.clone());
                    }
                }
                let word = match e.change {
                    Change::Deleted => RichText::new("silinmiş").color(p.bad),
                    Change::Changed => RichText::new("değişmiş").color(p.fox),
                    Change::Same => RichText::new(""),
                };
                ui.label(word);
                if !e.folder {
                    let about = format!("{}, {}", s.day(e.modified), human(e.size));
                    ui.label(RichText::new(about).color(p.quiet));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let name = if whole_path { e.path.display().to_string() } else { e.name.clone() };
                    if e.folder && !whole_path {
                        let text = RichText::new(format!("{name}/")).font(theme::strong(theme::BODY)).color(p.text);
                        if ui.add(egui::Link::new(text)).clicked() {
                            go = Some(e.path.clone());
                        }
                    } else {
                        ui.add(egui::Label::new(name).truncate());
                    }
                });
            });
        }
        if list.len() > MOST {
            ui.separator();
            quiet(ui, format!("{} öge daha var.", list.len() - MOST));
        }
        (go, wanted)
    }

    fn restore(&mut self, s: &mut Session, ui: &Ui, past: Past, path: PathBuf) {
        let date = self.chosen.map(|c| s.day(c)).unwrap_or_default();
        let (tell, told) = channel();
        let ctx = ui.ctx().clone();
        s.notice = None;
        s.own = Some(format!("{} geri getiriliyor", path.display()));
        self.copying = Some(told);
        thread::spawn(move || {
            let _ = tell.send(past.restore(&path, &date).map_err(|e| format!("{e:#}")));
            ctx.request_repaint();
        });
    }

    pub fn deleted(&mut self, s: &mut Session, ui: &mut Ui) {
        if !self.ready(s, ui) {
            return;
        }
        let Some(past) = self.past() else { return };
        title(ui, "Silinenler");
        quiet(ui, "Seçtiğiniz tarihte olup bugün yerinde olmayanlar. Taşıdığınız ya da adını değiştirdiğiniz dosyalar da burada görünür. Gizli klasörlere bakılmaz.");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            self.moment_box(s, ui);
            if self.search.is_some() {
                ui.spinner();
                ui.label("Klasörlere bakılıyor");
            }
        });
        let searched = self.gone.as_ref().is_some_and(|(m, _)| Some(*m) == self.chosen);
        if !searched && self.search.is_none() {
            let (tell, told) = channel();
            let stop = Arc::new(AtomicBool::new(false));
            self.search = Some((stop.clone(), told));
            let (ctx, past) = (ui.ctx().clone(), past.clone());
            thread::spawn(move || {
                let _ = tell.send(past.deleted(MOST, &stop));
                ctx.request_repaint();
            });
        }
        if !searched {
            return;
        }
        let list = self.gone.as_ref().map(|(_, l)| l.clone()).unwrap_or_default();
        ui.add_space(4.0);
        if list.is_empty() {
            ui.label("O tarihten beri silinen bir şey yok.");
        } else if list.len() == MOST {
            quiet(ui, format!("İlk {MOST} öge gösteriliyor."));
        }
        if let (_, Some(path)) = self.rows(s, ui, &list, true) {
            self.restore(s, ui, past, path);
        }
    }

    pub fn settings(&mut self, s: &mut Session, ui: &mut Ui, forget: &mut bool) {
        title(ui, "Geçmiş ayarları");
        if let Some(why) = &self.unsupported {
            ui.label(why);
            return;
        }
        let mut on = self.enabled;
        ui.add_enabled_ui(s.job.is_none(), |ui| {
            if ui.checkbox(&mut on, "Her saat kaydet").changed() {
                s.start("Ayar değiştiriliyor", Ask::KeepHistory(on));
            }
        });
        quiet(ui, "Son 24 saatin, 7 günün ve 6 haftanın birer kaydı saklanır. Bu ayar bütün kullanıcılar içindir. Kapatınca eldeki kayıtlar eskidikçe silinir.");
        ui.add_space(8.0);
        self.take(s, ui);

        heading(ui, "Diskteki yeri");
        ui.label("Bir kayıt ilk anda yer tutmaz. Sildiğiniz ve değiştirdiğiniz dosyalar ise onu tutan kayıtlar gidene kadar, altı haftaya kadar, diskte kalır. Boş yer azalınca en eski kayıtlar kendiliğinden silinir.");
        ui.label("Gizli kalması gereken bir dosyayı sildiyseniz ya da sonradan başkalarına kapattıysanız geçmişi de silin: eski hali eski izinleriyle durur.");
        ui.horizontal(|ui| {
            ui.label(format!("{} kayıt var.", self.moments.len()));
            if ui.add_enabled(s.job.is_none() && !self.moments.is_empty(), Button::new("Bütün geçmişi sil")).clicked() {
                *forget = true;
            }
        });

        heading(ui, "Nelere yaramaz");
        ui.label("Geçmiş aynı diskte durur. Disk bozulursa o da gider; bunun için USB diske yedek alın.");
        if let Some(last) = self.last.as_ref().and_then(|l| l.parent()) {
            ui.add_space(8.0);
            if ui.button("Son geri getirilenin klasörünü aç").clicked() {
                show_in_files(Path::new(last));
            }
        }
    }
}
