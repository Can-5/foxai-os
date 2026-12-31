//! FoxAI Hello: the window for updates, history and resource use.

mod app;
mod pages;
mod track;
mod usage;

fn main() -> eframe::Result {
    foxai_ui::open("org.foxai.Hello", "FoxAI Hello", app::App::new)
}
