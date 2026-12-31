//! Relatório de saúde da máquina, com nota de 0 a 100.

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Tempo máximo de cada coletor lento.
const COLLECTOR_TIMEOUT: Duration = Duration::from_secs(10);

/// Faixa da nota.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HealthLevel {
    Green,
    Yellow,
    Red,
}

impl HealthLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Green => "verde",
            Self::Yellow => "amarelo",
            Self::Red => "vermelho",
        }
    }
}

/// Espaço livre de um volume fixo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VolumeHealth {
    pub root: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
    pub free_percent: f32,
}

/// Estado SMART / falha preditiva de um disco.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartHealth {
    pub name: String,
    pub predict_failure: bool,
    pub status: String,
}

/// Relatório completo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HealthReport {
    pub hostname: String,
    pub volumes: Vec<VolumeHealth>,
    pub smart: Vec<SmartHealth>,
    pub defender_enabled: Option<bool>,
    pub activation: String,
    pub uptime_secs: u64,
    pub pending_reboot: bool,
    pub ram_used_percent: f32,
    pub score: u8,
    pub level: HealthLevel,
    pub reasons: Vec<String>,
}

/// Entrada pura da nota, para testes sem o Windows.
#[derive(Debug, Clone)]
pub struct HealthInputs {
    pub volumes: Vec<VolumeHealth>,
    pub smart_failure: bool,
    /// SMART não pôde ser lido a tempo.
    pub smart_unknown: bool,
    pub defender_enabled: Option<bool>,
    /// `None` quando a ativação não pôde ser verificada.
    pub licensed: Option<bool>,
    pub pending_reboot: bool,
    pub ram_used_percent: f32,
    pub uptime_secs: u64,
}

/// Calcula a nota e os motivos em português.
pub fn score(inputs: &HealthInputs) -> (u8, HealthLevel, Vec<String>) {
    let mut score: i32 = 100;
    let mut reasons = Vec::new();

    for volume in &inputs.volumes {
        if volume.total_bytes == 0 {
            continue;
        }
        if volume.free_percent < 10.0 {
            score -= 25;
            reasons.push(format!(
                "Pouco espaço em {}: {:.0}% livre",
                volume.root, volume.free_percent
            ));
        } else if volume.free_percent < 20.0 {
            score -= 10;
            reasons.push(format!(
                "Espaço baixo em {}: {:.0}% livre",
                volume.root, volume.free_percent
            ));
        }
    }

    if inputs.smart_failure {
        score -= 30;
        reasons.push("Disco com falha preditiva SMART".into());
    } else if inputs.smart_unknown {
        reasons.push("SMART: não foi possível verificar".into());
    }
    if inputs.defender_enabled == Some(false) {
        score -= 15;
        reasons.push("Windows Defender desligado".into());
    } else if inputs.defender_enabled.is_none() {
        reasons.push("Defender: não foi possível verificar".into());
    }
    match inputs.licensed {
        Some(false) => {
            score -= 10;
            reasons.push("Windows sem ativação".into());
        }
        None => reasons.push("Ativação: não foi possível verificar".into()),
        Some(true) => {}
    }
    if inputs.pending_reboot {
        score -= 5;
        reasons.push("Reinício pendente".into());
    }
    if inputs.ram_used_percent >= 90.0 {
        score -= 10;
        reasons.push(format!("Memória em uso: {:.0}%", inputs.ram_used_percent));
    }
    if inputs.uptime_secs > 30 * 24 * 3600 {
        score -= 5;
        reasons.push("Máquina ligada há mais de 30 dias".into());
    }

    let score = score.clamp(0, 100) as u8;
    let level = if score >= 80 {
        HealthLevel::Green
    } else if score >= 50 {
        HealthLevel::Yellow
    } else {
        HealthLevel::Red
    };
    if reasons.is_empty() {
        reasons.push("Nenhum problema encontrado".into());
    }
    (score, level, reasons)
}

fn with_timeout<T: Send + 'static>(
    timeout: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(work());
    });
    rx.recv_timeout(timeout).ok()
}

