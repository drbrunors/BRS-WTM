//! CLI for the store support tools.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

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
        /// Append one Excel-friendly row (UTF-8 BOM, `;`) to this file
        #[arg(long)]
        append: Option<PathBuf>,
    },
    /// Health report with a 0-100 score
    Health {
        #[arg(long)]
        json: bool,
    },
    /// Protection checklist
    Protection {
        #[arg(long)]
        json: bool,
    },
    /// Ping, DNS and optional extra hosts
    NetTest {
        #[arg(long)]
        json: bool,
        /// Extra host or IP (TEF, ERP, …); may be repeated
        #[arg(long = "host")]
        hosts: Vec<String>,
    },
    /// Local clock, time zone, w32time and NTP offset
    Clock {
        #[arg(long)]
        json: bool,
        /// Synchronize the clock with w32tm /resync
        #[arg(long)]
        sync: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Printer list, test page and TCP 9100
    Printers {
        #[arg(long)]
        json: bool,
        /// Send a test page to this printer
        #[arg(long)]
        test_page: Option<String>,
        /// Test TCP 9100 on this host
        #[arg(long)]
        port_test: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Write a visit report (Markdown + JSON)
    VisitReport {
        #[arg(long)]
        json: bool,
    },
    /// Show the tools audit log
    Log {
        #[arg(long)]
        json: bool,
        /// Keep entries whose ISO timestamp is at or after this value
        #[arg(long)]
        since: Option<String>,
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
                print_json(&status);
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
        ToolsCommand::Inventory { json, csv, append } => {
            if let Some(path) = append.filter(|_| csv) {
                return inventory_append(path);
            }
            match sys_tools::collect_inventory() {
                Ok(report) => {
                    if csv {
                        print!("{}", sys_tools::inventory_csv(&report));
                    } else if json {
                        print_json(&report);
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
                Err(e) => fail(&e),
            }
        }
        ToolsCommand::Health { json } => {
            let started = Instant::now();
            let report = wtm_core::health::collect();
            wtm_core::tools_log::record("health", "", started, &Ok::<_, String>(()), |_| {
                format!("score {}", report.score)
            });
            if json {
                print_json(&report);
            } else {
                println!("nota {} ({})", report.score, report.level.as_str());
                for reason in &report.reasons {
                    println!("- {reason}");
                }
            }
            ExitCode::SUCCESS
        }
        ToolsCommand::Protection { json } => {
            let report = wtm_core::protection_check::collect();
            if json {
                print_json(&report);
            } else {
                for item in &report.items {
                    println!(
                        "{}: {} ({})",
                        item.name,
                        if item.ok { "ok" } else { "atenção" },
                        item.detail
                    );
                }
                if !report.third_party_av.is_empty() {
                    println!(
                        "antivírus de terceiros: {}",
                        report.third_party_av.join(", ")
                    );
                }
            }
            ExitCode::SUCCESS
        }
        ToolsCommand::NetTest { json, hosts } => {
            let report = wtm_core::net_test::run(&hosts);
            if json {
                print_json(&report);
            } else {
                if let Some(gw) = &report.gateway {
                    println!("gateway {gw}");
                }
                for ping in &report.pings {
                    let label = if ping.role.is_empty() {
                        ping.target.clone()
                    } else {
                        format!("{} {}", ping.role, ping.target)
                    };
                    println!(
                        "{}: {} {}",
                        label,
                        if ping.ok { "ok" } else { "falhou" },
                        ping.latency_ms
                            .map(|ms| format!("{ms:.0} ms"))
                            .unwrap_or_default()
                    );
                }
                for dns in &report.dns {
                    println!(
                        "dns {}: {}",
                        dns.name,
                        if dns.ok {
                            dns.addresses.join(", ")
                        } else {
                            dns.detail.clone()
                        }
                    );
                }
            }
            ExitCode::SUCCESS
        }
        ToolsCommand::Clock { json, sync, yes } => {
            if sync {
                if !yes {
                    eprintln!("Sincroniza a hora deste PC com a fonte do Windows (w32tm /resync).");
                    eprintln!("Esta ação altera o sistema. Execute de novo com --yes.");
                    return ExitCode::FAILURE;
                }
                if !wtm_core::launch::is_elevated() {
                    return fail("sincronizar a hora exige administrador");
                }
                let started = Instant::now();
                let result = wtm_core::clock::resync();
                wtm_core::tools_log::record("clock-sync", "w32tm /resync", started, &result, |t| {
                    t.clone()
                });
                return match result {
                    Ok(text) => {
                        println!("{text}");
                        ExitCode::SUCCESS
                    }
                    Err(e) => fail(&e),
                };
            }
            let report = wtm_core::clock::report();
            if json {
                print_json(&report);
            } else {
                println!("{}", report.local_time);
                println!("fuso {}", report.timezone);
                println!("fonte {}", report.sync_source);
                println!("última sincronização {}", report.last_sync);
                println!("{}", report.ntp_detail);
            }
            ExitCode::SUCCESS
        }
        ToolsCommand::Printers {
            json,
            test_page,
            port_test,
            yes,
        } => {
            if let Some(name) = test_page {
                if !yes {
                    eprintln!("Envia uma página de teste para a impressora {name}.");
                    eprintln!("Esta ação altera a fila. Execute de novo com --yes.");
                    return ExitCode::FAILURE;
                }
                let started = Instant::now();
                let result = wtm_core::printers::print_test_page(&name);
                wtm_core::tools_log::record("print-test-page", &name, started, &result, |t| {
                    t.clone()
                });
                return match result {
                    Ok(text) => {
                        println!("{text}");
                        ExitCode::SUCCESS
                    }
                    Err(e) => fail(&e),
                };
            }
            if let Some(host) = port_test {
                let result = wtm_core::printers::test_port_9100(&host);
                if json {
                    print_json(&result);
                } else {
                    println!(
                        "{}:{} {} ({})",
                        result.host,
                        result.port,
                        if result.ok { "aberta" } else { "fechada" },
                        result.detail
                    );
                }
                return if result.ok {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                };
            }
            match wtm_core::printers::list() {
                Ok(report) => {
                    if json {
                        print_json(&report);
                    } else {
                        for p in &report.printers {
                            println!(
                                "{} | {} | {} | {} | padrão={} | trabalhos={}",
                                p.name, p.driver, p.port, p.status, p.default, p.jobs
                            );
                        }
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => fail(&e),
            }
        }
        ToolsCommand::VisitReport { json } => match wtm_core::visit::collect() {
            Ok(report) => match wtm_core::visit::write_report(&report) {
                Ok((md, json_path)) => {
                    if json {
                        print_json(&report);
                    } else {
                        println!("{}", md.display());
                        println!("{}", json_path.display());
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => fail(&e),
            },
            Err(e) => fail(&e),
        },
        ToolsCommand::Log { json, since } => {
            let entries = wtm_core::tools_log::read_entries(since.as_deref());
            if json {
                print_json(&entries);
            } else {
                for e in entries {
                    println!(
                        "{} {} {} {} {}",
                        e.timestamp, e.user, e.hostname, e.action, e.result
                    );
                }
            }
            ExitCode::SUCCESS
        }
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

fn inventory_append(path: PathBuf) -> ExitCode {
    match wtm_core::visit::inventory_row() {
        Ok(row) => match wtm_core::visit::append_inventory_csv(&path, &row) {
            Ok(()) => {
                println!("{}", path.display());
                ExitCode::SUCCESS
            }
            Err(e) => fail(&e),
        },
        Err(e) => fail(&e),
    }
}

fn print_json(value: &impl serde::Serialize) {
    println!(
        "{}",
        serde_json::to_string_pretty(value).unwrap_or_default()
    );
}

fn fail(message: &str) -> ExitCode {
    eprintln!("Error: {message}");
    ExitCode::FAILURE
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
        Err(e) => fail(&e),
    }
}
