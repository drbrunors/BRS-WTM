//! Support tools for store PCs: cleanup helpers already live in `cleanup`
//! and `repair`; this module adds inventory, activation, uptime, Windows
//! Update repair, the print spooler and scheduled disk checks.

use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::cleanup;
use crate::devices;
use crate::installed;
use crate::repair::{self, RepairAction};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// One mutating or read-only support action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolAction {
    Status,
    Inventory,
    CleanScan,
    CleanApply,
    FlushDns,
    RenewIp,
    NetworkReset,
    Sfc,
    Dism,
    WindowsUpdateRepair,
    SpoolerReset,
    RestorePoint,
    CheckDisk { drive: String },
}

impl ToolAction {
    pub fn needs_admin(&self) -> bool {
        !matches!(
            self,
            Self::Status | Self::Inventory | Self::CleanScan | Self::FlushDns
        )
    }

    pub fn needs_confirm(&self) -> bool {
        !matches!(self, Self::Status | Self::Inventory | Self::CleanScan)
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Status => "Machine status",
            Self::Inventory => "Machine inventory",
            Self::CleanScan => "Scan temporary files",
            Self::CleanApply => "Clean temporary files",
            Self::FlushDns => "Flush DNS",
            Self::RenewIp => "Renew IP address",
            Self::NetworkReset => "Reset network stack",
            Self::Sfc => "System File Checker",
            Self::Dism => "DISM RestoreHealth",
            Self::WindowsUpdateRepair => "Repair Windows Update",
            Self::SpoolerReset => "Reset print spooler",
            Self::RestorePoint => "Create restore point",
            Self::CheckDisk { .. } => "Schedule disk check",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolProgress {
    pub percent: Option<f32>,
    pub line: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MachineStatus {
    pub hostname: String,
    pub windows: String,
    pub build: String,
    pub uptime_secs: u64,
    pub last_boot: String,
    pub activation: String,
    pub elevated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskInventory {
    pub name: String,
    pub kind: String,
    pub size: String,
    pub health: String,
    pub warning: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SoftwareInventory {
    pub name: String,
    pub version: String,
    pub publisher: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MachineInventory {
    pub collected_at_unix: u64,
    pub hostname: String,
    pub windows: String,
    pub build: String,
    pub cpu: String,
    pub logical_cpus: u32,
    pub ram_bytes: u64,
    pub uptime_secs: u64,
    pub last_boot: String,
    pub activation: String,
    pub disks: Vec<DiskInventory>,
    pub adapters: Vec<repair::NetAdapterInfo>,
    pub software: Vec<SoftwareInventory>,
}

/// `%ProgramData%\BRSWTM\logs\system-tools.log`, or a per-user fallback.
pub fn log_path() -> PathBuf {
    let root = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    let dir = root.join("BRSWTM").join("logs");
    if fs::create_dir_all(&dir).is_ok() {
        return dir.join("system-tools.log");
    }
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = local.join("BRSWTM").join("logs");
    let _ = fs::create_dir_all(&dir);
    dir.join("system-tools.log")
}

pub fn append_log(action: &str, outcome: &str) {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!("{stamp}\t{action}\t{outcome}\n");
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path())
    {
        let _ = file.write_all(line.as_bytes());
    }
}

pub fn require_admin(action: &ToolAction) -> Result<(), String> {
    if action.needs_admin() && !crate::launch::is_elevated() {
        return Err(
            "This action changes the system and needs administrator rights. Run BRS WTM as administrator."
                .into(),
        );
    }
    Ok(())
}

pub fn windows_caption() -> (String, String) {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
    else {
        return (String::new(), String::new());
    };
    let text = |name: &str| key.get_value::<String, _>(name).unwrap_or_default();
    let build = text("CurrentBuild");
    let mut product = text("ProductName");
    if build.parse::<u32>().is_ok_and(|b| b >= 22_000) {
        product = product.replacen("Windows 10", "Windows 11", 1);
    }
    let revision = key.get_value::<u32, _>("UBR").ok();
    let build = match revision {
        Some(ubr) => format!("{build}.{ubr}"),
        None => build,
    };
    let caption = format!("{product} {}", text("DisplayVersion"))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (caption, build)
}

pub fn hostname() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "unknown".into())
}

pub fn uptime_secs() -> u64 {
    wtm_sys::cpu_info::uptime().as_secs()
}

pub fn last_boot_label(uptime_secs: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let boot = now.saturating_sub(uptime_secs);
    format!("{boot}")
}

pub fn activation_status() -> String {
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$p = Get-CimInstance SoftwareLicensingProduct -Filter "PartialProductKey IS NOT NULL AND Name LIKE 'Windows%'" |
  Select-Object -First 1
if (-not $p) { 'Unknown'; return }
switch ([int]$p.LicenseStatus) {
  0 { 'Unlicensed' }
  1 { 'Licensed' }
  2 { 'OOB grace' }
  3 { 'OOT grace' }
  4 { 'Non-genuine grace' }
  5 { 'Notification' }
  6 { 'Extended grace' }
  default { "Status $($p.LicenseStatus)" }
}
"#;
    run_capture("powershell", &["-NoProfile", "-Command", script])
        .map(|(out, _)| {
            let line = out.lines().last().unwrap_or("").trim();
            if line.is_empty() {
                "Unknown".into()
            } else {
                line.to_owned()
            }
        })
        .unwrap_or_else(|_| "Unknown".into())
}

pub fn machine_status() -> MachineStatus {
    let (windows, build) = windows_caption();
    let uptime = uptime_secs();
    MachineStatus {
        hostname: hostname(),
        windows,
        build,
        uptime_secs: uptime,
        last_boot: last_boot_label(uptime),
        activation: activation_status(),
        elevated: crate::launch::is_elevated(),
    }
}

pub fn collect_inventory() -> Result<MachineInventory, String> {
    let status = machine_status();
    let cpu = wtm_sys::cpu_info::info()
        .name
        .unwrap_or_else(|| "Unknown CPU".into());
    let mem = wtm_sys::system::memory_status().map_err(|e| e.to_string())?;
    let logical = wtm_sys::system::logical_cpu_count();
    let mut disks = Vec::new();
    if let Ok(report) = devices::collect() {
        for device in report
            .devices
            .into_iter()
            .filter(|d| d.kind == "disk" || d.kind == "Disk")
        {
            let health = device
                .fields
                .iter()
                .find(|f| {
                    f.name.to_ascii_lowercase().contains("health")
                        || f.name.to_ascii_lowercase().contains("status")
                })
                .map(|f| f.value.clone())
                .or_else(|| {
                    device
                        .metrics
                        .iter()
                        .find(|m| m.id.contains("smart") || m.id.contains("nvme"))
                        .and_then(|m| m.value.map(|v| format!("{} {}", v, m.unit)))
                })
                .unwrap_or_else(|| "unknown".into());
            let size = device
                .fields
                .iter()
                .find(|f| {
                    f.name.to_ascii_lowercase().contains("size")
                        || f.name.to_ascii_lowercase().contains("capacity")
                })
                .map(|f| f.value.clone())
                .unwrap_or_default();
            disks.push(DiskInventory {
                name: device.name,
                kind: device.kind,
                size,
                health,
                warning: device.warning,
            });
        }
    }
    let adapters = repair::list_network_adapters().unwrap_or_default();
    let software = installed::list()
        .apps
        .into_iter()
        .map(|app| SoftwareInventory {
            name: app.name,
            version: app.version,
            publisher: app.publisher,
        })
        .collect();
    Ok(MachineInventory {
        collected_at_unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        hostname: status.hostname,
        windows: status.windows,
        build: status.build,
        cpu,
        logical_cpus: logical,
        ram_bytes: mem.total_phys,
        uptime_secs: status.uptime_secs,
        last_boot: status.last_boot,
        activation: status.activation,
        disks,
        adapters,
        software,
    })
}

pub fn inventory_csv(report: &MachineInventory) -> String {
    let mut out = String::from("section,key,value\n");
    let mut row = |section: &str, key: &str, value: &str| {
        out.push_str(&format!("{},{},{}\n", csv(section), csv(key), csv(value)));
    };
    row("machine", "hostname", &report.hostname);
    row("machine", "windows", &report.windows);
    row("machine", "build", &report.build);
    row("machine", "cpu", &report.cpu);
    row("machine", "logical_cpus", &report.logical_cpus.to_string());
    row("machine", "ram_bytes", &report.ram_bytes.to_string());
    row("machine", "uptime_secs", &report.uptime_secs.to_string());
    row("machine", "activation", &report.activation);
    for disk in &report.disks {
        row(
            "disk",
            &disk.name,
            &format!("{} | {} | {}", disk.size, disk.health, disk.warning),
        );
    }
    for adapter in &report.adapters {
        row(
            "network",
            &adapter.name,
            &format!("{} | {}", adapter.status, adapter.ipv4.join(" ")),
        );
    }
    for app in &report.software {
        row(
            "software",
            &app.name,
            &format!("{} | {}", app.version, app.publisher),
        );
    }
    out
}

fn csv(value: &str) -> String {
    if value.contains([',', '"', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

pub fn parse_percent(line: &str) -> Option<f32> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            if i < bytes.len()
                && bytes[i] == b'%'
                && let Ok(v) = line[start..i].parse::<f32>()
                && (0.0..=100.0).contains(&v)
            {
                return Some(v);
            }
        } else {
            i += 1;
        }
    }
    None
}

fn run_capture(program: &str, args: &[&str]) -> Result<(String, String), String> {
    let out = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    if out.status.success() {
        Ok((stdout, stderr))
    } else {
        let code = out.status.code().unwrap_or(-1);
        Err(format!(
            "{program} exited with code {code}: {stdout} {stderr}"
        ))
    }
}

fn run_streamed(
    program: &str,
    args: &[&str],
    mut on_progress: impl FnMut(ToolProgress),
) -> Result<String, String> {
    let mut child = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;
    let mut collected = String::new();
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let percent = parse_percent(&line);
            on_progress(ToolProgress {
                percent,
                line: line.clone(),
            });
            if !collected.is_empty() {
                collected.push('\n');
            }
            collected.push_str(&line);
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(if collected.is_empty() {
            format!("{program} completed successfully.")
        } else {
            collected
        })
    } else {
        Err(format!(
            "{program} exited with code {}: {collected}",
            status.code().unwrap_or(-1)
        ))
    }
}

fn windows_update_repair(mut on_progress: impl FnMut(ToolProgress)) -> Result<String, String> {
    let mut log = Vec::new();
    for (step, program, args) in [
        ("stop wuauserv", "net", &["stop", "wuauserv"][..]),
        ("stop bits", "net", &["stop", "bits"][..]),
        ("stop cryptsvc", "net", &["stop", "cryptsvc"][..]),
        ("stop msiserver", "net", &["stop", "msiserver"][..]),
    ] {
        on_progress(ToolProgress {
            percent: None,
            line: step.into(),
        });
        match run_capture(program, args) {
            Ok((out, _)) => log.push(out),
            Err(e) => log.push(format!("{step}: {e}")),
        }
    }
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let sd = PathBuf::from(&windir).join("SoftwareDistribution");
    let catroot = PathBuf::from(&windir).join("System32").join("catroot2");
    for dir in [&sd, &catroot] {
        if dir.exists() {
            let bak = dir.with_extension("brswtm-bak");
            let _ = fs::remove_dir_all(&bak);
            match fs::rename(dir, &bak) {
                Ok(()) => log.push(format!("moved {} aside", dir.display())),
                Err(e) => log.push(format!("could not move {}: {e}", dir.display())),
            }
        }
    }
    for (step, program, args) in [
        ("start cryptsvc", "net", &["start", "cryptsvc"][..]),
        ("start bits", "net", &["start", "bits"][..]),
        ("start wuauserv", "net", &["start", "wuauserv"][..]),
        ("start msiserver", "net", &["start", "msiserver"][..]),
    ] {
        on_progress(ToolProgress {
            percent: None,
            line: step.into(),
        });
        match run_capture(program, args) {
            Ok((out, _)) => log.push(out),
            Err(e) => log.push(format!("{step}: {e}")),
        }
    }
    Ok(log.join("\n"))
}

fn spooler_reset() -> Result<String, String> {
    let mut log = Vec::new();
    match run_capture("net", &["stop", "spooler"]) {
        Ok((out, _)) => log.push(out),
        Err(e) => log.push(e),
    }
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let queue = PathBuf::from(windir)
        .join("System32")
        .join("spool")
        .join("PRINTERS");
    if queue.is_dir() {
        if let Ok(entries) = fs::read_dir(&queue) {
            for entry in entries.flatten() {
                let path = entry.path();
                let _ = if path.is_dir() {
                    fs::remove_dir_all(&path)
                } else {
                    fs::remove_file(&path)
                };
            }
        }
        log.push(format!("cleared {}", queue.display()));
    }
    match run_capture("net", &["start", "spooler"]) {
        Ok((out, _)) => log.push(out),
        Err(e) => return Err(format!("{}\n{e}", log.join("\n"))),
    }
    Ok(log.join("\n"))
}

fn schedule_chkdsk(drive: &str) -> Result<String, String> {
    let letter = drive
        .chars()
        .find(|c| c.is_ascii_alphabetic())
        .ok_or_else(|| "drive letter required, e.g. C:".to_string())?;
    let target = format!("{}:", letter.to_ascii_uppercase());
    // /scan is online on NTFS; if Windows asks for a reboot, schedule it.
    match run_capture("chkdsk", &[&target, "/scan"]) {
        Ok((out, _)) => Ok(out),
        Err(_) => {
            run_capture("cmd", &["/C", &format!("echo Y|chkdsk {target} /F")]).map(|(out, _)| {
                format!("{out}\nIf Windows asked, the check will run at the next restart.")
            })
        }
    }
}

/// Runs a support action. `confirmed` must be true for mutating actions.
pub fn run_tool(
    action: ToolAction,
    confirmed: bool,
    mut on_progress: impl FnMut(ToolProgress),
) -> Result<String, String> {
    if action.needs_confirm() && !confirmed {
        return Err("confirmation required".into());
    }
    require_admin(&action)?;
    let label = action.label().to_owned();
    let result = match action {
        ToolAction::Status => {
            let s = machine_status();
            Ok(format!(
                "{}\n{}\nbuild {}\nuptime {} s\nactivation {}\nadministrator: {}",
                s.hostname, s.windows, s.build, s.uptime_secs, s.activation, s.elevated
            ))
        }
        ToolAction::Inventory => {
            let report = collect_inventory()?;
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())
        }
        ToolAction::CleanScan => {
            let mut cats = cleanup::default_categories();
            cleanup::scan_categories(&mut cats);
            let mut lines = Vec::new();
            for c in cats {
                lines.push(format!("{}: {} bytes in {} files", c.id, c.bytes, c.files));
            }
            Ok(lines.join("\n"))
        }
        ToolAction::CleanApply => {
            let mut cats = cleanup::default_categories();
            cleanup::scan_categories(&mut cats);
            let selected: Vec<String> = cats
                .iter()
                .filter(|c| c.default_enabled)
                .map(|c| c.id.to_owned())
                .collect();
            let (freed, files, skipped) = cleanup::clean_categories(&mut cats, &selected);
            Ok(format!(
                "freed {freed} bytes across {files} files ({skipped} skipped)"
            ))
        }
        ToolAction::FlushDns => repair::run_repair(RepairAction::FlushDns),
        ToolAction::RenewIp => repair::run_repair(RepairAction::RenewIp),
        ToolAction::NetworkReset => repair::run_repair(RepairAction::NetworkReset),
        ToolAction::Sfc => run_streamed("sfc", &["/scannow"], &mut on_progress),
        ToolAction::Dism => run_streamed(
            "DISM",
            &["/Online", "/Cleanup-Image", "/RestoreHealth"],
            &mut on_progress,
        ),
        ToolAction::WindowsUpdateRepair => windows_update_repair(&mut on_progress),
        ToolAction::SpoolerReset => spooler_reset(),
        ToolAction::RestorePoint => {
            let script = "Enable-ComputerRestore -Drive \"$env:SystemDrive\\\"; Checkpoint-Computer -Description 'BRS WTM Restore Point' -RestorePointType 'MODIFY_SETTINGS'";
            run_capture("powershell", &["-NoProfile", "-Command", script])
                .map(|_| "System restore point 'BRS WTM Restore Point' created.".to_owned())
        }
        ToolAction::CheckDisk { drive } => schedule_chkdsk(&drive),
    };
    match &result {
        Ok(text) => append_log(
            &label,
            &format!("ok: {}", text.lines().next().unwrap_or("done")),
        ),
        Err(e) => append_log(&label, &format!("error: {e}")),
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sfc_and_dism_percentages() {
        assert_eq!(parse_percent("Verification 45% complete."), Some(45.0));
        assert_eq!(parse_percent("[=====       10.0%"), None);
        assert_eq!(parse_percent("[=====       10.0%]"), Some(10.0));
        assert_eq!(parse_percent("no progress here"), None);
    }

    #[test]
    fn mutating_actions_need_confirmation() {
        assert!(!ToolAction::Status.needs_confirm());
        assert!(ToolAction::Sfc.needs_confirm());
        assert!(ToolAction::SpoolerReset.needs_admin());
        assert!(!ToolAction::FlushDns.needs_admin());
    }

    #[test]
    fn csv_escapes_commas() {
        assert_eq!(csv("plain"), "plain");
        assert_eq!(csv("a,b"), "\"a,b\"");
    }
}
