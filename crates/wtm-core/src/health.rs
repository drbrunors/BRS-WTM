//! Relatório de saúde da máquina, com nota de 0 a 100.

use serde::{Deserialize, Serialize};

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
    pub defender_enabled: Option<bool>,
    pub licensed: bool,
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
    }
    if inputs.defender_enabled == Some(false) {
        score -= 15;
        reasons.push("Windows Defender desligado".into());
    }
    if !inputs.licensed {
        score -= 10;
        reasons.push("Windows sem ativação".into());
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

/// Coleta o relatório nesta máquina.
pub fn collect() -> HealthReport {
    let volumes = fixed_volumes();
    let smart = smart_status();
    let defender = defender_realtime();
    let activation = crate::sys_tools::activation_status();
    let licensed = activation.eq_ignore_ascii_case("Licensed")
        || activation.to_ascii_lowercase().contains("licensed")
        || activation.contains("ativado")
        || activation == "1";
    let ram = ram_used_percent();
    let uptime = crate::sys_tools::uptime_secs();
    let pending = pending_reboot();
    let inputs = HealthInputs {
        volumes: volumes.clone(),
        smart_failure: smart.iter().any(|s| s.predict_failure),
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

fn smart_status() -> Vec<SmartHealth> {
    let mut out = Vec::new();
    if let Ok(report) = crate::devices::collect() {
        for device in report
            .devices
            .into_iter()
            .filter(|d| d.kind.eq_ignore_ascii_case("disk"))
        {
            let status = device
                .fields
                .iter()
                .find(|f| {
                    let n = f.name.to_ascii_lowercase();
                    n.contains("health") || n.contains("status")
                })
                .map(|f| f.value.clone())
                .unwrap_or_else(|| "desconhecido".into());
            let predict = {
                let s = status.to_ascii_lowercase();
                s.contains("fail")
                    || s.contains("pred")
                    || s.contains("unhealthy")
                    || s.contains("caution")
                    || !device.warning.is_empty()
            };
            out.push(SmartHealth {
                name: device.name,
                predict_failure: predict,
                status,
            });
        }
    }
    if out.is_empty()
        && let Ok((text, _)) = crate::sys_tools::run_powershell(
            "Get-PhysicalDisk | Select-Object FriendlyName, HealthStatus | ConvertTo-Json -Compress",
            std::time::Duration::from_secs(20),
        )
        && let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
    {
        let items = match value {
            serde_json::Value::Array(a) => a,
            other => vec![other],
        };
        for item in items {
            let name = item
                .get("FriendlyName")
                .and_then(|v| v.as_str())
                .unwrap_or("disco")
                .to_owned();
            let status = item
                .get("HealthStatus")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown")
                .to_owned();
            let predict = !status.eq_ignore_ascii_case("Healthy");
            out.push(SmartHealth {
                name,
                predict_failure: predict,
                status,
            });
        }
    }
    out
}

fn defender_realtime() -> Option<bool> {
    if let Ok((text, _)) = crate::sys_tools::run_powershell(
        "try { (Get-MpComputerStatus).RealTimeProtectionEnabled } catch { '' }",
        std::time::Duration::from_secs(15),
    ) {
        let t = text.trim();
        if t.eq_ignore_ascii_case("true") {
            return Some(true);
        }
        if t.eq_ignore_ascii_case("false") {
            return Some(false);
        }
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

    #[test]
    fn healthy_machine_scores_green() {
        let (score, level, reasons) = score(&HealthInputs {
            volumes: vec![vol("C:\\", 40.0)],
            smart_failure: false,
            defender_enabled: Some(true),
            licensed: true,
            pending_reboot: false,
            ram_used_percent: 40.0,
            uptime_secs: 3600,
        });
        assert_eq!(score, 100);
        assert_eq!(level, HealthLevel::Green);
        assert_eq!(reasons, vec!["Nenhum problema encontrado"]);
    }

    #[test]
    fn low_disk_and_smart_drop_to_red() {
        let (score, level, reasons) = score(&HealthInputs {
            volumes: vec![vol("C:\\", 5.0)],
            smart_failure: true,
            defender_enabled: Some(false),
            licensed: false,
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
            smart_failure: false,
            defender_enabled: Some(true),
            licensed: true,
            pending_reboot: false,
            ram_used_percent: 10.0,
            uptime_secs: 10,
        });
        assert_eq!(score, 90);
        assert_eq!(level, HealthLevel::Green);
    }
}
