//! Relatório da visita e inventário em uma linha por PC.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::health::HealthReport;
use crate::net_test::NetTestReport;
use crate::printers::PrinterReport;
use crate::protection_check::ProtectionReport;
use crate::tools_log::LogEntry;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisitReport {
    pub collected_at: String,
    pub hostname: String,
    pub user: String,
    pub windows: String,
    pub build: String,
    pub health: HealthReport,
    pub protection: ProtectionReport,
    pub network: NetTestReport,
    pub printers: PrinterReport,
    pub log: Vec<LogEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryRow {
    pub hostname: String,
    pub user: String,
    pub os: String,
    pub build: String,
    pub cpu: String,
    pub ram: String,
    pub disk: String,
    pub serial: String,
    pub mac_ip: String,
    pub av: String,
    pub activation: String,
    pub uptime: String,
    pub date: String,
}

pub fn visits_dir() -> PathBuf {
    documents_dir().join("BRS WTM").join("visitas")
}

fn documents_dir() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        return PathBuf::from(profile).join("Documents");
    }
    std::env::temp_dir()
}

pub fn collect() -> Result<VisitReport, String> {
    let status = crate::sys_tools::machine_status();
    Ok(VisitReport {
        collected_at: crate::tools_log::iso_now(),
        hostname: status.hostname,
        user: std::env::var("USERNAME").unwrap_or_else(|_| "unknown".into()),
        windows: status.windows,
        build: status.build,
        health: crate::health::collect(),
        protection: crate::protection_check::collect(),
        network: crate::net_test::run(&[]),
        printers: crate::printers::list().unwrap_or(PrinterReport {
            printers: Vec::new(),
        }),
        log: crate::tools_log::entries_on_day(&crate::tools_log::today_stamp()),
    })
}

pub fn write_report(report: &VisitReport) -> Result<(PathBuf, PathBuf), String> {
    let dir = visits_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let base = format!("{}-{stamp}", report.hostname);
    let json_path = dir.join(format!("{base}.json"));
    let md_path = dir.join(format!("{base}.md"));
    let json = serde_json::to_string_pretty(report).map_err(|e| e.to_string())?;
    std::fs::write(&json_path, json).map_err(|e| e.to_string())?;
    std::fs::write(&md_path, markdown(report)).map_err(|e| e.to_string())?;
    Ok((md_path, json_path))
}

pub fn markdown(report: &VisitReport) -> String {
    let mut out = String::new();
    out.push_str(&format!("# Visita {}\n\n", report.hostname));
    out.push_str(&format!("- Quando: {}\n", report.collected_at));
    out.push_str(&format!("- Usuário: {}\n", report.user));
    out.push_str(&format!(
        "- Windows: {} ({})\n",
        report.windows, report.build
    ));
    out.push_str(&format!(
        "- Saúde: {} ({})\n",
        report.health.score,
        report.health.level.as_str()
    ));
    for reason in &report.health.reasons {
        out.push_str(&format!("  - {reason}\n"));
    }
    out.push_str("\n## Proteção\n\n");
    for item in &report.protection.items {
        out.push_str(&format!(
            "- {}: {} ({})\n",
            item.name,
            if item.ok { "ok" } else { "atenção" },
            item.detail
        ));
    }
    if !report.protection.third_party_av.is_empty() {
        out.push_str(&format!(
            "- Antivírus de terceiros: {}\n",
            report.protection.third_party_av.join(", ")
        ));
    }
    out.push_str("\n## Rede\n\n");
    for ping in &report.network.pings {
        let label = if ping.role.is_empty() {
            ping.target.clone()
        } else {
            format!("{} {}", ping.role, ping.target)
        };
        out.push_str(&format!(
            "- {}: {} {}\n",
            label,
            if ping.ok { "ok" } else { "falhou" },
            ping.latency_ms
                .map(|ms| format!("{ms:.0} ms"))
                .unwrap_or_default()
        ));
    }
    out.push_str("\n## Impressoras\n\n");
    for printer in &report.printers.printers {
        out.push_str(&format!(
            "- {} · {} · {} · {} · trabalhos {}\n",
            printer.name, printer.driver, printer.port, printer.status, printer.jobs
        ));
    }
    out.push_str("\n## Registro do dia\n\n");
    for entry in &report.log {
        out.push_str(&format!(
            "- {} {} → {}\n",
            entry.timestamp, entry.action, entry.result
        ));
    }
    out
}

