//! How much each part of a folder takes.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use eframe::egui::{self, Align, Layout, RichText, Ui};
use foxai_ui::theme::{self, palette};
use foxai_ui::{quiet, row, title};
use foxai_update_core::tidy::{human, size_of};

use crate::bar;

const MOST: usize = 200;

struct Part {
    name: String,
    folder: bool,
    size: u64,
}

pub struct Folders {
    home: PathBuf,
    /// From the home folder on.
    folder: PathBuf,
    parts: Vec<Part>,
    measuring: Option<Receiver<Part>>,
    started: bool,
    trouble: Option<String>,
}

impl Folders {
    pub fn new(home: PathBuf) -> Folders {
        Folders { home, folder: PathBuf::new(), parts: vec![], measuring: None, started: false, trouble: None }
    }

    pub fn open(&mut self, folder: PathBuf) {
        self.folder = folder;
    }

    fn measure(&mut self, ctx: &egui::Context) {
        self.started = true;
        self.parts.clear();
        self.trouble = None;
        let (tell, told) = channel();
        let dir = self.home.join(&self.folder);
        let list = match fs::read_dir(&dir) {
            Ok(list) => list,
            Err(e) => {
                self.trouble = Some(format!("Klasör okunamadı: {e}"));
                return;
            }
        };
        // An older measurement ends when it finds nobody listening.
        self.measuring = Some(told);
        let ctx = ctx.clone();
        thread::spawn(move || {
            for e in list.flatten() {
                let folder = e.file_type().is_ok_and(|t| t.is_dir());
                let part = Part { name: e.file_name().to_string_lossy().into_owned(), folder, size: size_of(&e.path()) };
                if tell.send(part).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
            drop(tell);
            ctx.request_repaint();
        });
    }

    pub fn show(&mut self, ui: &mut Ui) {
        if !self.started {
            self.measure(ui.ctx());
        }
        if let Some(told) = &self.measuring {
            loop {
                match told.try_recv() {
                    Ok(part) => self.parts.push(part),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.measuring = None;
                        break;
                    }
                }
            }
            self.parts.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
        }
        let p = palette(ui);
        let total: u64 = self.parts.iter().map(|x| x.size).sum();
        title(ui, &format!("{} {}", human(total), if self.measuring.is_some() { "ölçüldü, sürüyor" } else { "kullanılıyor" }));
        quiet(ui, "Ev klasörünüzün bölümleri, en büyüğü üstte. Silme işini dosya yöneticisinde yaparsınız.");
        let mut go = None;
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
            ui.add_space(12.0);
            if ui.button("Dosya yöneticisinde aç").clicked() {
                open(self.home.join(&self.folder));
            }
            if self.measuring.is_some() {
                ui.spinner();
            }
        });
        if let Some(why) = &self.trouble {
            ui.label(RichText::new(why).color(p.bad));
        } else if self.parts.is_empty() && self.measuring.is_none() {
            ui.label("Bu klasör boş.");
        }
        let largest = self.parts.first().map_or(1, |x| x.size.max(1));
        for part in self.parts.iter().take(MOST) {
            ui.add_space(4.0);
            row(ui, |ui| {
                ui.label(human(part.size));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if part.folder {
                        let text = RichText::new(format!("{}/", part.name)).font(theme::strong(theme::BODY)).color(p.text);
                        if ui.add(egui::Link::new(text)).clicked() {
                            go = Some(self.folder.join(&part.name));
                        }
                    } else {
                        ui.add(egui::Label::new(&part.name).truncate());
                    }
                });
            });
            bar(ui, part.size as f32 / largest as f32, 5.0);
        }
        if self.parts.len() > MOST {
            quiet(ui, format!("{} küçük öge daha var.", self.parts.len() - MOST));
        }
        if let Some(folder) = go {
            self.folder = folder;
            self.measure(ui.ctx());
        }
    }
}

fn open(path: impl AsRef<Path> + Send + 'static) {
    thread::spawn(move || {
        let _ = std::process::Command::new("xdg-open").arg(path.as_ref()).status();
    });
}
