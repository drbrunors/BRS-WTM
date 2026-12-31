//! Seções de visita da aba Ferramentas do Sistema.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText, Ui};
use wtm_core::clock::ClockReport;
use wtm_core::health::HealthReport;
use wtm_core::net_test::NetTestReport;
use wtm_core::printers::{PortTest, PrinterReport};
use wtm_core::protection_check::ProtectionReport;

use crate::background::Task;

/// When the service is absent, the window itself raises store alerts.
pub fn maybe_alert() {
    static LAST: Mutex<Option<(Instant, wtm_core::store_alerts::RateLimit)>> = Mutex::new(None);
    let Ok(mut slot) = LAST.lock() else {
        return;
    };
    let now = Instant::now();
    if slot
        .as_ref()
        .is_some_and(|(at, _)| now.saturating_duration_since(*at) < Duration::from_secs(60))
    {
        return;
    }
    let thresholds = wtm_core::store_alerts::AlertThresholds::default();
    let cooldown = Duration::from_secs(thresholds.cooldown_secs);
    let entry = slot.get_or_insert_with(|| (now, wtm_core::store_alerts::RateLimit::default()));
    entry.0 = now;
    let due: Vec<_> = wtm_core::store_alerts::current(&thresholds)
        .into_iter()
        .filter(|alert| entry.1.allow(&alert.key, now, cooldown))
        .collect();
    drop(slot);
    for alert in due {
        let _ = notify_rust::Notification::new()
            .appname("BRS WTM")
            .summary("BRS WTM")
            .body(&alert.message)
            .show();
    }
}

#[derive(Default)]
pub struct Panel {
    health: Option<HealthReport>,
    protection: Option<ProtectionReport>,
    network: Option<NetTestReport>,
    printers: Option<PrinterReport>,
    clock: Option<ClockReport>,
    port: Option<PortTest>,
    hosts: String,
    selected_printer: String,
    port_target: String,
    confirm_sync: bool,
    confirm_page: bool,
    health_job: Task<HealthReport>,
    protection_job: Task<ProtectionReport>,
    network_job: Task<NetTestReport>,
    printers_job: Task<PrinterReport>,
    clock_job: Task<ClockReport>,
    action_job: Task<String>,
    pub log: String,
}

