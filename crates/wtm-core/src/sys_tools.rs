//! Support tools for store PCs: cleanup helpers already live in `cleanup`
//! and `repair`; this module adds inventory, activation, uptime, Windows
//! Update repair, the print spooler and scheduled disk checks.

use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::cleanup;
use crate::devices;
use crate::installed;
use crate::repair::{self, RepairAction};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// SFC and DISM can run for a long time; this is the upper bound.
const STREAM_TIMEOUT: Duration = Duration::from_secs(2 * 60 * 60);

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
    /// Restart the print spooler without deleting queued jobs.
    SpoolerRestart,
    /// Stop the spooler, delete queued jobs, then start it again.
    SpoolerReset,
    RestorePoint,
    /// Online scan (`chkdsk /scan`).
    CheckDisk {
        drive: String,
    },
    /// Repair (`chkdsk /F`). On the system volume this needs a reboot and
    /// [`run_tool`]'s `extra_confirm`.
    CheckDiskRepair {
        drive: String,
    },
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

    /// Extra explicit confirmation: `chkdsk /F` on the Windows volume.
    pub fn needs_extra_confirm(&self) -> bool {
        match self {
            Self::CheckDiskRepair { drive } => is_system_volume(drive),
            _ => false,
        }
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
            Self::SpoolerRestart => "Restart print spooler",
            Self::SpoolerReset => "Clear print queue",
            Self::RestorePoint => "Create restore point",
            Self::CheckDisk { .. } => "Schedule disk check",
            Self::CheckDiskRepair { .. } => "Repair disk",
        }
    }

    /// What the action actually does, for the confirmation dialog and CLI.
    pub fn confirm_detail(&self) -> String {
        match self {
            Self::Status | Self::Inventory | Self::CleanScan => String::new(),
            Self::CleanApply => {
                "Deletes files in the cleanup categories that are enabled by default \
                 (temporary files older than 24 hours)."
                    .into()
            }
            Self::FlushDns => "Clears the DNS resolver cache.".into(),
            Self::RenewIp => "Releases and renews DHCP leases. The network drops briefly.".into(),
            Self::NetworkReset => {
                "Flushes DNS, resets Winsock and TCP/IP. The network drops, a static IP \
                 address may be lost, and Windows must be restarted. The current IP, DNS \
                 and gateway configuration is saved to the tools log first."
                    .into()
            }
            Self::Sfc => "Runs sfc /scannow and may repair protected system files.".into(),
            Self::Dism => {
                "Runs DISM RestoreHealth against Windows Update and may take a long time.".into()
            }
            Self::WindowsUpdateRepair => {
                "Stops Windows Update services, moves SoftwareDistribution and catroot2 \
                 aside under a timestamped name, then starts the services again. If a \
                 service cannot be stopped, nothing is renamed."
                    .into()
            }
            Self::SpoolerRestart => {
                "Stops and starts the print spooler. Queued jobs are kept.".into()
            }
            Self::SpoolerReset => {
                let files = spooler_queue_files();
                if files.is_empty() {
                    "Stops the print spooler, deletes every file in the print queue, then \
                     starts the spooler again. The queue is empty now."
                        .into()
                } else {
                    format!(
                        "Stops the print spooler, deletes these queued files, then starts \
                         the spooler again:\n{}",
                        files
                            .iter()
                            .map(|p| p.display().to_string())
                            .collect::<Vec<_>>()
                            .join("\n")
                    )
                }
            }
            Self::RestorePoint => "Creates a system restore point.".into(),
            Self::CheckDisk { drive } => format!(
                "Runs an online check of {drive} (chkdsk /scan). Files are not locked for repair."
            ),
            Self::CheckDiskRepair { drive } if is_system_volume(drive) => format!(
                "Schedules chkdsk /F on the system volume {drive}. Windows must restart \
                 to run it. Confirm again to proceed."
            ),
            Self::CheckDiskRepair { drive } => {
                format!("Runs chkdsk /F on {drive}. The volume may be locked during the repair.")
            }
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

/// Resolves a Windows tool under the system directory, never via PATH.
pub fn system_tool(name: &str) -> Result<PathBuf, String> {
    let dir = wtm_sys::shell::system_directory().map_err(|e| e.to_string())?;
    let file = match name {
        "powershell" | "powershell.exe" | "pwsh" => {
            return Ok(dir.join(r"WindowsPowerShell\v1.0\powershell.exe"));
        }
        "sfc" | "sfc.exe" => "sfc.exe",
        "DISM" | "dism" | "dism.exe" => "dism.exe",
        "net" | "net.exe" => "net.exe",
        "chkdsk" | "chkdsk.exe" => "chkdsk.exe",
        "cmd" | "cmd.exe" => "cmd.exe",
        "netsh" | "netsh.exe" => "netsh.exe",
        "ipconfig" | "ipconfig.exe" => "ipconfig.exe",
        "w32tm" | "w32tm.exe" => "w32tm.exe",
        "ping" | "ping.exe" => "ping.exe",
        "wmic" | "wmic.exe" => "wbem\\wmic.exe",
        other if other.ends_with(".exe") => other,
        other => {
            return Ok(dir.join(format!("{other}.exe")));
        }
    };
    Ok(dir.join(file))
}

fn unix_stamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn dir_is_writable(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let probe = dir.join(format!(".brswtm-write-{}", std::process::id()));
    match OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// `%ProgramData%\BRSWTM\logs\system-tools.log` when that folder (or
/// `%ProgramData%\BRSWTM`) already exists and is writable; otherwise
/// `%LOCALAPPDATA%\BRSWTM\logs`. Never creates `%ProgramData%\BRSWTM`.
pub fn log_path() -> PathBuf {
    let root = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    let brs = root.join("BRSWTM");
    let logs = brs.join("logs");
    if logs.is_dir() && dir_is_writable(&logs) {
        return logs.join("system-tools.log");
    }
    if brs.is_dir() && dir_is_writable(&brs) {
        let _ = fs::create_dir_all(&logs);
        if logs.is_dir() && dir_is_writable(&logs) {
            return logs.join("system-tools.log");
        }
    }
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = local.join("BRSWTM").join("logs");
    let _ = fs::create_dir_all(&dir);
    dir.join("system-tools.log")
}

pub fn append_log(action: &str, outcome: &str) {
    crate::tools_log::append(&crate::tools_log::LogEntry::new(
        action,
        "",
        outcome,
        if outcome.starts_with("error") { 1 } else { 0 },
        Duration::from_millis(0),
    ));
}

/// Executa um binário do diretório do sistema com tempo limite.
pub fn run_system(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<(String, String), String> {
    run_capture_timeout(program, args, timeout)
}

/// PowerShell do System32, sem perfil, com tempo limite.
pub fn run_powershell(script: &str, timeout: Duration) -> Result<(String, String), String> {
    run_capture_timeout(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-Command", script],
        timeout,
    )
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
    let now = unix_stamp();
    let boot = now.saturating_sub(uptime_secs);
    format!("{boot}")
}

pub fn activation_status() -> String {
    if let Some(genuine) = wtm_sys::licensing::windows_genuine() {
        return if genuine {
            "Licensed".into()
        } else {
            "Unlicensed".into()
        };
    }
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$p = Get-CimInstance SoftwareLicensingProduct -Filter "ApplicationID='55c92734-d682-4d71-983e-d6ec3f16059f' AND PartialProductKey IS NOT NULL" |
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
    run_powershell(script, Duration::from_secs(10))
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
        collected_at_unix: unix_stamp(),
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

/// Decodes console output that may be UTF-16LE (sfc), UTF-8 or the OEM code page.
pub fn decode_console_bytes(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let body = if bytes.starts_with(&[0xFF, 0xFE]) {
        &bytes[2..]
    } else {
        bytes
    };
    if looks_like_utf16le(body) {
        return decode_utf16le(body);
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    decode_windows_1252(bytes)
}

fn looks_like_utf16le(bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    let pairs = bytes.len() / 2;
    let zeros = bytes.iter().skip(1).step_by(2).filter(|b| **b == 0).count();
    zeros * 2 >= pairs
}

fn decode_utf16le(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i + 1 < bytes.len() {
        units.push(u16::from_le_bytes([bytes[i], bytes[i + 1]]));
        i += 2;
    }
    String::from_utf16_lossy(&units)
}

fn decode_windows_1252(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            0x80 => '\u{20AC}',
            0x82 => '\u{201A}',
            0x83 => '\u{0192}',
            0x84 => '\u{201E}',
            0x85 => '\u{2026}',
            0x86 => '\u{2020}',
            0x87 => '\u{2021}',
            0x88 => '\u{02C6}',
            0x89 => '\u{2030}',
            0x8A => '\u{0160}',
            0x8B => '\u{2039}',
            0x8C => '\u{0152}',
            0x8E => '\u{017D}',
            0x91 => '\u{2018}',
            0x92 => '\u{2019}',
            0x93 => '\u{201C}',
            0x94 => '\u{201D}',
            0x95 => '\u{2022}',
            0x96 => '\u{2013}',
            0x97 => '\u{2014}',
            0x98 => '\u{02DC}',
            0x99 => '\u{2122}',
            0x9A => '\u{0161}',
            0x9B => '\u{203A}',
            0x9C => '\u{0153}',
            0x9E => '\u{017E}',
            0x9F => '\u{0178}',
            other => char::from(other),
        })
        .collect()
}

fn run_capture(program: &str, args: &[&str]) -> Result<(String, String), String> {
    run_capture_timeout(program, args, Duration::from_secs(120))
}

fn run_capture_timeout(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<(String, String), String> {
    let exe = system_tool(program)?;
    let mut child = Command::new(&exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{}: {e}", exe.display()))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut stdout = Vec::new();
                let mut stderr = Vec::new();
                if let Some(mut pipe) = child.stdout.take() {
                    let _ = pipe.read_to_end(&mut stdout);
                }
                if let Some(mut pipe) = child.stderr.take() {
                    let _ = pipe.read_to_end(&mut stderr);
                }
                let stdout = decode_console_bytes(&stdout).trim().to_owned();
                let stderr = decode_console_bytes(&stderr).trim().to_owned();
                if status.success() {
                    return Ok((stdout, stderr));
                }
                let code = status.code().unwrap_or(-1);
                return Err(format!(
                    "{program} exited with code {code}: {stdout} {stderr}"
                ));
            }
            Ok(None) if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{program} exceeded {} s", timeout.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|c| c.load(Ordering::Relaxed))
}

fn run_streamed(
    program: &str,
    args: &[&str],
    cancel: Option<&AtomicBool>,
    mut on_progress: impl FnMut(ToolProgress),
) -> Result<String, String> {
    let exe = system_tool(program)?;
    let mut child = Command::new(&exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{}: {e}", exe.display()))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (tx, rx) = mpsc::channel::<String>();
    let spawn_reader = |pipe: Option<Box<dyn Read + Send>>, tx: mpsc::Sender<String>| {
        std::thread::Builder::new()
            .name("tool-output".into())
            .spawn(move || {
                let Some(mut pipe) = pipe else {
                    return;
                };
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                loop {
                    match pipe.read(&mut tmp) {
                        Ok(0) => break,
                        Ok(n) => buf.extend_from_slice(&tmp[..n]),
                        Err(_) => break,
                    }
                    emit_complete_lines(&mut buf, &tx);
                }
                if !buf.is_empty() {
                    let line = decode_console_bytes(&buf);
                    if !line.trim().is_empty() {
                        let _ = tx.send(line);
                    }
                }
            })
    };
    let out_thread = spawn_reader(
        stdout.map(|s| Box::new(s) as Box<dyn Read + Send>),
        tx.clone(),
    )
    .map_err(|e| e.to_string())?;
    let err_thread = spawn_reader(stderr.map(|s| Box::new(s) as Box<dyn Read + Send>), tx)
        .map_err(|e| e.to_string())?;

    let deadline = Instant::now() + STREAM_TIMEOUT;
    let mut collected = String::new();
    loop {
        if cancelled(cancel) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("cancelled".into());
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{program} timed out"));
        }
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(line) => {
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
            Err(RecvTimeoutError::Timeout) => {
                if child.try_wait().map_err(|e| e.to_string())?.is_some() {
                    // Drain remaining lines after exit.
                    while let Ok(line) = rx.try_recv() {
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
                    break;
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let _ = out_thread.join();
    let _ = err_thread.join();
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

fn emit_complete_lines(buf: &mut Vec<u8>, tx: &mpsc::Sender<String>) {
    // UTF-16LE uses 0A 00 as newline; UTF-8/OEM uses 0A.
    loop {
        if looks_like_utf16le(buf) || buf.starts_with(&[0xFF, 0xFE]) {
            if let Some(pos) = find_utf16_newline(buf) {
                let line_bytes: Vec<u8> = buf.drain(..pos + 2).collect();
                let line = decode_console_bytes(&line_bytes);
                let line = line.trim_end_matches(['\r', '\n']).to_owned();
                if !line.is_empty() {
                    let _ = tx.send(line);
                }
                continue;
            }
        } else if let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            let line_bytes: Vec<u8> = buf.drain(..=pos).collect();
            let line = decode_console_bytes(&line_bytes);
            let line = line.trim_end_matches(['\r', '\n']).to_owned();
            if !line.is_empty() {
                let _ = tx.send(line);
            }
            continue;
        }
        break;
    }
}

fn find_utf16_newline(buf: &[u8]) -> Option<usize> {
    let start = if buf.starts_with(&[0xFF, 0xFE]) { 2 } else { 0 };
    let mut i = start;
    while i + 1 < buf.len() {
        if buf[i] == 0x0A && buf[i + 1] == 0x00 {
            return Some(i);
        }
        i += 2;
    }
    None
}

fn service_is_stopped(name: &str) -> bool {
    wtm_sys::services::list_services()
        .ok()
        .and_then(|list| {
            list.into_iter()
                .find(|s| s.name.eq_ignore_ascii_case(name))
                .map(|s| s.state == wtm_sys::services::ServiceState::Stopped)
        })
        .unwrap_or(false)
}

fn net_stop(name: &str) -> Result<String, String> {
    if service_is_stopped(name) {
        return Ok(format!("{name} already stopped"));
    }
    run_capture("net", &["stop", name]).map(|(out, _)| out)
}

fn net_start(name: &str) -> Result<String, String> {
    match run_capture("net", &["start", name]) {
        Ok((out, _)) => Ok(out),
        Err(e) => {
            if !service_is_stopped(name) {
                Ok(format!("{name} already running"))
            } else {
                Err(e)
            }
        }
    }
}

fn backup_name(dir: &Path, stamp: u64) -> PathBuf {
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "folder".into());
    dir.with_file_name(format!("{name}.brswtm-bak-{stamp}"))
}

fn windows_update_repair(
    cancel: Option<&AtomicBool>,
    mut on_progress: impl FnMut(ToolProgress),
) -> Result<String, String> {
    let mut log = Vec::new();
    let services = ["wuauserv", "bits", "cryptsvc", "msiserver"];
    let mut stopped = Vec::new();
    for name in services {
        if cancelled(cancel) {
            restart_stopped(&stopped, &mut log);
            return Err("cancelled".into());
        }
        on_progress(ToolProgress {
            percent: None,
            line: format!("stop {name}"),
        });
        match net_stop(name) {
            Ok(out) => {
                log.push(out);
                stopped.push(name);
            }
            Err(e) => {
                log.push(format!("stop {name}: {e}"));
                append_log("Repair Windows Update", &format!("stop {name} failed: {e}"));
                restart_stopped(&stopped, &mut log);
                return Err(log.join("\n"));
            }
        }
    }
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let sd = PathBuf::from(&windir).join("SoftwareDistribution");
    let catroot = PathBuf::from(&windir).join("System32").join("catroot2");
    let stamp = unix_stamp();
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for dir in [&sd, &catroot] {
        if dir.exists() {
            let bak = backup_name(dir, stamp);
            match fs::rename(dir, &bak) {
                Ok(()) => {
                    log.push(format!(
                        "moved {} aside to {}",
                        dir.display(),
                        bak.display()
                    ));
                    moved.push((dir.clone(), bak));
                }
                Err(e) => {
                    log.push(format!("could not move {}: {e}", dir.display()));
                    restore_moved(&moved, &mut log);
                    restart_stopped(&stopped, &mut log);
                    append_log("Repair Windows Update", &log.join(" | "));
                    return Err(log.join("\n"));
                }
            }
        }
    }
    let mut restart_failed = false;
    for name in ["cryptsvc", "bits", "wuauserv", "msiserver"] {
        on_progress(ToolProgress {
            percent: None,
            line: format!("start {name}"),
        });
        match net_start(name) {
            Ok(out) => log.push(out),
            Err(e) => {
                restart_failed = true;
                log.push(format!("start {name}: {e}"));
            }
        }
    }
    if restart_failed {
        restore_moved(&moved, &mut log);
        append_log("Repair Windows Update", &log.join(" | "));
        return Err(log.join("\n"));
    }
    append_log("Repair Windows Update", "ok");
    Ok(log.join("\n"))
}

fn restart_stopped(stopped: &[&str], log: &mut Vec<String>) {
    for name in stopped.iter().rev() {
        match net_start(name) {
            Ok(out) => log.push(out),
            Err(e) => log.push(format!("start {name}: {e}")),
        }
    }
}

fn restore_moved(moved: &[(PathBuf, PathBuf)], log: &mut Vec<String>) {
    for (original, bak) in moved.iter().rev() {
        if original.exists() {
            log.push(format!(
                "could not restore {}: {} already exists",
                original.display(),
                original.display()
            ));
            continue;
        }
        match fs::rename(bak, original) {
            Ok(()) => log.push(format!("restored {}", original.display())),
            Err(e) => log.push(format!("could not restore {}: {e}", original.display())),
        }
    }
}

fn spool_queue_dir() -> PathBuf {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    PathBuf::from(windir)
        .join("System32")
        .join("spool")
        .join("PRINTERS")
}

/// Files currently in the print queue, for the confirmation dialog.
pub fn spooler_queue_files() -> Vec<PathBuf> {
    let queue = spool_queue_dir();
    let Ok(entries) = fs::read_dir(&queue) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    files.sort();
    files
}

fn spooler_restart() -> Result<String, String> {
    let mut log = Vec::new();
    match net_stop("spooler") {
        Ok(out) => log.push(out),
        Err(e) => {
            append_log("Restart print spooler", &format!("stop failed: {e}"));
            return Err(e);
        }
    }
    match net_start("spooler") {
        Ok(out) => {
            log.push(out);
            append_log("Restart print spooler", "ok");
            Ok(log.join("\n"))
        }
        Err(e) => {
            log.push(e.clone());
            append_log("Restart print spooler", &format!("start failed: {e}"));
            Err(log.join("\n"))
        }
    }
}

fn spooler_reset() -> Result<String, String> {
    let mut log = Vec::new();
    match net_stop("spooler") {
        Ok(out) => log.push(out),
        Err(e) => {
            log.push(format!("stop spooler: {e}"));
            append_log("Clear print queue", "stop failed; queue was not deleted");
            let _ = net_start("spooler");
            return Err(log.join("\n"));
        }
    }
    let queue = spool_queue_dir();
    let mut delete_error = None;
    if queue.is_dir() {
        if let Ok(entries) = fs::read_dir(&queue) {
            for entry in entries.flatten() {
                let path = entry.path();
                let result = if path.is_dir() {
                    fs::remove_dir_all(&path)
                } else {
                    fs::remove_file(&path)
                };
                if let Err(e) = result {
                    delete_error = Some(format!("could not delete {}: {e}", path.display()));
                    break;
                }
            }
        }
        if delete_error.is_none() {
            log.push(format!("cleared {}", queue.display()));
        }
    }
    let start = net_start("spooler");
    match (delete_error, start) {
        (None, Ok(out)) => {
            log.push(out);
            append_log("Clear print queue", "ok");
            Ok(log.join("\n"))
        }
        (Some(e), start) => {
            log.push(e.clone());
            if let Err(se) = start {
                log.push(se);
            } else if let Ok(out) = start {
                log.push(out);
            }
            append_log("Clear print queue", &e);
            Err(log.join("\n"))
        }
        (None, Err(e)) => {
            log.push(e.clone());
            append_log("Clear print queue", &format!("start failed: {e}"));
            Err(log.join("\n"))
        }
    }
}

fn drive_letter(drive: &str) -> Result<char, String> {
    drive
        .chars()
        .find(|c| c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_uppercase())
        .ok_or_else(|| "drive letter required, e.g. C:".to_string())
}

fn is_system_volume(drive: &str) -> bool {
    let Ok(letter) = drive_letter(drive) else {
        return false;
    };
    let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    sys.chars()
        .find(|c| c.is_ascii_alphabetic())
        .is_some_and(|c| c.to_ascii_uppercase() == letter)
}

fn schedule_chkdsk(drive: &str, repair: bool, extra_confirm: bool) -> Result<String, String> {
    let letter = drive_letter(drive)?;
    let target = format!("{letter}:");
    if repair {
        if is_system_volume(&target) && !extra_confirm {
            return Err(
                "chkdsk /F on the system volume requires a reboot and an extra confirmation".into(),
            );
        }
        let (out, _) = run_capture("cmd", &["/C", &format!("echo Y|chkdsk {target} /F")])?;
        Ok(format!(
            "{out}\nIf Windows asked, the check will run at the next restart."
        ))
    } else {
        run_capture("chkdsk", &[&target, "/scan"]).map(|(out, _)| out)
    }
}

fn save_network_config() -> Result<PathBuf, String> {
    let netsh = run_capture("netsh", &["interface", "ip", "show", "config"])
        .map(|(out, err)| format!("{out}\n{err}"))
        .unwrap_or_else(|e| e);
    let ipconfig = run_capture("ipconfig", &["/all"])
        .map(|(out, err)| format!("{out}\n{err}"))
        .unwrap_or_else(|e| e);
    let path = log_path().with_file_name(format!("network-before-reset-{}.txt", unix_stamp()));
    let body = format!("netsh interface ip show config\n{netsh}\n\nipconfig /all\n{ipconfig}\n");
    fs::write(&path, &body).map_err(|e| format!("cannot save network backup: {e}"))?;
    append_log(
        "Reset network stack",
        &format!("saved current IP/DNS/gateway to {}", path.display()),
    );
    Ok(path)
}

fn network_reset() -> Result<String, String> {
    let backup = save_network_config()?;
    let mut log = vec![format!(
        "saved current network configuration to {}",
        backup.display()
    )];
    match repair::run_repair(RepairAction::NetworkReset) {
        Ok(out) => {
            log.push(out);
            Ok(log.join("\n\n"))
        }
        Err(e) => {
            log.push(e);
            Err(log.join("\n\n"))
        }
    }
}

/// Runs a support action. `confirmed` must be true for mutating actions.
/// `extra_confirm` is required for `chkdsk /F` on the system volume.
pub fn run_tool(
    action: ToolAction,
    confirmed: bool,
    mut on_progress: impl FnMut(ToolProgress),
) -> Result<String, String> {
    run_tool_with(action, confirmed, false, None, &mut on_progress)
}

pub fn run_tool_with(
    action: ToolAction,
    confirmed: bool,
    extra_confirm: bool,
    cancel: Option<&AtomicBool>,
    mut on_progress: impl FnMut(ToolProgress),
) -> Result<String, String> {
    if action.needs_confirm() && !confirmed {
        return Err("confirmation required".into());
    }
    if action.needs_extra_confirm() && !extra_confirm {
        return Err(
            "chkdsk /F on the system volume requires a reboot and an extra confirmation".into(),
        );
    }
    require_admin(&action)?;
    let label = action.label().to_owned();
    let started = Instant::now();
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
        ToolAction::NetworkReset => network_reset(),
        ToolAction::Sfc => run_streamed("sfc", &["/scannow"], cancel, &mut on_progress),
        ToolAction::Dism => run_streamed(
            "DISM",
            &["/Online", "/Cleanup-Image", "/RestoreHealth"],
            cancel,
            &mut on_progress,
        ),
        ToolAction::WindowsUpdateRepair => windows_update_repair(cancel, &mut on_progress),
        ToolAction::SpoolerRestart => spooler_restart(),
        ToolAction::SpoolerReset => spooler_reset(),
        ToolAction::RestorePoint => {
            let script = "Enable-ComputerRestore -Drive \"$env:SystemDrive\\\"; Checkpoint-Computer -Description 'BRS WTM Restore Point' -RestorePointType 'MODIFY_SETTINGS'";
            run_capture("powershell", &["-NoProfile", "-Command", script])
                .map(|_| "System restore point 'BRS WTM Restore Point' created.".to_owned())
        }
        ToolAction::CheckDisk { drive } => schedule_chkdsk(&drive, false, extra_confirm),
        ToolAction::CheckDiskRepair { drive } => schedule_chkdsk(&drive, true, extra_confirm),
    };
    crate::tools_log::record(&label, "", started, &result, |text| {
        format!("ok: {}", text.lines().next().unwrap_or("done"))
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sfc_and_dism_percentages() {
        assert_eq!(parse_percent("Verification 45% complete."), Some(45.0));
        assert_eq!(parse_percent("[=====       10.0%"), Some(10.0));
        assert_eq!(parse_percent("[=====       10.0%]"), Some(10.0));
        assert_eq!(parse_percent("no progress here"), None);
    }

    #[test]
    fn mutating_actions_need_confirmation() {
        assert!(!ToolAction::Status.needs_confirm());
        assert!(ToolAction::Sfc.needs_confirm());
        assert!(ToolAction::SpoolerReset.needs_admin());
        assert!(!ToolAction::FlushDns.needs_admin());
        assert!(ToolAction::SpoolerRestart.needs_confirm());
        assert!(!ToolAction::SpoolerRestart.needs_extra_confirm());
    }

    #[test]
    fn csv_escapes_commas() {
        assert_eq!(csv("plain"), "plain");
        assert_eq!(csv("a,b"), "\"a,b\"");
    }

    #[test]
    fn decodes_utf16le_sfc_output() {
        let mut bytes = vec![0xFF, 0xFE];
        for u in "Verification 45% complete.\r\n".encode_utf16() {
            bytes.extend(u.to_le_bytes());
        }
        let text = decode_console_bytes(&bytes);
        assert!(text.contains("Verification 45% complete."), "{text}");
        assert_eq!(parse_percent(&text), Some(45.0));
    }

    #[test]
    fn decodes_utf8_and_windows_1252() {
        assert_eq!(decode_console_bytes(b"DISM 10%"), "DISM 10%");
        let oem = decode_console_bytes(&[b'c', b'a', b'f', 0xE9]);
        assert!(oem.contains('é') || oem.contains('\u{00E9}'), "{oem}");
    }

    #[test]
    fn log_path_does_not_create_programdata_brswtm() {
        let before = std::env::var_os("ProgramData").map(PathBuf::from);
        let path = log_path();
        if let Some(root) = before {
            let brs = root.join("BRSWTM");
            if !brs.exists() {
                assert!(
                    !path.starts_with(&brs),
                    "must not create or write under {}",
                    brs.display()
                );
            }
        }
        assert!(path.ends_with("system-tools.log"));
    }

    #[test]
    fn system_tool_uses_the_system_directory() {
        let sfc = system_tool("sfc").unwrap();
        let sys = wtm_sys::shell::system_directory().unwrap();
        assert!(sfc.starts_with(&sys), "{}", sfc.display());
        let ps = system_tool("powershell").unwrap();
        assert!(
            ps.ends_with(r"WindowsPowerShell\v1.0\powershell.exe"),
            "{}",
            ps.display()
        );
    }
}
