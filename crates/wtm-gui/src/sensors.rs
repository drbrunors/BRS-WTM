//! Read-only sensors. Fan control was removed from BRS WTM.
use crate::backend::{Data, Panel, UiCommand};
use eframe::egui::{self, RichText, Ui};
use std::collections::{BTreeMap, HashMap, VecDeque};
use wtm_core::hardware::{HardwareReport, SensorKind, unix_ms};

#[derive(Default)]
pub struct SensorsView {
    power: crate::power_controls::PowerView,
    search: String,
    filter: Option<SensorKind>,
    observed_at: u64,
    history: HashMap<String, VecDeque<f32>>,
    extremes: HashMap<String, (f32, f32)>,
}

impl SensorsView {
    #[cfg(feature = "visual-tests")]
    #[cfg(test)]
    pub(crate) fn review_fixture(report: &HardwareReport) -> Self {
        let mut view = Self::default();
        for i in 0..120 {
            let mut sample = report.clone();
            sample.sampled_at_ms = report.sampled_at_ms.saturating_sub((120 - i) * 2000);
            for sensor in &mut sample.sensors {
                sensor.value = sensor
                    .value
                    .map(|v| v * (1.0 + (i as f32 * 0.12).sin() * 0.08));
            }
            view.observe(&sample);
        }
        view
    }

    /// Min and max start again from the current readings; the graphs keep
    /// their samples (observing the same sample again added it twice).
    fn reset_extremes(&mut self, report: &HardwareReport) {
        self.extremes = report
            .sensors
            .iter()
            .filter_map(|s| {
                let v = s.value.filter(|v| v.is_finite())?;
                Some((s.id.clone(), (v, v)))
            })
            .collect();
    }

    fn observe(&mut self, report: &HardwareReport) {
        if self.observed_at == report.sampled_at_ms {
            return;
        }
        self.observed_at = report.sampled_at_ms;
        for s in &report.sensors {
            if let Some(value) = s.value.filter(|v| v.is_finite()) {
                let values = self.history.entry(s.id.clone()).or_default();
                values.push_back(value);
                if values.len() > 120 {
                    values.pop_front();
                }
                let (min, max) = self.extremes.entry(s.id.clone()).or_insert((value, value));
                *min = min.min(value);
                *max = max.max(value);
            }
        }
        self.history
            .retain(|id, _| report.sensors.iter().any(|s| s.id == *id));
        self.extremes
            .retain(|id, _| report.sensors.iter().any(|s| s.id == *id));
    }
}

fn colour(kind: SensorKind) -> egui::Color32 {
    match kind {
        SensorKind::Temperature => crate::theme::ACCENT,
        SensorKind::Fan | SensorKind::Control => crate::theme::cpu(),
        SensorKind::Power | SensorKind::Voltage => crate::theme::good(),
        SensorKind::Clock => crate::theme::memory(),
        SensorKind::Load => crate::theme::net_rx(),
    }
}

/// A reading with its unit: fan speeds and clocks in whole numbers.
fn reading(kind: SensorKind, value: f32) -> String {
    match kind {
        SensorKind::Fan | SensorKind::Clock => format!("{value:.0} {}", kind.unit()),
        _ => crate::i18n::decimal(format!("{value:.1} {}", kind.unit())),
    }
}

/// The lowest and highest reading seen, e.g. `48.0 – 61.5 °C`.
fn range(kind: SensorKind, min: f32, max: f32) -> String {
    let digits = match kind {
        SensorKind::Fan | SensorKind::Clock => 0,
        _ => 1,
    };
    crate::i18n::decimal(format!("{min:.digits$} – {max:.digits$} {}", kind.unit()))
}

/// What the hardware helper's notice says when only the driver is missing.
const PAWNIO_MISSING: &str = "need the PawnIO driver, which is not installed.";

/// Why the CPU temperature is missing, and the two ways to get the driver.
fn pawnio_missing(ui: &mut Ui) {
    let color = crate::theme::warn();
    crate::overview::tinted(ui, color, |ui| {
        ui.horizontal(|ui| {
            crate::overview::disc(ui, color, "!", 22.0);
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::i18n::tr("CPU temperature needs the PawnIO driver"))
                            .size(15.0)
                            .color(crate::theme::text_color(ui, color)),
                    )
                    .wrap(),
                );
                ui.add(
                    egui::Label::new(crate::i18n::tr(
                        "CPU power and clocks and motherboard sensors need it too. After installing it, restart Windows or the BRS WTM service.",
                    ))
                    .wrap(),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.hyperlink_to(crate::i18n::tr("Get PawnIO"), "https://pawnio.eu");
                    let command = "winget install namazso.PawnIO";
                    if ui
                        .button(crate::i18n::tr("Copy install command"))
                        .on_hover_text(command)
                        .clicked()
                    {
                        ui.ctx().copy_text(command.into());
                    }
                });
            });
        });
    });
}

