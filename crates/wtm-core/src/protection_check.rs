//! Checklist de proteção: Defender, firewall, Windows Update e antivírus de terceiros.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectionItem {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectionReport {
    pub items: Vec<ProtectionItem>,
    pub third_party_av: Vec<String>,
    pub ok: bool,
}

pub fn collect() -> ProtectionReport {
    let mut items = Vec::new();
    let (rt, age) = defender_status();
    items.push(ProtectionItem {
        name: "Defender em tempo real".into(),
        ok: rt.unwrap_or(false),
        detail: match rt {
            Some(true) => "ligado".into(),
            Some(false) => "desligado".into(),
            None => "não foi possível ler".into(),
        },
    });
    items.push(ProtectionItem {
        name: "Idade das assinaturas".into(),
        ok: age.is_some_and(|d| d <= 7),
        detail: age
            .map(|d| format!("{d} dia(s)"))
            .unwrap_or_else(|| "desconhecida".into()),
    });

    let fw = firewall_profiles();
    items.push(ProtectionItem {
        name: "Firewall".into(),
        ok: fw.iter().all(|(_, on)| *on) && !fw.is_empty(),
        detail: if fw.is_empty() {
            "não foi possível ler".into()
        } else {
            fw.iter()
                .map(|(n, on)| format!("{n}: {}", if *on { "ligado" } else { "desligado" }))
                .collect::<Vec<_>>()
                .join(", ")
        },
    });

    let wu = last_windows_update();
    items.push(ProtectionItem {
        name: "Última atualização do Windows".into(),
        ok: wu.is_some(),
        detail: wu.unwrap_or_else(|| "não encontrada".into()),
    });

    let reboot = crate::health::pending_reboot();
    items.push(ProtectionItem {
        name: "Reinício pendente".into(),
        ok: !reboot,
        detail: if reboot {
            "há reinício pendente".into()
        } else {
            "nenhum".into()
        },
    });

    let third_party_av = third_party_av();
    // Antivírus de terceiros não conta como falha.
    let ok = items.iter().all(|i| i.ok)
        || (!third_party_av.is_empty() && firewall_ok(&items) && !reboot);
    ProtectionReport {
        items,
        third_party_av,
        ok,
    }
}

fn firewall_ok(items: &[ProtectionItem]) -> bool {
    items
        .iter()
        .find(|i| i.name == "Firewall")
        .is_some_and(|i| i.ok)
}

fn defender_status() -> (Option<bool>, Option<u32>) {
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
try {
  $s = Get-MpComputerStatus
  '{0}|{1}' -f $s.RealTimeProtectionEnabled, $s.AntivirusSignatureAge
} catch { '' }
"#;
    if let Ok((text, _)) =
        crate::sys_tools::run_powershell(script, std::time::Duration::from_secs(15))
    {
        let line = text.lines().last().unwrap_or("").trim();
        if let Some((rt, age)) = line.split_once('|') {
            let enabled = match rt.trim().to_ascii_lowercase().as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            };
            let days = age.trim().parse::<u32>().ok();
            return (enabled, days);
        }
    }
    (None, None)
}

fn firewall_profiles() -> Vec<(String, bool)> {
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
Get-NetFirewallProfile | ForEach-Object { '{0}|{1}' -f $_.Name, $_.Enabled }
"#;
    let Ok((text, _)) =
        crate::sys_tools::run_powershell(script, std::time::Duration::from_secs(15))
    else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            let (name, enabled) = line.split_once('|')?;
            let on = matches!(
                enabled.trim().to_ascii_lowercase().as_str(),
                "true" | "1" | "yes"
            );
            Some((name.trim().to_owned(), on))
        })
        .collect()
}

fn last_windows_update() -> Option<String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\Results\Install",
        )
        .ok()?;
    key.get_value::<String, _>("LastSuccessTime").ok()
}

fn third_party_av() -> Vec<String> {
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntiVirusProduct |
  ForEach-Object { $_.displayName }
"#;
    let Ok((text, _)) =
        crate::sys_tools::run_powershell(script, std::time::Duration::from_secs(15))
    else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|n| {
            !n.is_empty()
                && !n.eq_ignore_ascii_case("Windows Defender")
                && !n.to_ascii_lowercase().contains("microsoft defender")
        })
        .map(ToOwned::to_owned)
        .collect()
}

/// Terceiros não derrubam o checklist quando o Defender cede o lugar.
pub fn third_party_does_not_fail(third_party: &[String], defender_realtime: bool) -> bool {
    !third_party.is_empty() || defender_realtime
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn third_party_av_is_not_a_failure() {
        assert!(third_party_does_not_fail(&["Loja AV".into()], false));
        assert!(third_party_does_not_fail(&[], true));
        assert!(!third_party_does_not_fail(&[], false));
    }
}
