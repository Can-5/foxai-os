//! The page of the backup on a removable disk.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use eframe::egui::{self, Align, Button, Layout, RichText, TextEdit, Ui};
use foxai_ui::theme::palette;
use foxai_ui::{Session, heading, main_button, quiet, row, title};
use foxai_update_core::system::{now, run};
use foxai_update_core::tidy::human;

use crate::disk::{self, Drive, Saved, Store};
use crate::{Person, show_in_files};

enum News {
    Progress(String),
    Opened(Box<Store>, Vec<Saved>),
    Contents(String, Vec<(String, bool)>),
    Brought(PathBuf),
    Done(String),
    Failed(String),
}

pub struct Outside {
    person: Person,
    drives: Vec<Drive>,
    chosen: Option<PathBuf>,
    /// Whose backup on it: normally the person's own.
    name: String,
    password: String,
    again: String,
    store: Option<Store>,
    saved: Vec<Saved>,
    /// Of the backup with this name.
    contents: Option<(String, Vec<(String, bool)>)>,
    work: Option<(Receiver<News>, disk::Stop)>,
    last: Option<PathBuf>,
}

impl Outside {
    pub fn new(person: Person) -> Outside {
        Outside {
            name: person.name.clone(),
            person,
            drives: vec![],
            chosen: None,
            password: String::new(),
            again: String::new(),
            store: None,
            saved: vec![],
            contents: None,
            work: None,
            last: None,
        }
    }

    pub fn look(&mut self) {
        if self.work.is_some() {
            return;
        }
        self.drives = disk::drives(&self.person.name);
        let there = |path: &PathBuf| self.drives.iter().any(|d| d.path == *path);
        if !self.chosen.as_ref().is_some_and(there) {
            self.choose(self.drives.first().map(|d| d.path.clone()));
        }
    }

    fn choose(&mut self, drive: Option<PathBuf>) {
        // After a new installation the login may have another name.
        let names = drive.as_deref().map(Store::names).unwrap_or_default();
        self.name = if names.contains(&self.person.name) { None } else { names.into_iter().next() }.unwrap_or_else(|| self.person.name.clone());
        self.chosen = drive;
        self.store = None;
        self.saved.clear();
        self.contents = None;
        self.password.clear();
        self.again.clear();
    }

    /// When the window closes: restic ends by itself and takes its lock away.
    pub fn close(&mut self) {
        let Some((told, stop)) = self.work.take() else { return };
        stop.stop();
        let end = Instant::now() + Duration::from_secs(10);
        while !matches!(told.recv_timeout(end.saturating_duration_since(Instant::now())), Ok(News::Done(_) | News::Failed(_) | News::Brought(_) | News::Opened(..) | News::Contents(..)) | Err(_)) {}
    }

    pub fn listen(&mut self, s: &mut Session) {
        while let Some(news) = self.work.as_ref().and_then(|(r, _)| r.try_recv().ok()) {
            if let News::Progress(line) = news {
                s.own = Some(line);
                continue;
            }
            self.work = None;
            s.own = None;
            match news {
                News::Progress(_) => {}
                News::Opened(store, saved) => {
                    self.store = Some(*store);
                    self.saved = saved;
                    self.password.clear();
                    self.again.clear();
                }
                News::Contents(id, list) => self.contents = Some((id, list)),
                News::Brought(to) => {
                    s.notice = Some((format!("Geri getirildi: {}", to.display()), false));
                    self.last = Some(to);
                }
                News::Done(text) => {
                    s.notice = Some((text, false));
                    self.reopen(s);
                }
                News::Failed(why) => s.notice = Some((why, true)),
            }
        }
    }

    /// Reads the list again after it has grown.
    fn reopen(&mut self, s: &mut Session) {
        let Some(store) = self.store.clone() else { return };
        self.contents = None;
        let notice = s.notice.take();
        self.begin(s, "Yedekler okunuyor", store.stop.clone(), move |_| {
            let saved = store.list()?;
            Ok(News::Opened(Box::new(store), saved))
        });
        s.notice = notice;
    }