/// Interpreta o texto de ativação. Desconhecido não é "sem ativação".
pub fn licensed_from_status(status: &str) -> Option<bool> {
    let trimmed = status.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("Unknown")
        || trimmed.to_ascii_lowercase().contains("não foi possível")
    {
        return None;
    }
    let lower = trimmed.to_lowercase();
    if lower.contains("unlicensed")
        || lower.contains("not licensed")
        || lower.contains("notification")
        || lower.contains("desativado")
        || lower.contains("sem ativação")
        || lower.contains("não ativado")
    {
        return Some(false);
    }
    if trimmed.eq_ignore_ascii_case("Licensed")
        || trimmed.to_ascii_lowercase().contains("licensed")
        || trimmed.contains("ativado")
        || trimmed == "1"
    {
        return Some(true);
    }
    Some(false)
}

/// Coleta o relatório nesta máquina. Os coletores lentos correm juntos.
pub fn collect() -> HealthReport {
    let volumes = fixed_volumes();
    let ram = ram_used_percent();
    let uptime = crate::sys_tools::uptime_secs();
    let pending = pending_reboot();

    let smart_h = thread::spawn(|| with_timeout(COLLECTOR_TIMEOUT, smart_status));
    let defender_h = thread::spawn(|| with_timeout(COLLECTOR_TIMEOUT, defender_realtime));
    let activation_h =
        thread::spawn(|| with_timeout(COLLECTOR_TIMEOUT, crate::sys_tools::activation_status));

    let smart = smart_h.join().ok().flatten();
    let defender = defender_h.join().ok().flatten().flatten();
    let activation = activation_h
        .join()
        .ok()
        .flatten()
        .unwrap_or_else(|| "não foi possível verificar".into());
    let licensed = licensed_from_status(&activation);
    let smart_unknown = smart.is_none();
    let smart = smart.unwrap_or_default();

    let inputs = HealthInputs {
        volumes: volumes.clone(),
        smart_failure: smart.iter().any(|s| s.predict_failure),
        smart_unknown,
        defender_enabled: defender,
        licensed,
        pending_reboot: pending,
        ram_used_percent: ram,
        uptime_secs: uptime,
    };
    let (score, level, reasons) = score(&inputs);
    HealthReport {
        hostname: crate::sys_tools::hostname(),
        volumes,
        smart,
        defender_enabled: defender,
        activation,
        uptime_secs: uptime,
        pending_reboot: pending,
        ram_used_percent: ram,
        score,
        level,
        reasons,
    }
}

fn fixed_volumes() -> Vec<VolumeHealth> {
    wtm_sys::volumes::volumes()
        .into_iter()
        .filter(|v| v.kind == wtm_sys::volumes::DriveKind::Fixed && v.total > 0)
        .map(|v| {
            let free_percent = (v.free as f64 / v.total as f64 * 100.0) as f32;
            VolumeHealth {
                root: v.root,
                free_bytes: v.free,
                total_bytes: v.total,
                free_percent,
            }
        })
        .collect()
}

fn ram_used_percent() -> f32 {
    wtm_sys::system::memory_status()
        .map(|m| m.load_percent as f32)
        .unwrap_or(0.0)
}

/// SMART rápido: IOCTL de falha preditiva e log NVMe, sem WMI.
pub fn smart_status() -> Vec<SmartHealth> {
    wtm_sys::physical_disk::predictive_status()
        .into_iter()
        .map(|(_, name, predict_failure)| SmartHealth {
            name,
            predict_failure,
            status: if predict_failure {
                "falha preditiva".into()
            } else {
                "ok".into()
            },
        })
        .collect()
}