pub fn sensors(ui: &mut Ui, data: &Data, view: &mut SensorsView) -> Vec<UiCommand> {
    let report = &data.hardware;
    view.observe(report);
    let mut commands = Vec::new();
    let fresh = report.fresh(unix_ms());
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(if report.provider.is_empty() {
                crate::i18n::tr("Discovering hardware…")
            } else {
                &report.provider
            })
            .strong(),
        );
        if report.sampled_at_ms != 0 {
            let age = unix_ms().saturating_sub(report.sampled_at_ms) / 1000;
            ui.colored_label(
                crate::theme::text_color(
                    ui,
                    if fresh {
                        crate::theme::good()
                    } else {
                        crate::theme::bad()
                    },
                ),
                {
                    let __wtm_i18n_0 = &(if fresh {
                        crate::i18n::tr("Live")
                    } else {
                        crate::i18n::tr("Stale")
                    });
                    crate::i18n::format(
                        "{0} · {1}s ago",
                        &[__wtm_i18n_0.to_string(), format!("{}", age)],
                    )
                },
            );
        }
        if ui.button(crate::i18n::tr("Refresh sensors")).clicked() {
            commands.push(UiCommand::Load(Panel::Sensors));
        }
        if ui.button(crate::i18n::tr("Reset min/max")).clicked() {
            view.reset_extremes(report);
        }
    });
    let notice = match report.notice.split_once(PAWNIO_MISSING) {
        Some((_, rest)) => {
            pawnio_missing(ui);
            // Errors of single devices follow the sentence on the driver.
            rest.split_once("or Windows.")
                .map_or("", |(_, errors)| errors.trim())
        }
        None => report.notice.as_str(),
    };
    if !notice.is_empty() {
        ui.label(RichText::new(crate::i18n::message(notice).as_ref()).weak());
    }
    if !fresh && !report.sensors.is_empty() {
        ui.colored_label(
            crate::theme::text_color(ui, crate::theme::warn()),
            crate::i18n::tr("Readings are stale."),
        );
    }
    ui.add_space(0.0);
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut view.search)
                .hint_text(crate::i18n::tr("Find a device or sensor"))
                .desired_width(220.0),
        );
        crate::theme::choice(ui, &mut view.filter, None, crate::i18n::tr("All sensors"));
        for (kind, label) in [
            (SensorKind::Temperature, crate::i18n::tr("Temperatures")),
            (SensorKind::Fan, crate::i18n::tr("Fan RPM")),
            (SensorKind::Power, crate::i18n::tr("Power")),
            (SensorKind::Clock, crate::i18n::tr("Clocks")),
        ] {
            crate::theme::choice(ui, &mut view.filter, Some(kind), label);
        }
    });
    ui.add_space(0.0);
    let query = view.search.trim().to_lowercase();
    let mut devices: BTreeMap<&str, Vec<_>> = BTreeMap::new();
    for sensor in &report.sensors {
        if view.filter.is_none_or(|kind| kind == sensor.kind)
            && (query.is_empty()
                || sensor.name.to_lowercase().contains(&query)
                || sensor.device.to_lowercase().contains(&query))
        {
            devices.entry(&sensor.device).or_default().push(sensor);
        }
    }
    if report.sensors.is_empty() {
        crate::theme::card(ui, crate::i18n::tr("Hardware discovery"), |ui| {
            ui.label(crate::i18n::tr("No sensor readings yet"));
            ui.weak(crate::i18n::tr("The optional hardware provider supplies CPU, GPU, motherboard and storage sensors. NVIDIA driver telemetry is used when it is available."));
            if !data.elevated
                && ui
                    .button(crate::i18n::tr("Restart as administrator"))
                    .clicked()
            {
                commands.push(UiCommand::RestartElevated);
            }
        });
    } else if devices.is_empty() {
        ui.label(crate::i18n::tr("No matching sensors"));
    }
    for (device, mut readings) in devices {
        readings.sort_by(|a, b| {
            format!("{:?}", a.kind)
                .cmp(&format!("{:?}", b.kind))
                .then(a.name.cmp(&b.name))
        });
        crate::theme::card(ui, device, |ui| {
            let name_width = (ui.available_width() - 440.0).clamp(170.0, 380.0);
            egui::Grid::new(("sensors", device))
                .num_columns(4)
                .spacing([8.0, 4.0])
                .striped(true)
                .show(ui, |ui| {
                    for title in [
                        crate::i18n::tr("Sensor"),
                        crate::i18n::tr("Current"),
                        crate::i18n::tr("Min / max"),
                        crate::i18n::tr("Recent samples"),
                    ] {
                        ui.strong(title);
                    }
                    crate::theme::end_row(ui);
                    for sensor in readings {
                        ui.allocate_ui_with_layout(
                            egui::vec2(name_width, 22.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                let response = ui
                                    .add(
                                        egui::Label::new(&sensor.name)
                                            .truncate()
                                            .show_tooltip_when_elided(false),
                                    )
                                    .on_hover_text(format!("{}\n{}", sensor.name, sensor.id))
                                    .interact(egui::Sense::click());
                                crate::context_actions::menu(
                                    &response,
                                    ("sensor", &sensor.id),
                                    |ui| {
                                        crate::context_actions::copy(
                                            ui,
                                            crate::i18n::tr("Name"),
                                            || sensor.name.clone(),
                                        );
                                        if let Some(value) = sensor.value {
                                            crate::context_actions::copy(
                                                ui,
                                                crate::i18n::tr("Current"),
                                                || reading(sensor.kind, value),
                                            );
                                        }
                                        if crate::context_actions::action(
                                            ui,
                                            crate::i18n::tr("Reset min/max"),
                                        ) {
                                            view.extremes.remove(&sensor.id);
                                        }
                                    },
                                );
                            },
                        );
                        match sensor.value {
                            Some(v) => crate::theme::colored(
                                ui,
                                colour(sensor.kind),
                                reading(sensor.kind, v),
                            ),
                            None => ui.weak(crate::i18n::tr("Unavailable")),
                        };
                        ui.weak(view.extremes.get(&sensor.id).map_or_else(
                            || "—".into(),
                            |(min, max)| range(sensor.kind, *min, *max),
                        ));
                        ui.horizontal(|ui| {
                            let width = if ui.available_width() > 100.0 {
                                120.0
                            } else {
                                60.0
                            };
                            let (rect, _) = ui
                                .allocate_exact_size(egui::vec2(width, 22.0), egui::Sense::hover());
                            if let Some(values) = view.history.get(&sensor.id) {
                                let max = values.iter().copied().fold(1.0, f32::max) * 1.1;
                                crate::theme::sparkline(
                                    ui.painter(),
                                    rect,
                                    values,
                                    max,
                                    120,
                                    colour(sensor.kind),
                                );
                            }
                            crate::theme::fill_row(ui);
                        });
                        crate::theme::end_row(ui);
                    }
                });
        });
        ui.add_space(0.0);
    }
    ui.add_space(0.0);
    commands.extend(crate::power_controls::power_controls(
        ui,
        data,
        &mut view.power,
    ));
    commands
}

