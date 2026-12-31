//! Diagnóstico de impressoras: lista, fila, página de teste e porta 9100.

use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrinterInfo {
    pub name: String,
    pub driver: String,
    pub port: String,
    pub status: String,
    pub default: bool,
    pub jobs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrinterReport {
    pub printers: Vec<PrinterInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortTest {
    pub host: String,
    pub port: u16,
    pub ok: bool,
    pub detail: String,
}

pub fn list() -> Result<PrinterReport, String> {
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$printers = @(Get-CimInstance Win32_Printer)
$jobs = @(Get-CimInstance Win32_PrintJob)
$out = foreach ($p in $printers) {
  $count = @($jobs | Where-Object { $_.Name -like ($p.Name + ',*') }).Count
  [pscustomobject]@{
    name = $p.Name
    driver = $p.DriverName
    port = $p.PortName
    status = [string]$p.PrinterStatus
    default = [bool]$p.Default
    jobs = [int]$count
  }
}
$out | ConvertTo-Json -Compress
"#;
    let (text, _) = crate::sys_tools::run_powershell(script, Duration::from_secs(25))?;
    let printers = parse_printer_json(&text)?;
    Ok(PrinterReport { printers })
}

pub fn parse_printer_json(text: &str) -> Result<Vec<PrinterInfo>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let items = match value {
        serde_json::Value::Array(a) => a,
        other => vec![other],
    };
    Ok(items
        .into_iter()
        .map(|item| PrinterInfo {
            name: json_str(&item, "name"),
            driver: json_str(&item, "driver"),
            port: json_str(&item, "port"),
            status: printer_status_label(&json_str(&item, "status")),
            default: item
                .get("default")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            jobs: item.get("jobs").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
        })
        .collect())
}

fn json_str(item: &serde_json::Value, key: &str) -> String {
    item.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned()
}

fn printer_status_label(code: &str) -> String {
    match code {
        "1" => "outro".into(),
        "2" => "desconhecido".into(),
        "3" => "ociosa".into(),
        "4" => "imprimindo".into(),
        "5" => "aquecendo".into(),
        "6" => "parada".into(),
        "7" => "offline".into(),
        "" => "desconhecido".into(),
        other => other.to_owned(),
    }
}

/// Página de teste. Altera a fila: exige confirmação no chamador.
pub fn print_test_page(name: &str) -> Result<String, String> {
    if name.trim().is_empty() || name.contains(['\'', '"', '`', ';', '|', '&']) {
        return Err("nome de impressora inválido".into());
    }
    let script = format!(
        "$p = Get-CimInstance Win32_Printer -Filter \"Name='{}'\"; if (-not $p) {{ throw 'impressora não encontrada' }}; Invoke-CimMethod -InputObject $p -MethodName PrintTestPage | Out-Null; 'página de teste enviada'",
        name.replace('\'', "")
    );
    crate::sys_tools::run_powershell(&script, Duration::from_secs(20)).map(|(out, _)| {
        if out.trim().is_empty() {
            format!("página de teste enviada para {name}")
        } else {
            out
        }
    })
}

/// Testa TCP 9100. Aceita `host` ou `host:porta`.
pub fn test_port_9100(target: &str) -> PortTest {
    let (host, port) = split_host_port(target);
    let addr = format!("{host}:{port}");
    match addr.to_socket_addrs() {
        Ok(mut iter) => {
            if let Some(sock) = iter.next() {
                match TcpStream::connect_timeout(&sock, Duration::from_secs(3)) {
                    Ok(_) => PortTest {
                        host,
                        port,
                        ok: true,
                        detail: "porta aberta".into(),
                    },
                    Err(e) => PortTest {
                        host,
                        port,
                        ok: false,
                        detail: e.to_string(),
                    },
                }
            } else {
                PortTest {
                    host,
                    port,
                    ok: false,
                    detail: "nome sem endereço".into(),
                }
            }
        }
        Err(e) => PortTest {
            host,
            port,
            ok: false,
            detail: e.to_string(),
        },
    }
}

pub fn split_host_port(target: &str) -> (String, u16) {
    if let Ok(sock) = target.parse::<SocketAddr>() {
        return (sock.ip().to_string(), sock.port());
    }
    if let Some((host, port)) = target.rsplit_once(':')
        && let Ok(p) = port.parse::<u16>()
        && !host.is_empty()
        && !host.contains(':')
    {
        return (host.to_owned(), p);
    }
    (target.to_owned(), 9100)
}

/// Extrai um host de porta de impressora de rede (`IP_192.168.0.50`, `192.168.0.50`).
pub fn host_from_printer_port(port: &str) -> Option<String> {
    let trimmed = port.trim();
    if let Some(rest) = trimmed.strip_prefix("IP_") {
        return Some(rest.to_owned());
    }
    if trimmed.parse::<std::net::IpAddr>().is_ok() {
        return Some(trimmed.to_owned());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_and_many_printers() {
        let one = r#"{"name":"EPSON","driver":"EPSON TM","port":"USB001","status":"3","default":true,"jobs":2}"#;
        let list = parse_printer_json(one).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].status, "ociosa");
        assert!(list[0].default);
        let many = r#"[{"name":"A","driver":"d","port":"IP_10.0.0.8","status":"4","default":false,"jobs":0}]"#;
        assert_eq!(parse_printer_json(many).unwrap()[0].name, "A");
    }

    #[test]
    fn reads_network_printer_hosts() {
        assert_eq!(
            host_from_printer_port("IP_192.168.1.20"),
            Some("192.168.1.20".into())
        );
        assert_eq!(split_host_port("10.0.0.5"), ("10.0.0.5".into(), 9100));
        assert_eq!(split_host_port("10.0.0.5:9100"), ("10.0.0.5".into(), 9100));
    }
}