impl Panel {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        ask_spooler: &mut dyn FnMut(wtm_core::sys_tools::ToolAction),
    ) {
        self.poll();
        if self.hosts.is_empty() {
            self.hosts = wtm_core::net_test::load_extra_hosts().join(", ");
        }

        crate::theme::section(ui, crate::i18n::tr("Health report"));
        ui.horizontal_wrapped(|ui| {
            if ui.button(crate::i18n::tr("Run health report")).clicked() {
                self.health_job
                    .start(ui.ctx(), || Ok(wtm_core::health::collect()));
            }
            if ui.button(crate::i18n::tr("Protection checklist")).clicked() {
                self.protection_job
                    .start(ui.ctx(), || Ok(wtm_core::protection_check::collect()));
            }
        });
        if self.health_job.busy() || self.protection_job.busy() {
            ui.label(crate::i18n::tr("Working…"));
        }
        if let Some(health) = &self.health {
            let color = match health.level {
                wtm_core::health::HealthLevel::Green => crate::theme::good(),
                wtm_core::health::HealthLevel::Yellow => crate::theme::warn(),
                wtm_core::health::HealthLevel::Red => crate::theme::bad(),
            };
            ui.colored_label(
                color,
                format!(
                    "{} {} ({})",
                    crate::i18n::tr("Score"),
                    health.score,
                    health.level.as_str()
                ),
            );
            for reason in &health.reasons {
                ui.label(reason);
            }
            for volume in &health.volumes {
                ui.weak(format!(
                    "{}  {:.0}%  {}",
                    volume.root,
                    volume.free_percent,
                    crate::i18n::bytes(volume.free_bytes as f64)
                ));
            }
        }
        if let Some(protection) = &self.protection {
            ui.add_space(4.0);
            for item in &protection.items {
                let color = if item.ok {
                    crate::theme::good()
                } else {
                    crate::theme::warn()
                };
                ui.colored_label(color, format!("{}: {}", item.name, item.detail));
            }
            if !protection.third_party_av.is_empty() {
                ui.label(format!(
                    "{}: {}",
                    crate::i18n::tr("Third-party antivirus"),
                    protection.third_party_av.join(", ")
                ));
            }
        }

        ui.add_space(8.0);
        crate::theme::section(ui, crate::i18n::tr("Network test"));
        ui.horizontal(|ui| {
            ui.label(crate::i18n::tr("Extra hosts"));
            ui.text_edit_singleline(&mut self.hosts);
            if ui.button(crate::i18n::tr("Run network test")).clicked() {
                let hosts: Vec<String> = self
                    .hosts
                    .split([',', ';', ' '])
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect();
                let _ = wtm_core::net_test::save_extra_hosts(&hosts);
                self.network_job
                    .start(ui.ctx(), move || Ok(wtm_core::net_test::run(&hosts)));
            }
        });
        if let Some(net) = &self.network {
            if let Some(gw) = &net.gateway {
                ui.label(format!("{} {gw}", crate::i18n::tr("Gateway")));
            }
            for ping in &net.pings {
                let color = if ping.ok {
                    crate::theme::good()
                } else {
                    crate::theme::bad()
                };
                let label = if ping.role.is_empty() {
                    ping.target.clone()
                } else {
                    format!("{} {}", ping.role, ping.target)
                };
                ui.colored_label(
                    color,
                    format!(
                        "{}  {}",
                        label,
                        ping.latency_ms
                            .map(|ms| format!("{ms:.0} ms"))
                            .unwrap_or_else(|| ping.detail.clone())
                    ),
                );
            }
            for dns in &net.dns {
                ui.label(format!(
                    "DNS {}  {}",
                    dns.name,
                    if dns.ok {
                        dns.addresses.join(", ")
                    } else {
                        dns.detail.clone()
                    }
                ));
            }
        }

        ui.add_space(8.0);
        crate::theme::section(ui, crate::i18n::tr("Clock"));
        if ui.button(crate::i18n::tr("Read clock")).clicked() {
            self.clock_job
                .start(ui.ctx(), || Ok(wtm_core::clock::report()));
        }
        if let Some(clock) = &self.clock {
            ui.label(format!("{}  ·  {}", clock.local_time, clock.timezone));
            ui.label(format!(
                "{}: {}  ·  {}: {}",
                crate::i18n::tr("Sync source"),
                clock.sync_source,
                crate::i18n::tr("Last sync"),
                clock.last_sync
            ));
            ui.label(&clock.ntp_detail);
        }
        if ui.button(crate::i18n::tr("Synchronize time")).clicked() {
            self.confirm_sync = true;
        }

        ui.add_space(8.0);
        crate::theme::section(ui, crate::i18n::tr("Printer diagnostics"));
        if ui.button(crate::i18n::tr("List printers")).clicked() {
            self.printers_job.start(ui.ctx(), wtm_core::printers::list);
        }
        if let Some(report) = &self.printers {
            for printer in &report.printers {
                let selected = self.selected_printer == printer.name;
                if ui
                    .selectable_label(
                        selected,
                        format!(
                            "{}  ·  {}  ·  {}  ·  {}  ·  {} {}",
                            printer.name,
                            printer.driver,
                            printer.port,
                            printer.status,
                            printer.jobs,
                            crate::i18n::tr("jobs")
                        ),
                    )
                    .clicked()
                {
                    self.selected_printer = printer.name.clone();
                    if self.port_target.is_empty()
                        && let Some(host) =
                            wtm_core::printers::host_from_printer_port(&printer.port)
                    {
                        self.port_target = host;
                    }
                }
            }
        }
        ui.horizontal(|ui| {
            if ui.button(crate::i18n::tr("Print test page")).clicked()
                && !self.selected_printer.is_empty()
            {
                self.confirm_page = true;
            }
            ui.label(crate::i18n::tr("Port 9100"));
            ui.text_edit_singleline(&mut self.port_target);
            if ui.button(crate::i18n::tr("Test port")).clicked() {
                let target = self.port_target.clone();
                self.port = Some(wtm_core::printers::test_port_9100(&target));
            }
        });
        if let Some(port) = &self.port {
            ui.label(format!(
                "{}:{}  {}",
                port.host,
                port.port,
                if port.ok {
                    crate::i18n::tr("open")
                } else {
                    port.detail.as_str()
                }
            ));
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(crate::i18n::tr("Restart print spooler"))
                .clicked()
            {
                ask_spooler(wtm_core::sys_tools::ToolAction::SpoolerRestart);
            }
            if ui.button(crate::i18n::tr("Clear print queue")).clicked() {
                ask_spooler(wtm_core::sys_tools::ToolAction::SpoolerReset);
            }
        });

        ui.add_space(8.0);
        crate::theme::section(ui, crate::i18n::tr("Visit report"));
        ui.horizontal_wrapped(|ui| {
            if ui.button(crate::i18n::tr("Write visit report")).clicked() {
                self.action_job.start(ui.ctx(), || {
                    let report = wtm_core::visit::collect()?;
                    let (md, json) = wtm_core::visit::write_report(&report)?;
                    Ok(format!("{}\n{}", md.display(), json.display()))
                });
            }
            if ui.button(crate::i18n::tr("Append inventory row")).clicked() {
                self.action_job.start(ui.ctx(), || {
                    let row = wtm_core::visit::inventory_row()?;
                    let path = wtm_core::visit::visits_dir().join("inventario.csv");
                    if let Some(dir) = path.parent() {
                        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                    }
                    wtm_core::visit::append_inventory_csv(&path, &row)?;
                    Ok(path.display().to_string())
                });
            }
        });

        if self.confirm_sync {
            egui::Modal::new(egui::Id::unique("clock-sync-confirm")).show(ui.ctx(), |ui| {
                ui.heading(crate::i18n::tr("Confirm system change"));
                ui.label(crate::i18n::tr(
                    "Synchronizes this PC clock with the Windows time source (w32tm /resync).",
                ));
                ui.horizontal(|ui| {
                    if ui.button(crate::i18n::tr("Cancel")).clicked() {
                        self.confirm_sync = false;
                    }
                    if ui.button(crate::i18n::tr("Run")).clicked() {
                        self.confirm_sync = false;
                        if !wtm_core::launch::is_elevated() {
                            self.log =
                                crate::i18n::tr("Restart as administrator to run repair actions.")
                                    .into();
                        } else {
                            let started = std::time::Instant::now();
                            self.action_job.start(ui.ctx(), move || {
                                let result = wtm_core::clock::resync();
                                wtm_core::tools_log::record(
                                    "clock-sync",
                                    "w32tm /resync",
                                    started,
                                    &result,
                                    |t| t.clone(),
                                );
                                result
                            });
                        }
                    }
                });
            });
        }
        if self.confirm_page {
            let name = self.selected_printer.clone();
            egui::Modal::new(egui::Id::unique("print-page-confirm")).show(ui.ctx(), |ui| {
                ui.heading(crate::i18n::tr("Confirm system change"));
                ui.label(crate::i18n::format(
                    "Sends a test page to the printer {0}.",
                    std::slice::from_ref(&name),
                ));
                ui.horizontal(|ui| {
                    if ui.button(crate::i18n::tr("Cancel")).clicked() {
                        self.confirm_page = false;
                    }
                    if ui.button(crate::i18n::tr("Run")).clicked() {
                        self.confirm_page = false;
                        let started = std::time::Instant::now();
                        let printer = name.clone();
                        self.action_job.start(ui.ctx(), move || {
                            let result = wtm_core::printers::print_test_page(&printer);
                            wtm_core::tools_log::record(
                                "print-test-page",
                                &printer,
                                started,
                                &result,
                                |t| t.clone(),
                            );
                            result
                        });
                    }
                });
            });
        }

        if !self.log.is_empty() {
            ui.label(RichText::new(&self.log).monospace());
        }
    }

    fn poll(&mut self) {
        if let Some(result) = self.health_job.poll() {
            match result {
                Ok(v) => self.health = Some(v),
                Err(e) => self.log = e,
            }
        }
        if let Some(result) = self.protection_job.poll() {
            match result {
                Ok(v) => self.protection = Some(v),
                Err(e) => self.log = e,
            }
        }
        if let Some(result) = self.network_job.poll() {
            match result {
                Ok(v) => self.network = Some(v),
                Err(e) => self.log = e,
            }
        }
        if let Some(result) = self.printers_job.poll() {
            match result {
                Ok(v) => {
                    if self.selected_printer.is_empty()
                        && let Some(first) = v.printers.first()
                    {
                        self.selected_printer = first.name.clone();
                    }
                    self.printers = Some(v);
                }
                Err(e) => self.log = e,
            }
        }
        if let Some(result) = self.clock_job.poll() {
            match result {
                Ok(v) => self.clock = Some(v),
                Err(e) => self.log = e,
            }
        }
        if let Some(result) = self.action_job.poll() {
            self.log = match result {
                Ok(text) => text,
                Err(e) => e,
            };
        }
    }
}