    fn begin(
        &mut self,
        s: &mut Session,
        what: &str,
        stop: disk::Stop,
        work: impl FnOnce(&dyn Fn(String)) -> Result<News> + Send + 'static,
    ) {
        let (tell, told): (Sender<News>, _) = channel();
        self.work = Some((told, stop));
        s.own = Some(what.into());
        s.notice = None;
        let ctx = s.ctx.clone();
        thread::spawn(move || {
            let say = |n: News| {
                let _ = tell.send(n);
                ctx.request_repaint();
            };
            let end = work(&|line| say(News::Progress(line)));
            say(end.unwrap_or_else(|e| News::Failed(format!("{e:#}"))));
        });
    }

    pub fn show(&mut self, s: &mut Session, ui: &mut Ui) {
        title(ui, "USB diske yedek");
        quiet(ui, "Ev klasörünüz parolayla şifrelenip takılı diske kopyalanır. Her seferinde yalnızca değişenler yazılır, diskteki başka dosyalara dokunulmaz.");
        ui.add_space(10.0);
        let free = self.work.is_none();
        if self.drives.is_empty() {
            ui.label("Takılı bir disk görünmüyor. Diski takın ve dosya yöneticisinde bir kez açın.");
            if ui.button("Yeniden bak").clicked() {
                self.look();
            }
            return;
        }
        for d in self.drives.clone() {
            let there = !Store::names(&d.path).is_empty();
            let text = format!("{}  ({} boş{})", d.name, human(d.free), if there { ", yedek var" } else { "" });
            if ui.add_enabled(free, egui::RadioButton::new(self.chosen.as_ref() == Some(&d.path), text)).clicked() {
                self.choose(Some(d.path));
            }
        }
        if let Some((_, stop)) = &self.work {
            ui.add_space(8.0);
            if ui.button("Durdur").clicked() {
                stop.stop();
            }
        }
        let Some(drive) = self.chosen.clone() else { return };
        match self.store.clone() {
            None => self.enter(s, ui, drive, free),
            Some(store) => self.opened(s, ui, store, free),
        }
    }

    fn enter(&mut self, s: &mut Session, ui: &mut Ui, drive: PathBuf, free: bool) {
        let mut names = Store::names(&drive);
        if !names.is_empty() && !names.contains(&self.person.name) {
            names.push(self.person.name.clone());
        }
        let there = Store::exists(&drive, &self.name);
        heading(ui, if there { "Yedeği aç" } else { "Yeni yedek" });
        if names.len() > 1 {
            ui.horizontal(|ui| {
                ui.add_sized([120.0, 34.0], egui::Label::new("Kimin").halign(Align::Min));
                for n in names {
                    let text = if Store::exists(&drive, &n) { n.clone() } else { format!("{n} (yeni)") };
                    if ui.add_enabled(free, egui::RadioButton::new(self.name == n, text)).clicked() {
                        self.name = n;
                    }
                }
            });
        }
        if !there {
            ui.label("Bir parola belirleyin. Parola hiçbir yere yazılmaz; unutursanız yedek bir daha açılamaz.");
        }
        let field = |ui: &mut Ui, name: &str, text: &mut String| {
            ui.horizontal(|ui| {
                let label = ui.add_sized([120.0, 34.0], egui::Label::new(name).halign(Align::Min));
                ui.add_enabled(free, TextEdit::singleline(text).password(true).desired_width(240.0)).labelled_by(label.id)
            })
            .inner
        };
        let mut last = field(ui, "Parola", &mut self.password);
        if !there {
            last = field(ui, "Yeniden", &mut self.again);
            if !self.password.is_empty() && self.password.chars().count() < 8 {
                quiet(ui, "En az 8 karakter olmalı.");
            } else if !self.again.is_empty() && self.again != self.password {
                quiet(ui, "İki parola aynı değil.");
            }
        }
        let good = if there { !self.password.is_empty() } else { self.password.chars().count() >= 8 && self.again == self.password };
        let sent = last.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (main_button(ui, if there { "Aç" } else { "Yedeği oluştur" }, free && good).clicked() || sent) && free && good {
            let (user, password) = (self.name.clone(), self.password.clone());
            let what = if there { "Yedek açılıyor" } else { "Yedek hazırlanıyor" };
            self.begin(s, what, disk::Stop::default(), move |_| {
                let store = Store::open(&drive, &user, &password)?;
                let saved = store.list()?;
                Ok(News::Opened(Box::new(store), saved))
            });
        }
    }

