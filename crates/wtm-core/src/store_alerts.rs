//! Alertas de disco, SMART e temperatura, com limite de repetição.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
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

fn volumes_free() -> Vec<(String, f32)> {
    wtm_sys::volumes::volumes()
        .into_iter()
        .filter(|v| v.kind == wtm_sys::volumes::DriveKind::Fixed && v.total > 0)
        .map(|v| (v.root, (v.free as f64 / v.total as f64 * 100.0) as f32))
        .collect()
}

fn smart_failure_quick() -> bool {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let fail = wtm_sys::physical_disk::predictive_status()
            .iter()
            .any(|(_, _, fail)| *fail);
        let _ = tx.send(fail);
    });
    rx.recv_timeout(Duration::from_secs(3)).unwrap_or(false)
}

/// Leituras leves: volumes, SMART com tempo limite e temperaturas já lidas.
/// Nunca chama o relatório de saúde completo.
pub fn collect_cheap(thresholds: &AlertThresholds, temps: &[(String, f32)]) -> Vec<StoreAlert> {
    if !thresholds.enabled {
        return Vec::new();
    }
    evaluate(thresholds, &volumes_free(), smart_failure_quick(), temps)
}

/// Coleta leituras leves e devolve os alertas atuais.
pub fn current(thresholds: &AlertThresholds) -> Vec<StoreAlert> {
    collect_cheap(thresholds, &[])
}

/// Coletor em thread própria. O laço do serviço só lê o último resultado.
pub struct AlertPump {
    latest: Arc<Mutex<Vec<StoreAlert>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl AlertPump {
    pub fn start<F>(interval: Duration, mut collect: F) -> Self
    where
        F: FnMut() -> Vec<StoreAlert> + Send + 'static,
    {
        let latest = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let latest_bg = latest.clone();
        let stop_bg = stop.clone();
        let handle = thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                let alerts = collect();
                *latest_bg.lock().unwrap_or_else(PoisonError::into_inner) = alerts;
                let deadline = Instant::now() + interval;
                while Instant::now() < deadline && !stop_bg.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_millis(50));
                }
            }
        });
        Self {
            latest,
            stop,
            handle: Some(handle),
        }
    }

    /// Último lote, sem esperar o coletor.
    pub fn take(&self) -> Vec<StoreAlert> {
        std::mem::take(&mut *self.latest.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Drop for AlertPump {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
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

    #[test]
    fn slow_collector_does_not_delay_the_tick() {
        let pump = AlertPump::start(Duration::from_secs(60), || {
            thread::sleep(Duration::from_secs(2));
            vec![StoreAlert {
                key: "slow".into(),
                message: "lento".into(),
            }]
        });
        let started = Instant::now();
        let mut ticks = 0u32;
        while started.elapsed() < Duration::from_millis(200) {
            let _ = pump.take();
            ticks += 1;
            thread::sleep(Duration::from_millis(10));
        }
        assert!(ticks >= 5, "ticks {ticks}");
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "tick waited on the collector"
        );
        drop(pump);
    }
}
