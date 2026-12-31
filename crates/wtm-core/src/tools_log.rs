//! Registro de auditoria das ferramentas do sistema.
//!
//! Cada linha é um objeto JSON com data ISO, usuário, máquina, ação,
//! argumentos, resultado, código de saída e duração. O arquivo gira em
//! 5 MiB e guarda até cinco gerações.

use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Tamanho máximo de cada geração.
pub const MAX_BYTES: u64 = 5 * 1024 * 1024;
/// Quantas gerações ficam no disco (`system-tools.log` … `.4`).
pub const KEEP: usize = 5;

/// Uma entrada do registro de auditoria.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp: String,
    pub user: String,
    pub hostname: String,
    pub action: String,
    pub args: String,
    pub result: String,
    pub exit_code: i32,
    pub duration_ms: u64,
}

impl LogEntry {
    pub fn new(
        action: impl Into<String>,
        args: impl Into<String>,
        result: impl Into<String>,
        exit_code: i32,
        duration: Duration,
    ) -> Self {
        Self {
            timestamp: iso_now(),
            user: current_user(),
            hostname: crate::sys_tools::hostname(),
            action: action.into(),
            args: args.into(),
            result: result.into(),
            exit_code,
            duration_ms: duration.as_millis() as u64,
        }
    }
}

/// Data e hora locais no formato ISO-8601 com deslocamento.
pub fn iso_now() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

fn current_user() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "unknown".into())
}

/// Gira o arquivo quando ele passa de [`MAX_BYTES`].
pub fn rotate_if_needed(path: &Path) -> std::io::Result<()> {
    rotate_if_needed_with(path, MAX_BYTES, KEEP)
}

/// Versão testável da rotação, com limite e quantidade configuráveis.
pub fn rotate_if_needed_with(path: &Path, max_bytes: u64, keep: usize) -> std::io::Result<()> {
    let Ok(meta) = fs::metadata(path) else {
        return Ok(());
    };
    if meta.len() < max_bytes || keep == 0 {
        return Ok(());
    }
    let oldest = rotated_path(path, keep - 1);
    let _ = fs::remove_file(&oldest);
    // `i` starts at 2: index 0 is the live file, moved only after the
    // older generations have shifted. Renaming it here made the final
    // rename fail with NotFound, and Windows rename refuses an existing
    // destination.
    for i in (2..keep).rev() {
        let from = rotated_path(path, i - 1);
        let to = rotated_path(path, i);
        if from.exists() {
            let _ = fs::remove_file(&to);
            fs::rename(&from, &to)?;
        }
    }
    let first = rotated_path(path, 1);
    let _ = fs::remove_file(&first);
    fs::rename(path, first)?;
    Ok(())
}

fn rotated_path(path: &Path, index: usize) -> PathBuf {
    if index == 0 {
        return path.to_path_buf();
    }
    let mut name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "system-tools.log".into());
    name.push('.');
    name.push_str(&index.to_string());
    path.with_file_name(name)
}

/// Acrescenta uma entrada, girando o arquivo quando preciso.
pub fn append(entry: &LogEntry) {
    append_to(&crate::sys_tools::log_path(), entry);
}

pub fn append_to(path: &Path, entry: &LogEntry) {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = rotate_if_needed(path);
    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    if let Ok(line) = serde_json::to_string(entry) {
        let _ = writeln!(file, "{line}");
    }
}

/// Lê as entradas, inclusive as gerações giradas, da mais antiga para a mais nova.
pub fn read_entries(since: Option<&str>) -> Vec<LogEntry> {
    read_entries_from(&crate::sys_tools::log_path(), since)
}

pub fn read_entries_from(path: &Path, since: Option<&str>) -> Vec<LogEntry> {
    let mut files = Vec::new();
    for i in (1..KEEP).rev() {
        files.push(rotated_path(path, i));
    }
    files.push(path.to_path_buf());
    let mut out = Vec::new();
    for file in files {
        let Ok(reader) = fs::File::open(&file).map(BufReader::new) else {
            continue;
        };
        for line in reader.lines().map_while(Result::ok) {
            if let Some(entry) = parse_line(&line)
                && since.is_none_or(|s| entry.timestamp.as_str() >= s)
            {
                out.push(entry);
            }
        }
    }
    out
}