#[cfg(test)]
pub(crate) fn fixture() -> HardwareReport {
    use wtm_core::hardware::{FanChannel, Sensor};
    HardwareReport {
        provider: "Test hardware provider".into(),
        sampled_at_ms: unix_ms(),
        sensors: vec![
            Sensor {
                id: "temp".into(),
                device: "Graphics card".into(),
                name: "GPU core".into(),
                kind: SensorKind::Temperature,
                value: Some(54.0),
            },
            Sensor {
                id: "fan-rpm".into(),
                device: "Graphics card".into(),
                name: "Fan tachometer".into(),
                kind: SensorKind::Fan,
                value: Some(1200.0),
            },
            Sensor {
                id: "power".into(),
                device: "Graphics card".into(),
                name: "Board power".into(),
                kind: SensorKind::Power,
                value: Some(42.5),
            },
            Sensor {
                id: "voltage".into(),
                device: "Graphics card".into(),
                name: "Unavailable rail".into(),
                kind: SensorKind::Voltage,
                value: None,
            },
        ],
        channels: vec![FanChannel {
            id: "fan-control".into(),
            device: "Graphics card".into(),
            name: "GPU Fan 1".into(),
            min_percent: 30.0,
            max_percent: 100.0,
            writable: true,
            reason: String::new(),
        }],
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_uses_the_language_decimal_sign() {
        assert_eq!(range(SensorKind::Power, 39.14, 45.9), "39.1 – 45.9 W");
        let _tr = crate::i18n::scope(crate::i18n::Language::Portuguese);
        assert_eq!(range(SensorKind::Power, 39.14, 45.9), "39,1 – 45,9 W");
        assert_eq!(range(SensorKind::Fan, 1104.0, 1296.0), "1104 – 1296 RPM");
    }
}