pub fn inventory_row() -> Result<InventoryRow, String> {
    let inv = crate::sys_tools::collect_inventory()?;
    let protection = crate::protection_check::collect();
    let av = if !protection.third_party_av.is_empty() {
        protection.third_party_av.join(", ")
    } else if protection
        .items
        .iter()
        .any(|i| i.name.starts_with("Defender") && i.ok)
    {
        "Windows Defender".into()
    } else {
        "não detectado".into()
    };
    let disk = inv
        .disks
        .iter()
        .map(|d| format!("{} {}", d.name, d.size))
        .collect::<Vec<_>>()
        .join(" | ");
    let mac_ip = inv
        .adapters
        .iter()
        .map(|a| format!("{} {}", a.name, a.ipv4.join(",")))
        .collect::<Vec<_>>()
        .join(" | ");
    Ok(InventoryRow {
        hostname: inv.hostname,
        user: std::env::var("USERNAME").unwrap_or_else(|_| "unknown".into()),
        os: inv.windows,
        build: inv.build,
        cpu: inv.cpu,
        ram: inv.ram_bytes.to_string(),
        disk,
        serial: machine_serial(),
        mac_ip,
        av,
        activation: inv.activation,
        uptime: inv.uptime_secs.to_string(),
        date: crate::tools_log::iso_now(),
    })
}

fn machine_serial() -> String {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\BIOS")
        .ok()
        .and_then(|k| k.get_value::<String, _>("SystemSerialNumber").ok())
        .unwrap_or_default()
}

pub const CSV_HEADER: &str =
    "hostname;usuario;sistema;build;cpu;ram;disco;serial;mac_ip;av;ativacao;uptime;data";

pub fn csv_escape(value: &str) -> String {
    if value.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

pub fn csv_row(row: &InventoryRow) -> String {
    [
        row.hostname.as_str(),
        row.user.as_str(),
        row.os.as_str(),
        row.build.as_str(),
        row.cpu.as_str(),
        row.ram.as_str(),
        row.disk.as_str(),
        row.serial.as_str(),
        row.mac_ip.as_str(),
        row.av.as_str(),
        row.activation.as_str(),
        row.uptime.as_str(),
        row.date.as_str(),
    ]
    .into_iter()
    .map(csv_escape)
    .collect::<Vec<_>>()
    .join(";")
}

/// Acrescenta uma linha. Grava BOM UTF-8 e cabeçalho se o arquivo for novo.
pub fn append_inventory_csv(path: &Path, row: &InventoryRow) -> Result<(), String> {
    let new = !path.exists()
        || std::fs::metadata(path)
            .map(|m| m.len() == 0)
            .unwrap_or(true);
    let mut body = Vec::new();
    if new {
        body.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        body.extend_from_slice(CSV_HEADER.as_bytes());
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(csv_row(row).as_bytes());
    body.extend_from_slice(b"\r\n");
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(&body).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_row_uses_semicolon_and_escapes() {
        let row = InventoryRow {
            hostname: "PDV01".into(),
            user: "caixa".into(),
            os: "Windows 11".into(),
            build: "26100".into(),
            cpu: "CPU; especial".into(),
            ram: "8".into(),
            disk: "C:".into(),
            serial: "ABC".into(),
            mac_ip: "00-11".into(),
            av: "Defender".into(),
            activation: "Licensed".into(),
            uptime: "10".into(),
            date: "2026-12-31".into(),
        };
        let line = csv_row(&row);
        assert!(line.starts_with("PDV01;caixa;"));
        assert!(line.contains("\"CPU; especial\""));
        assert_eq!(CSV_HEADER.split(';').count(), 13);
    }

    #[test]
    fn append_writes_bom_and_header_once() {
        let path = std::env::temp_dir().join(format!("brs-inv-{}.csv", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let row = InventoryRow {
            hostname: "A".into(),
            user: "u".into(),
            os: "os".into(),
            build: "1".into(),
            cpu: "c".into(),
            ram: "1".into(),
            disk: "d".into(),
            serial: "s".into(),
            mac_ip: "m".into(),
            av: "av".into(),
            activation: "ok".into(),
            uptime: "1".into(),
            date: "d".into(),
        };
        append_inventory_csv(&path, &row).unwrap();
        append_inventory_csv(&path, &row).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..3], &[0xEF, 0xBB, 0xBF]);
        let text = String::from_utf8_lossy(&bytes[3..]);
        assert_eq!(text.matches(CSV_HEADER).count(), 1);
        assert_eq!(text.lines().count(), 3);
        let _ = std::fs::remove_file(&path);
    }
}