/// Aceita o formato JSON atual e o formato antigo separado por tabulação.
pub fn parse_line(line: &str) -> Option<LogEntry> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    if line.starts_with('{') {
        return serde_json::from_str(line).ok();
    }
    let mut parts = line.splitn(3, '\t');
    let stamp = parts.next()?;
    let action = parts.next().unwrap_or("").to_owned();
    let result = parts.next().unwrap_or("").to_owned();
    let timestamp = stamp
        .parse::<u64>()
        .ok()
        .and_then(|secs| {
            chrono::DateTime::from_timestamp(secs as i64, 0)
                .map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        })
        .unwrap_or_else(|| stamp.to_owned());
    Some(LogEntry {
        timestamp,
        user: String::new(),
        hostname: String::new(),
        action,
        args: String::new(),
        result,
        exit_code: 0,
        duration_ms: 0,
    })
}

/// Entradas cuja data ISO começa com o dia local informado (`YYYY-MM-DD`).
pub fn entries_on_day(day: &str) -> Vec<LogEntry> {
    read_entries(None)
        .into_iter()
        .filter(|e| e.timestamp.starts_with(day))
        .collect()
}

pub fn today_stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// Mede a duração de uma ação e grava o resultado.
pub fn record<T>(
    action: &str,
    args: &str,
    started: Instant,
    result: &Result<T, String>,
    summarize: impl FnOnce(&T) -> String,
) {
    let (text, code) = match result {
        Ok(value) => (summarize(value), 0),
        Err(e) => (e.clone(), 1),
    };
    append(&LogEntry::new(
        action,
        args,
        text.lines().next().unwrap_or("done"),
        code,
        started.elapsed(),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_keeps_five_generations() {
        let dir = std::env::temp_dir().join(format!("brs-log-rot-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("system-tools.log");
        fs::write(&path, vec![b'x'; 64]).unwrap();
        rotate_if_needed_with(&path, 32, 5).unwrap();
        assert!(!path.exists() || fs::metadata(&path).unwrap().len() == 0);
        assert!(rotated_path(&path, 1).exists());
        fs::write(&path, vec![b'y'; 64]).unwrap();
        rotate_if_needed_with(&path, 32, 5).unwrap();
        assert!(rotated_path(&path, 2).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_json_and_legacy_lines() {
        let json = r#"{"timestamp":"2026-12-31T10:00:00-03:00","user":"loja","hostname":"PDV01","action":"health","args":"","result":"ok","exit_code":0,"duration_ms":12}"#;
        let entry = parse_line(json).unwrap();
        assert_eq!(entry.action, "health");
        assert_eq!(entry.hostname, "PDV01");
        let legacy = parse_line("1700000000\tFlush DNS\tok: done").unwrap();
        assert_eq!(legacy.action, "Flush DNS");
        assert!(legacy.timestamp.starts_with("2023-") || legacy.timestamp.contains('T'));
    }

    #[test]
    fn since_filters_older_entries() {
        let dir = std::env::temp_dir().join(format!("brs-log-since-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("system-tools.log");
        let older = LogEntry {
            timestamp: "2026-12-30T08:00:00-03:00".into(),
            user: "a".into(),
            hostname: "h".into(),
            action: "old".into(),
            args: String::new(),
            result: "ok".into(),
            exit_code: 0,
            duration_ms: 1,
        };
        let newer = LogEntry {
            timestamp: "2026-12-31T08:00:00-03:00".into(),
            action: "new".into(),
            ..older.clone()
        };
        append_to(&path, &older);
        append_to(&path, &newer);
        let got = read_entries_from(&path, Some("2026-12-31"));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].action, "new");
        let _ = fs::remove_dir_all(&dir);
    }
}
