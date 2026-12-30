//! System tools tab for store support: status, inventory, repair and cleanup.

use eframe::egui::{self, RichText, Ui};
use wtm_core::sys_tools::{self, MachineInventory, MachineStatus, ToolAction};

use crate::background::Task;

#[derive(Default)]
pub struct View {
    status: Option<MachineStatus>,
    inventory: Option<MachineInventory>,
    log: String,
    pending: Option<ToolAction>,
    queued: Option<(ToolAction, bool)>,
    refresh_status: bool,
    job: Task<String>,
    status_job: Task<MachineStatus>,
    inventory_job: Task<MachineInventory>,
    drive: String,
}

impl View {
    pub fn show(&mut self, ui: &mut Ui) {
        self.poll();
        if let Some((action, confirmed)) = self.queued.take() {
            self.start(ui, action, confirmed);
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
                crate::i18n::tr("Reset print spooler"),
                ToolAction::SpoolerReset,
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
        });

        if self.job.busy() {
            ui.label(crate::i18n::tr("Working…"));
        }
        if !self.log.is_empty() {
            ui.add_space(8.0);
            egui::ScrollArea::vertical()
                .max_height(220.0)
                .show(ui, |ui| {
                    ui.label(RichText::new(&self.log).monospace());
                });
        }

        if let Some(action) = self.pending.clone() {
            egui::Modal::new(egui::Id::unique("system-tool-confirm")).show(ui.ctx(), |ui| {
                ui.heading(crate::i18n::tr("Confirm system change"));
                ui.label(crate::i18n::format(
                    "Run {0}? This can change Windows and needs administrator rights.",
                    &[action.label().to_owned()],
                ));
                ui.horizontal(|ui| {
                    if ui.button(crate::i18n::tr("Cancel")).clicked() {
                        self.pending = None;
                    }
                    if ui.button(crate::i18n::tr("Run")).clicked() {
                        self.pending = None;
                        self.start(ui, action, true);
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
            self.queued = Some((action, true));
        }
    }

    fn start(&mut self, ui: &Ui, action: ToolAction, confirmed: bool) {
        if self.job.busy() {
            return;
        }
        self.log.clear();
        self.job.start(ui.ctx(), move || {
            sys_tools::run_tool(action, confirmed, |_| {})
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
