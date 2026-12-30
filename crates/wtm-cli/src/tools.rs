//! CLI for the store support tools.

use std::process::ExitCode;

use clap::Subcommand;
use wtm_core::sys_tools::{self, ToolAction};

#[derive(Subcommand)]
pub enum ToolsCommand {
    /// Hostname, Windows build, uptime and activation
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Inventory of hardware, disks, network and installed software
    Inventory {
        #[arg(long)]
        json: bool,
        #[arg(long)]
        csv: bool,
    },
    /// Scan or clean temporary files and caches
    Clean {
        #[arg(long)]
        apply: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Flush the DNS cache
    FlushDns {
        #[arg(long)]
        yes: bool,
    },
    /// Release and renew DHCP leases
    RenewIp {
        #[arg(long)]
        yes: bool,
    },
    /// Flush DNS, reset Winsock and TCP/IP
    NetReset {
        #[arg(long)]
        yes: bool,
    },
    /// Run sfc /scannow and print progress
    Sfc {
        #[arg(long)]
        yes: bool,
    },
    /// Run DISM RestoreHealth and print progress
    Dism {
        #[arg(long)]
        yes: bool,
    },
    /// Stop Windows Update services and move SoftwareDistribution aside
    WuRepair {
        #[arg(long)]
        yes: bool,
    },
    /// Restart the print spooler, optionally clearing the queue
    Spooler {
        #[arg(long)]
        yes: bool,
        /// Delete queued print jobs after stopping the spooler
        #[arg(long)]
        clear: bool,
    },
    /// Create a system restore point
    RestorePoint {
        #[arg(long)]
        yes: bool,
    },
    /// Check a volume; --fix runs chkdsk /F
    Chkdsk {
        drive: String,
        #[arg(long)]
        yes: bool,
        /// Repair the volume with chkdsk /F
        #[arg(long)]
        fix: bool,
        /// Required with --fix on the system volume: the check runs at reboot
        #[arg(long)]
        reboot_ok: bool,
    },
}

pub fn run(cmd: ToolsCommand) -> ExitCode {
    match cmd {
        ToolsCommand::Status { json } => {
            let status = sys_tools::machine_status();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&status).unwrap_or_default()
                );
            } else {
                println!("{}", status.hostname);
                println!("{}", status.windows);
                println!("build {}", status.build);
                println!("uptime {} s", status.uptime_secs);
                println!("activation {}", status.activation);
                println!(
                    "administrator: {}",
                    if status.elevated { "yes" } else { "no" }
                );
            }
            ExitCode::SUCCESS
        }
        ToolsCommand::Inventory { json, csv } => match sys_tools::collect_inventory() {
            Ok(report) => {
                if csv {
                    print!("{}", sys_tools::inventory_csv(&report));
                } else if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&report).unwrap_or_default()
                    );
                } else {
                    println!(
                        "{} | {} ({})",
                        report.hostname, report.windows, report.build
                    );
                    println!("CPU: {} ({} logical)", report.cpu, report.logical_cpus);
                    println!("RAM: {} bytes", report.ram_bytes);
                    println!("Activation: {}", report.activation);
                    println!("Disks: {}", report.disks.len());
                    println!("Adapters: {}", report.adapters.len());
                    println!("Software: {}", report.software.len());
                    println!("Use --json or --csv to export the full report.");
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("Error: {e}");
                ExitCode::FAILURE
            }
        },
        ToolsCommand::Clean { apply, yes } => run_action(
            if apply {
                ToolAction::CleanApply
            } else {
                ToolAction::CleanScan
            },
            yes || !apply,
            false,
        ),
        ToolsCommand::FlushDns { yes } => run_action(ToolAction::FlushDns, yes, false),
        ToolsCommand::RenewIp { yes } => run_action(ToolAction::RenewIp, yes, false),
        ToolsCommand::NetReset { yes } => run_action(ToolAction::NetworkReset, yes, false),
        ToolsCommand::Sfc { yes } => run_action(ToolAction::Sfc, yes, false),
        ToolsCommand::Dism { yes } => run_action(ToolAction::Dism, yes, false),
        ToolsCommand::WuRepair { yes } => run_action(ToolAction::WindowsUpdateRepair, yes, false),
        ToolsCommand::Spooler { yes, clear } => run_action(
            if clear {
                ToolAction::SpoolerReset
            } else {
                ToolAction::SpoolerRestart
            },
            yes,
            false,
        ),
        ToolsCommand::RestorePoint { yes } => run_action(ToolAction::RestorePoint, yes, false),
        ToolsCommand::Chkdsk {
            drive,
            yes,
            fix,
            reboot_ok,
        } => {
            let action = if fix {
                ToolAction::CheckDiskRepair { drive }
            } else {
                ToolAction::CheckDisk { drive }
            };
            run_action(action, yes, reboot_ok)
        }
    }
}

fn run_action(action: ToolAction, yes: bool, extra: bool) -> ExitCode {
    if action.needs_confirm() && !yes {
        eprintln!("{}", action.confirm_detail());
        eprintln!(
            "This action changes the system. Re-run with --yes after reviewing: {}",
            action.label()
        );
        return ExitCode::FAILURE;
    }
    if action.needs_extra_confirm() && !extra {
        eprintln!("{}", action.confirm_detail());
        eprintln!(
            "chkdsk /F on the system volume requires a reboot. Re-run with --yes --fix --reboot-ok."
        );
        return ExitCode::FAILURE;
    }
    match sys_tools::run_tool_with(action, true, extra, None, |progress| {
        if let Some(p) = progress.percent {
            eprintln!("[{p:.0}%] {}", progress.line);
        } else if !progress.line.is_empty() {
            eprintln!("{}", progress.line);
        }
    }) {
        Ok(out) => {
            println!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}
