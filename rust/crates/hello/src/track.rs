//! The picture of the update: a railway line. The system you can go back to,
//! the one that runs, and the next one behind a set of points.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Sense, Shape, Stroke, pos2, vec2};
use foxai_update_core::report::Report;
use foxai_update_core::state::Status;

use foxai_ui::theme::{self, Palette};

struct Stop {
    head: String,
    kernel: String,
    note: String,
}

struct Line {
    back: Option<Stop>,
    now: Stop,
    trying: bool,
    /// The flag says whether it is built, or only on offer.
    next: Option<(Stop, bool)>,
}

fn plan(r: &Report) -> Line {
    let short = |k: &str| k.trim_end_matches(".x86_64").to_string();
    let running = r.deployments.iter().find(|d| Some(&d.id) == r.running.as_ref());
    let trying = running.is_some_and(|d| d.status == Status::Trial);
    let back = r
        .deployments
        .iter()
        .filter(|d| d.status == Status::Good && Some(&d.id) != r.running.as_ref())
        .max_by_key(|d| d.created)
        .map(|d| Stop { head: "Geri dönüş".into(), kernel: short(&d.kernel), note: foxai_ui::day(d.created) });
    let now = Stop {
        head: if trying { "Deneniyor" } else { "Çalışan sistem" }.into(),
        kernel: short(&r.kernel),
        note: running.map(|d| foxai_ui::day(d.created)).unwrap_or_default(),
    };
    let staged = r.deployments.iter().find(|d| d.status == Status::Staged);
    let next = match staged {
        Some(d) => Some((
            Stop {
                head: "Sıradaki sistem".into(),
                kernel: short(&d.kernel),
                note: "Yeniden başlatınca denenecek".into(),
            },
            true,
        )),
        None if !r.available.is_empty() => Some((
            Stop {
                head: "Yeni güncelleme".into(),
                kernel: r.available.kernel_new.clone().unwrap_or_else(|| short(&r.kernel)),
                note: "Henüz hazırlanmadı".into(),
            },
            false,
        )),
        None => None,
    };
    Line { back, now, trying, next }
}

pub fn show(ui: &mut egui::Ui, report: &Report) {
    let p = theme::palette(ui);
    let line = plan(report);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 184.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let main_y = rect.top() + 104.0;
    let side_y = rect.top() + 14.0;
    // Without a system to go back to, the line begins at the running one.
    let stops = if line.back.is_some() { 3.0 } else { 2.0 };
    let third = rect.width() / stops;
    let x = |i: f32| rect.left() + 8.0 + third * i;
    let (from, now, next) = (pos2(x(0.0), main_y), pos2(x(stops - 2.0), main_y), pos2(x(stops - 1.0), side_y));
    let live = if line.trying { p.fox } else { p.blue };

    // Track ahead, whether or not a train will take it.
    painter.line_segment([now, pos2(rect.right(), main_y)], Stroke::new(3.0, p.line));
    if line.back.is_some() {
        painter.line_segment([from, now], Stroke::new(3.0, p.line));
    }
    if let Some((_, built)) = &line.next {
        let bend = [now, now + vec2(third * 0.45, 0.0), next - vec2(third * 0.45, 0.0), next];
        let points = curve(bend);
        if *built {
            painter.add(Shape::line(points, Stroke::new(4.0, p.fox)));
            painter.line_segment([next, pos2(rect.right(), side_y)], Stroke::new(4.0, p.fox));
        } else {
            painter.extend(Shape::dashed_line(&points, Stroke::new(2.0, p.fox), 7.0, 6.0));
        }
    }

    if let Some(s) = &line.back {
        painter.circle(from, 7.0, p.ground, Stroke::new(3.0, p.quiet));
        label(&painter, from, s, p.quiet, &p);
    }
    painter.circle_filled(now, 10.0, live);
    label(&painter, now, &line.now, live, &p);
    if let Some((s, _)) = &line.next {
        painter.circle(next, 8.0, p.ground, Stroke::new(3.5, p.fox));
        label(&painter, next, s, p.fox, &p);
    }

    // The same for a screen reader.
    let mut text = format!("{}: kernel {}", line.now.head, line.now.kernel);
    for s in line.next.iter().map(|(s, _)| s).chain(&line.back) {
        text.push_str(&format!(". {}: kernel {}. {}", s.head, s.kernel, s.note));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &text));
}

fn label(painter: &egui::Painter, at: Pos2, s: &Stop, head: Color32, p: &Palette) {
    let mut y = at.y + 15.0;
    for (text, font, color) in [
        (&s.head, FontId::proportional(theme::SMALL), head),
        (&s.kernel, theme::strong(theme::HEADING), p.text),
        (&s.note, FontId::proportional(theme::SMALL), p.quiet),
    ] {
        let r = painter.text(pos2(at.x - 8.0, y), Align2::LEFT_TOP, text, font, color);
        y = r.bottom() - 1.0;
    }
}

fn curve([a, b, c, d]: [Pos2; 4]) -> Vec<Pos2> {
    (0..=28)
        .map(|i| {
            let t = i as f32 / 28.0;
            let u = 1.0 - t;
            let v = a.to_vec2() * (u * u * u)
                + b.to_vec2() * (3.0 * u * u * t)
                + c.to_vec2() * (3.0 * u * t * t)
                + d.to_vec2() * (t * t * t);
            v.to_pos2()
        })
        .collect()
}
