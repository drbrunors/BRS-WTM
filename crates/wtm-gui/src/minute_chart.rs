//! Minute charts used by device history. Kept after the Docker history view
//! was removed, because Performance still draws the same average/peak lines.

use eframe::egui;

const KEEP_MINUTES: i64 = 24 * 60;

/// One measure over the `span` minutes up to `now`: `points` are (minute,
/// average, peak), oldest first. The average is a line, the peak a faint
/// one behind it; a minute not recorded breaks both.
pub fn minute_chart(
    ui: &mut egui::Ui,
    title: &str,
    points: &[(i64, f32, f32)],
    now: i64,
    span: i64,
    color: egui::Color32,
    format: &dyn Fn(f32) -> String,
) {
    let span = span.max(1);
    ui.label(title);
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 60.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_stroke(
        rect,
        2.0,
        egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
        egui::StrokeKind::Inside,
    );
    let top = points
        .iter()
        .map(|p| p.2)
        .filter(|v| v.is_finite() && *v >= 0.0)
        .fold(0.0, f32::max);
    if points.is_empty() || top <= 0.0 {
        return;
    }
    let start = now - span;
    let x = |minute: i64| rect.left() + (minute - start) as f32 / span as f32 * rect.width();
    let y = |v: f32| rect.bottom() - 2.0 - v / top * (rect.height() - 4.0);
    let slots = condense(points, start, span, rect.width().max(1.0) as usize);
    let mut runs: Vec<&[Slot]> = Vec::new();
    let mut from = 0;
    for i in 1..=slots.len() {
        if i == slots.len() || slots[i].slot != slots[i - 1].slot + 1 {
            runs.push(&slots[from..i]);
            from = i;
        }
    }
    for run in runs {
        for (peak, stroke) in [
            (true, egui::Stroke::new(1.0, color.gamma_multiply(0.35))),
            (false, egui::Stroke::new(1.5, color)),
        ] {
            let line: Vec<egui::Pos2> = run
                .iter()
                .map(|p| egui::pos2(x(p.minute), y(if peak { p.peak } else { p.avg })))
                .collect();
            if line.len() == 1 {
                painter.circle_filled(line[0], 1.5, stroke.color);
            } else {
                painter.add(egui::Shape::line(line, stroke));
            }
        }
    }
    if let Some(pointer) = response.hover_pos() {
        let minute = start + ((pointer.x - rect.left()) / rect.width() * span as f32) as i64;
        let reach = (span as f32 / rect.width() * 2.0).ceil().max(2.0) as i64;
        let near = points
            .iter()
            .min_by_key(|p| (p.0 - minute).abs())
            .filter(|p| (p.0 - minute).abs() <= reach);
        let when = |m: i64| {
            if span > KEEP_MINUTES {
                day_clock(m)
            } else {
                clock(m)
            }
        };
        let text = match near {
            Some(&(m, avg, peak)) => crate::i18n::format(
                "{0}: average {1}, peak {2}",
                &[when(m), format(avg), format(peak)],
            ),
            None => crate::i18n::format("{0}: not recorded", &[when(minute)]),
        };
        response.on_hover_text(text);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Slot {
    slot: i64,
    minute: i64,
    avg: f32,
    peak: f32,
}

fn condense(points: &[(i64, f32, f32)], start: i64, span: i64, width: usize) -> Vec<Slot> {
    let per_minute = span <= width as i64;
    let mut out: Vec<Slot> = Vec::new();
    let mut count = 0u32;
    for &(minute, avg, peak) in points {
        if !avg.is_finite() || avg < 0.0 || !peak.is_finite() || peak < 0.0 {
            continue;
        }
        let slot = if per_minute {
            minute
        } else {
            let pixel = ((minute - start) as f64 / span as f64 * width as f64).floor() as i64;
            pixel.min(width as i64 - 1)
        };
        match out.last_mut() {
            Some(last) if last.slot == slot => {
                last.avg += avg;
                last.peak = last.peak.max(peak);
                count += 1;
            }
            _ => {
                if let Some(last) = out.last_mut() {
                    last.avg /= count as f32;
                }
                out.push(Slot {
                    slot,
                    minute,
                    avg,
                    peak,
                });
                count = 1;
            }
        }
    }
    if let Some(last) = out.last_mut() {
        last.avg /= count as f32;
    }
    out
}

fn day_clock(minute: i64) -> String {
    chrono::DateTime::from_timestamp(minute * 60, 0)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

fn clock(minute: i64) -> String {
    chrono::DateTime::from_timestamp(minute * 60, 0)
        .map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default()
}
