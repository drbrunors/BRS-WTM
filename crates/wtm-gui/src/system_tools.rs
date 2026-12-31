//! System tools tab for store support: status, inventory, repair and cleanup.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, RichText, Ui};
use wtm_core::sys_tools::{self, MachineInventory, MachineStatus, ToolAction, ToolProgress};

use crate::background::Task;

#[derive(Default)]
pub struct View {
    status: Option<MachineStatus>,
    inventory: Option<MachineInventory>,
    log: String,
    pending: Option<ToolAction>,
    extra_pending: Option<ToolAction>,
    queued: Option<(ToolAction, bool, bool)>,
    refresh_status: bool,
    job: Task<String>,
    status_job: Task<MachineStatus>,
    inventory_job: Task<MachineInventory>,
    drive: String,
    progress: Arc<Mutex<Progress>>,
    cancel: Arc<AtomicBool>,
    store: crate::store_panel::Panel,
}

#[derive(Default)]
struct Progress {
    percent: Option<f32>,
    lines: Vec<String>,
}

impl View {
    pub fn show(&mut self, ui: &mut Ui) {
        self.poll();
        if let Some((action, confirmed, extra)) = self.queued.take() {
            self.start(ui, action, confirmed, extra);
        }
        if self.refresh_status && !self.status_job.busy() {
            self.refresh_status = false;
            self.status_job
                .start(ui.ctx(), || Ok(sys_tools::machine_status()));
        }
        if self.status.is_none() && !self.status_job.busy() {
            self.status_job
                .start(ui.ctx(), || Ok(sys_tools::machine_status()));
        }

        ui.heading(crate::i18n::tr("System tools"));
        ui.label(crate::i18n::tr(
            "Support actions for this PC. Changes ask for confirmation, need administrator rights and are written to the BRS WTM log.",
        ));
        ui.add_space(8.0);

        if let Some(status) = &self.status {
            crate::theme::card(ui, crate::i18n::tr("This machine"), |ui| {
                ui.label(format!("{}  ·  {}", status.hostname, status.windows));
                ui.label(format!(
                    "{} {}  ·  {} {}  ·  {}",
                    crate::i18n::tr("Build"),
                    status.build,
                    crate::i18n::tr("Uptime"),
                    format_uptime(status.uptime_secs),
                    status.activation
                ));
                if !status.elevated {
                    ui.colored_label(
                        crate::theme::warn(),
                        crate::i18n::tr("Restart as administrator to run repair actions."),
                    );
                }
            });
        } else {
            ui.label(crate::i18n::tr("Reading machine status…"));
        }

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(crate::i18n::tr("Refresh status")).clicked() {
                self.status_job
                    .start(ui.ctx(), || Ok(sys_tools::machine_status()));
            }
            if ui.button(crate::i18n::tr("Collect inventory")).clicked() {
                self.inventory_job
                    .start(ui.ctx(), sys_tools::collect_inventory);
            }
            if ui
                .button(crate::i18n::tr("Export inventory JSON"))
                .clicked()
            {
                self.export(false);
            }
            if ui.button(crate::i18n::tr("Export inventory CSV")).clicked() {
                self.export(true);
            }
        });

        if let Some(inv) = &self.inventory {
            ui.add_space(6.0);
            ui.label(format!(
                "{} · {} · {} {} · {} {}",
                inv.cpu,
                crate::i18n::bytes(inv.ram_bytes as f64),
                inv.disks.len(),
                crate::i18n::tr("disks"),
                inv.software.len(),
                crate::i18n::tr("installed apps")
            ));
        }

        ui.add_space(10.0);
        let mut spooler = None;
        self.store.show(ui, &mut |action| spooler = Some(action));
        if let Some(action) = spooler {
            self.ask(action);
        }
        if !self.store.log.is_empty() && self.log.is_empty() {
            self.log = self.store.log.clone();
        }

        ui.add_space(10.0);
        crate::theme::section(ui, crate::i18n::tr("Cleanup and repair"));
        ui.horizontal_wrapped(|ui| {
            self.action_button(
                ui,
                crate::i18n::tr("Scan temporary files"),
                ToolAction::CleanScan,
            );
            self.action_button(
                ui,
                crate::i18n::tr("Clean temporary files"),
                ToolAction::CleanApply,
            );
            self.action_button(ui, crate::i18n::tr("Flush DNS"), ToolAction::FlushDns);
            self.action_button(ui, crate::i18n::tr("Renew IP"), ToolAction::RenewIp);
            self.action_button(
                ui,
                crate::i18n::tr("Reset network"),
                ToolAction::NetworkReset,
            );
            self.action_button(ui, crate::i18n::tr("SFC /scannow"), ToolAction::Sfc);
            self.action_button(ui, crate::i18n::tr("DISM RestoreHealth"), ToolAction::Dism);
            self.action_button(
                ui,
                crate::i18n::tr("Repair Windows Update"),
                ToolAction::WindowsUpdateRepair,
            );
            self.action_button(
                ui,
                crate::i18n::tr("Create restore point"),
                ToolAction::RestorePoint,
            );
        });
        ui.horizontal(|ui| {
            ui.label(crate::i18n::tr("Disk"));
            if self.drive.is_empty() {
                self.drive = "C:".into();
            }
            ui.text_edit_singleline(&mut self.drive);
            if ui.button(crate::i18n::tr("Check disk")).clicked() {
                self.ask(ToolAction::CheckDisk {
                    drive: self.drive.clone(),
                });
            }
            if ui.button(crate::i18n::tr("Repair disk")).clicked() {
                self.ask(ToolAction::CheckDiskRepair {
                    drive: self.drive.clone(),
                });
            }
        });

        if self.job.busy() {
            ui.horizontal(|ui| {
                ui.label(crate::i18n::tr("Working…"));
                if ui.button(crate::i18n::tr("Cancel")).clicked() {
                    self.cancel.store(true, Ordering::Relaxed);
                }
            });
            if let Ok(progress) = self.progress.lock() {
                if let Some(p) = progress.percent {
                    ui.add(egui::ProgressBar::new(p / 100.0).show_percentage());
                }
                if !progress.lines.is_empty() {
                    egui::ScrollArea::vertical()
                        .max_height(180.0)
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            ui.label(RichText::new(progress.lines.join("\n")).monospace());
                        });
                }
            }
            ui.ctx().request_repaint();
        }
        if !self.log.is_empty() {
            ui.add_space(8.0);
            crate::theme::section(ui, crate::i18n::tr("Output"));
            egui::ScrollArea::vertical()
                .max_height(220.0)
                .show(ui, |ui| {
                    ui.label(RichText::new(&self.log).monospace());
                });
        }

        if let Some(action) = self.pending.clone() {
            egui::Modal::new(egui::Id::unique("system-tool-confirm")).show(ui.ctx(), |ui| {
                ui.heading(crate::i18n::tr("Confirm system change"));
                ui.label(crate::i18n::tr(action.label()));
                let detail = action.confirm_detail();
                if !detail.is_empty() {
                    ui.label(&detail);
                }
                ui.label(crate::i18n::tr(
                    "This can change Windows and needs administrator rights.",
                ));
                ui.horizontal(|ui| {
                    if ui.button(crate::i18n::tr("Cancel")).clicked() {
                        self.pending = None;
                    }
                    if ui.button(crate::i18n::tr("Run")).clicked() {
                        self.pending = None;
                        if action.needs_extra_confirm() {
                            self.extra_pending = Some(action);
                        } else {
                            self.start(ui, action, true, false);
                        }
                    }
                });
            });
        }

        if let Some(action) = self.extra_pending.clone() {
            egui::Modal::new(egui::Id::unique("system-tool-extra-confirm")).show(ui.ctx(), |ui| {
                ui.heading(crate::i18n::tr("Confirm reboot for disk repair"));
                ui.label(crate::i18n::tr(
                    "chkdsk /F on the system volume requires a restart. Confirm again to schedule it.",
                ));
                ui.horizontal(|ui| {
                    if ui.button(crate::i18n::tr("Cancel")).clicked() {
                        self.extra_pending = None;
                    }
                    if ui
                        .button(crate::i18n::tr("Schedule repair and restart later"))
                        .clicked()
                    {
                        self.extra_pending = None;
                        self.start(ui, action, true, true);
                    }
                });
            });
        }
    }

    fn action_button(&mut self, ui: &mut Ui, label: &str, action: ToolAction) {
        if ui.button(label).clicked() {
            self.ask(action);
        }
    }

    fn ask(&mut self, action: ToolAction) {
        if action.needs_confirm() {
            self.pending = Some(action);
        } else {
            self.queued = Some((action, true, false));
        }
    }

    fn start(&mut self, ui: &Ui, action: ToolAction, confirmed: bool, extra: bool) {
        if self.job.busy() {
            return;
        }
        self.log.clear();
        self.cancel.store(false, Ordering::Relaxed);
        if let Ok(mut progress) = self.progress.lock() {
            *progress = Progress::default();
        }
        let progress = self.progress.clone();
        let cancel = self.cancel.clone();
        let ctx = ui.ctx().clone();
        self.job.start(ui.ctx(), move || {
            sys_tools::run_tool_with(
                action,
                confirmed,
                extra,
                Some(&cancel),
                |p: ToolProgress| {
                    if let Ok(mut slot) = progress.lock() {
                        if p.percent.is_some() {
                            slot.percent = p.percent;
                        }
                        if !p.line.is_empty() {
                            slot.lines.push(p.line);
                            if slot.lines.len() > 400 {
                                let extra = slot.lines.len() - 400;
                                slot.lines.drain(..extra);
                            }
                        }
                    }
                    ctx.request_repaint();
                },
            )
        });
    }

    fn export(&mut self, csv: bool) {
        let report = match &self.inventory {
            Some(r) => r.clone(),
            None => match sys_tools::collect_inventory() {
                Ok(r) => {
                    self.inventory = Some(r.clone());
                    r
                }
                Err(e) => {
                    self.log = e;
                    return;
                }
            },
        };
        let (name, ext, body) = if csv {
            (
                format!("{}-inventory.csv", report.hostname),
                "csv",
                sys_tools::inventory_csv(&report),
            )
        } else {
            (
                format!("{}-inventory.json", report.hostname),
                "json",
                serde_json::to_string_pretty(&report).unwrap_or_default(),
            )
        };
        match wtm_sys::file_dialog::save_as(
            0,
            crate::i18n::tr("Export inventory JSON"),
            &name,
            ext,
            &[wtm_sys::file_dialog::FileType {
                name: ext,
                pattern: if csv { "*.csv" } else { "*.json" },
            }],
        ) {
            Ok(Some(path)) => match std::fs::write(&path, body) {
                Ok(()) => self.log = format!("{} {}", crate::i18n::tr("Saved"), path.display()),
                Err(e) => self.log = e.to_string(),
            },
            Ok(None) => {}
            Err(e) => self.log = e.to_string(),
        }
    }

    fn poll(&mut self) {
        if let Some(result) = self.status_job.poll() {
            match result {
                Ok(status) => self.status = Some(status),
                Err(e) => self.log = e,
            }
        }
        if let Some(result) = self.inventory_job.poll() {
            match result {
                Ok(inv) => self.inventory = Some(inv),
                Err(e) => self.log = e,
            }
        }
        if let Some(result) = self.job.poll() {
            self.log = match result {
                Ok(text) => text,
                Err(e) => e,
            };
            self.refresh_status = true;
        }
    }
}

fn format_uptime(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    format!("{h} h {m} min")
}