    fn opened(&mut self, s: &mut Session, ui: &mut Ui, mut store: Store, free: bool) {
        // Each job can be stopped on its own.
        store.stop = disk::Stop::default();
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if main_button(ui, "Şimdi yedekle", free).clicked() {
                let (store, home) = (store.clone(), self.person.home.clone());
                self.begin(s, "Yedekleniyor", store.stop.clone(), move |say| store.save(&home, say).map(News::Done));
            }
            let check = Button::new("Yedeği denetle");
            if ui.add_enabled(free && !self.saved.is_empty(), check).on_hover_text("Yedeğin tamamını yeniden okur. Büyük yedeklerde uzun sürer.").clicked() {
                let store = store.clone();
                self.begin(s, "Yedeğin tamamı okunuyor", store.stop.clone(), move |_| {
                    store.check()?;
                    Ok(News::Done("Yedek sağlam, her baytı okundu.".into()))
                });
            }
            if let Some(last) = &self.last
                && ui.button("Geri getirilenleri aç").clicked()
            {
                show_in_files(last);
            }
        });
        quiet(ui, "Çöp kutusu ve programların önbellekleri yedeklenmez. Diski çıkarmadan önce işin bitmesini bekleyin.");
        heading(ui, "Yedekler");
        if self.saved.is_empty() {
            ui.label("Bu diskte henüz yedek yok.");
        }
        let p = palette(ui);
        for saved in self.saved.clone() {
            ui.separator();
            let open = self.contents.as_ref().is_some_and(|(id, _)| *id == saved.id);
            row(ui, |ui| {
                if ui.add_enabled(free, Button::new("Tümünü geri getir")).clicked() {
                    self.bring(s, &store, &saved, None);
                }
                if ui.add_enabled(free, Button::new(if open { "Kapat" } else { "İçine bak" })).clicked() {
                    if open {
                        self.contents = None;
                    } else {
                        let (store, saved) = (store.clone(), saved.clone());
                        self.begin(s, "Yedeğin içi okunuyor", store.stop.clone(), move |_| {
                            Ok(News::Contents(saved.id.clone(), store.contents(&saved)?))
                        });
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.label(saved.when()));
            });
            if !open {
                continue;
            }
            for (name, folder) in self.contents.as_ref().map(|c| c.1.clone()).unwrap_or_default() {
                row(ui, |ui| {
                    if ui.add_enabled(free, Button::new("Geri getir")).clicked() {
                        self.bring(s, &store, &saved, Some((name.clone(), folder)));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add_space(16.0);
                        let shown = if folder { format!("{name}/") } else { name.clone() };
                        let color = if name.starts_with('.') { p.quiet } else { p.text };
                        ui.add(egui::Label::new(RichText::new(shown).color(color)).truncate());
                    });
                });
            }
        }
    }

    fn bring(&mut self, s: &mut Session, store: &Store, saved: &Saved, what: Option<(String, bool)>) {
        let (store, saved) = (store.clone(), saved.clone());
        let to = self.person.home.join("Yedekten gelenler").join(stamp());
        self.begin(s, "Geri getiriliyor", store.stop.clone(), move |say| {
            store.bring(&saved, what.as_ref().map(|(n, f)| (n.as_str(), *f)), Path::new(&to), say)?;
            Ok(News::Brought(to))
        });
    }
}

/// A new folder for everything that is brought back.
fn stamp() -> String {
    let t = run("date", &["+%Y-%m-%d %H.%M.%S"]).unwrap_or_default();
    if t.trim().is_empty() { now().to_string() } else { t.trim().into() }
}
