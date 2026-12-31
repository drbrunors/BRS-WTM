//! Relógio local, fuso, origem do w32time e comparação NTP.

use std::net::UdpSocket;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClockReport {
    pub local_time: String,
    pub timezone: String,
    pub sync_source: String,
    pub last_sync: String,
    pub ntp_offset_ms: Option<i64>,
    pub ntp_detail: String,
}

pub fn report() -> ClockReport {
    let local_time = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let timezone = timezone_name();
    let (sync_source, last_sync) = w32time_status();
    let (ntp_offset_ms, ntp_detail) = match ntp_offset("time.windows.com:123") {
        Ok(ms) => (
            Some(ms),
            format!("desvio {ms} ms em relação a time.windows.com"),
        ),
        Err(e) => (None, e),
    };
    ClockReport {
        local_time,
        timezone,
        sync_source,
        last_sync,
        ntp_offset_ms,
        ntp_detail,
    }
}

fn timezone_name() -> String {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\TimeZoneInformation")
        .ok()
        .and_then(|k| k.get_value::<String, _>("TimeZoneKeyName").ok())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| chrono::Local::now().offset().to_string())
}

fn w32time_status() -> (String, String) {
    match crate::sys_tools::run_system("w32tm", &["/query", "/status"], Duration::from_secs(10)) {
        Ok((out, _)) => {
            let source = field(&out, &["Source:", "Fonte:", "Origem:"])
                .unwrap_or_else(|| "desconhecida".into());
            let last = field(
                &out,
                &[
                    "Last Successful Sync Time:",
                    "Hora da Última Sincronização com Êxito:",
                    "Horário da última sincronização bem-sucedida:",
                ],
            )
            .unwrap_or_else(|| "desconhecida".into());
            (source, last)
        }
        Err(e) => (format!("indisponível ({e})"), "indisponível".into()),
    }
}

fn field(text: &str, keys: &[&str]) -> Option<String> {
    for line in text.lines() {
        for key in keys {
            if let Some(rest) = line.split_once(key).map(|(_, r)| r.trim())
                && !rest.is_empty()
            {
                return Some(rest.to_owned());
            }
        }
    }
    None
}

/// Consulta NTP e devolve o desvio em milissegundos (positivo = relógio local adiantado).
pub fn ntp_offset(server: &str) -> Result<i64, String> {
    let socket = UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    socket
        .set_read_timeout(Some(Duration::from_secs(3)))
        .map_err(|e| e.to_string())?;
    socket
        .set_write_timeout(Some(Duration::from_secs(3)))
        .map_err(|e| e.to_string())?;
    let mut packet = [0u8; 48];
    packet[0] = 0x1B;
    socket.send_to(&packet, server).map_err(|e| e.to_string())?;
    let mut buf = [0u8; 48];
    socket.recv_from(&mut buf).map_err(|e| e.to_string())?;
    let ntp = ntp_to_unix_ms(&buf[40..48])?;
    let local = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis() as i64;
    Ok(local - ntp)
}

/// Converte o carimbo NTP de 64 bits (segundos desde 1900) para Unix ms.
pub fn ntp_to_unix_ms(bytes: &[u8]) -> Result<i64, String> {
    if bytes.len() < 8 {
        return Err("resposta NTP incompleta".into());
    }
    let secs = u32::from_be_bytes(bytes[0..4].try_into().unwrap()) as i64;
    let frac = u32::from_be_bytes(bytes[4..8].try_into().unwrap()) as i64;
    const NTP_UNIX: i64 = 2_208_988_800;
    let unix_secs = secs - NTP_UNIX;
    let ms = unix_secs * 1000 + (frac * 1000) / 4_294_967_296;
    Ok(ms)
}

/// Sincroniza a hora. Quem chama confirma e exige administrador.
pub fn resync() -> Result<String, String> {
    let _ = crate::sys_tools::run_system("net", &["start", "w32time"], Duration::from_secs(15));
    crate::sys_tools::run_system("w32tm", &["/resync"], Duration::from_secs(20)).map(|(out, _)| {
        if out.trim().is_empty() {
            "hora sincronizada".into()
        } else {
            out
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_ntp_epoch() {
        // 1900-01-01 plus NTP_UNIX seconds = Unix epoch.
        let mut bytes = [0u8; 8];
        bytes[0..4].copy_from_slice(&2_208_988_800u32.to_be_bytes());
        assert_eq!(ntp_to_unix_ms(&bytes).unwrap(), 0);
    }

    #[test]
    fn reads_w32tm_fields() {
        let text =
            "Source: time.windows.com,0x9\nLast Successful Sync Time: 12/31/2026 10:00:00 AM";
        assert_eq!(
            field(text, &["Source:"]).as_deref(),
            Some("time.windows.com,0x9")
        );
    }
}