fn defender_realtime() -> Option<bool> {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let disabled = |path: &str, name: &str| {
        hklm.open_subkey(path)
            .ok()
            .and_then(|k| k.get_value::<u32, _>(name).ok())
            .is_some_and(|v| v != 0)
    };
    if disabled(
        r"SOFTWARE\Policies\Microsoft\Windows Defender",
        "DisableAntiSpyware",
    ) || disabled(
        r"SOFTWARE\Policies\Microsoft\Windows Defender\Real-Time Protection",
        "DisableRealtimeMonitoring",
    ) || disabled(
        r"SOFTWARE\Microsoft\Windows Defender\Real-Time Protection",
        "DisableRealtimeMonitoring",
    ) {
        return Some(false);
    }
    if hklm
        .open_subkey(r"SOFTWARE\Microsoft\Windows Defender")
        .is_ok()
        || hklm
            .open_subkey(r"SOFTWARE\Microsoft\Windows Defender\Real-Time Protection")
            .is_ok()
    {
        return Some(true);
    }
    None
}

/// Chaves clássicas de reinício pendente.
pub fn pending_reboot() -> bool {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    if hklm
        .open_subkey(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending",
        )
        .is_ok()
    {
        return true;
    }
    if hklm
        .open_subkey(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired",
        )
        .is_ok()
    {
        return true;
    }
    if let Ok(key) = hklm.open_subkey(r"SYSTEM\CurrentControlSet\Control\Session Manager")
        && let Ok(values) = key.get_value::<Vec<String>, _>("PendingFileRenameOperations")
        && values.iter().any(|v| !v.is_empty())
    {
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vol(root: &str, free: f32) -> VolumeHealth {
        VolumeHealth {
            root: root.into(),
            free_bytes: (free * 10.0) as u64,
            total_bytes: 1000,
            free_percent: free,
        }
    }

    fn healthy() -> HealthInputs {
        HealthInputs {
            volumes: vec![vol("C:\\", 40.0)],
            smart_failure: false,
            smart_unknown: false,
            defender_enabled: Some(true),
            licensed: Some(true),
            pending_reboot: false,
            ram_used_percent: 40.0,
            uptime_secs: 3600,
        }
    }

    #[test]
    fn healthy_machine_scores_green() {
        let (score, level, reasons) = score(&healthy());
        assert_eq!(score, 100);
        assert_eq!(level, HealthLevel::Green);
        assert_eq!(reasons, vec!["Nenhum problema encontrado"]);
    }

    #[test]
    fn low_disk_and_smart_drop_to_red() {
        let (score, level, reasons) = score(&HealthInputs {
            volumes: vec![vol("C:\\", 5.0)],
            smart_failure: true,
            smart_unknown: false,
            defender_enabled: Some(false),
            licensed: Some(false),
            pending_reboot: true,
            ram_used_percent: 95.0,
            uptime_secs: 40 * 24 * 3600,
        });
        assert!(score < 50, "{score}");
        assert_eq!(level, HealthLevel::Red);
        assert!(reasons.iter().any(|r| r.contains("SMART")));
        assert!(reasons.iter().any(|r| r.contains("espaço")));
    }

    #[test]
    fn twenty_percent_free_is_yellow_warning() {
        let (score, level, _) = score(&HealthInputs {
            volumes: vec![vol("D:\\", 15.0)],
            ..healthy()
        });
        assert_eq!(score, 90);
        assert_eq!(level, HealthLevel::Green);
    }

    #[test]
    fn unknown_activation_is_not_unlicensed() {
        assert_eq!(licensed_from_status("Licensed"), Some(true));
        assert_eq!(licensed_from_status("Unknown"), None);
        assert_eq!(licensed_from_status("não foi possível verificar"), None);
        assert_eq!(licensed_from_status("Unlicensed"), Some(false));
        let (score, _, reasons) = score(&HealthInputs {
            licensed: None,
            ..healthy()
        });
        assert_eq!(score, 100);
        assert!(
            reasons
                .iter()
                .any(|r| r.contains("não foi possível verificar"))
        );
        assert!(!reasons.iter().any(|r| r.contains("sem ativação")));
    }

    #[test]
    fn timed_out_smart_is_not_a_failure() {
        let (score, _, reasons) = score(&HealthInputs {
            smart_unknown: true,
            ..healthy()
        });
        assert_eq!(score, 100);
        assert!(reasons.iter().any(|r| r.contains("SMART")));
    }
}
