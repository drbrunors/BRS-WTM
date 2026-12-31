//! Alertas de disco, SMART e temperatura, com limite de repetição.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Limites padrão e configuráveis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlertThresholds {
    pub enabled: bool,
    pub disk_free_percent: f32,
    pub temp_celsius: f32,
    pub cooldown_secs: u64,
}

impl Default for AlertThresholds {
    fn default() -> Self {
        Self {
            enabled: true,
            disk_free_percent: 10.0,
            temp_celsius: 90.0,
            cooldown_secs: 3600,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreAlert {
    pub key: String,
    pub message: String,
}

/// Decide quais alertas disparar a partir de leituras já coletadas.
pub fn evaluate(
    thresholds: &AlertThresholds,
    volumes: &[(String, f32)],
    smart_failure: bool,
    temps: &[(String, f32)],
) -> Vec<StoreAlert> {
    if !thresholds.enabled {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (root, free) in volumes {
        if *free < thresholds.disk_free_percent {
            out.push(StoreAlert {
                key: format!("disk:{root}"),
                message: format!(
                    "Pouco espaço em {root}: {free:.0}% livre (limite {:.0}%)",
                    thresholds.disk_free_percent
                ),
            });
        }
    }
    if smart_failure {
        out.push(StoreAlert {
            key: "smart".into(),
            message: "Disco com falha preditiva SMART".into(),
        });
    }
    for (name, temp) in temps {
        if temp.is_finite() && *temp >= thresholds.temp_celsius {
            out.push(StoreAlert {
                key: format!("temp:{name}"),
                message: format!(
                    "Temperatura alta em {name}: {temp:.0} °C (limite {:.0} °C)",
                    thresholds.temp_celsius
                ),
            });
        }
    }
    out
}

/// Evita repetir o mesmo alerta antes do intervalo.
#[derive(Debug, Default)]
pub struct RateLimit {
    last: HashMap<String, Instant>,
}

impl RateLimit {
    pub fn allow(&mut self, key: &str, now: Instant, cooldown: Duration) -> bool {
        if let Some(prev) = self.last.get(key)
            && now.saturating_duration_since(*prev) < cooldown
        {
            return false;
        }
        self.last.insert(key.to_owned(), now);
        true
    }
}

/// Coleta leituras leves e devolve os alertas atuais.
pub fn current(thresholds: &AlertThresholds) -> Vec<StoreAlert> {
    let volumes: Vec<(String, f32)> = wtm_sys::volumes::volumes()
        .into_iter()
        .filter(|v| v.kind == wtm_sys::volumes::DriveKind::Fixed && v.total > 0)
        .map(|v| (v.root, (v.free as f64 / v.total as f64 * 100.0) as f32))
        .collect();
    let smart = crate::health::collect()
        .smart
        .iter()
        .any(|s| s.predict_failure);
    evaluate(thresholds, &volumes, smart, &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_and_temperature_raise_alerts() {
        let t = AlertThresholds::default();
        let alerts = evaluate(
            &t,
            &[("C:\\".into(), 4.0), ("D:\\".into(), 40.0)],
            true,
            &[("CPU".into(), 95.0)],
        );
        assert_eq!(alerts.len(), 3);
        assert!(alerts.iter().any(|a| a.key.starts_with("disk:")));
        assert!(alerts.iter().any(|a| a.key == "smart"));
        assert!(alerts.iter().any(|a| a.key.starts_with("temp:")));
    }

    #[test]
    fn rate_limit_holds_repeats() {
        let mut limit = RateLimit::default();
        let now = Instant::now();
        assert!(limit.allow("disk:C", now, Duration::from_secs(60)));
        assert!(!limit.allow(
            "disk:C",
            now + Duration::from_secs(10),
            Duration::from_secs(60)
        ));
        assert!(limit.allow(
            "disk:C",
            now + Duration::from_secs(61),
            Duration::from_secs(60)
        ));
    }
}
