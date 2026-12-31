//! Teste de rede somente leitura: ping, DNS e hosts extras.

use std::net::{SocketAddr, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Resultado de um ping.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PingResult {
    pub target: String,
    /// Rótulo (`gateway`, `DNS da rede`) quando o alvo é da rede local.
    #[serde(default)]
    pub role: String,
    pub ok: bool,
    pub latency_ms: Option<f32>,
    pub detail: String,
}

/// Resultado da resolução DNS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsResult {
    pub name: String,
    pub ok: bool,
    pub addresses: Vec<String>,
    pub detail: String,
}

/// Relatório do teste.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NetTestReport {
    pub gateway: Option<String>,
    pub dns_servers: Vec<String>,
    pub pings: Vec<PingResult>,
    pub dns: Vec<DnsResult>,
}

/// Extrai a latência de uma linha do `ping.exe` em inglês ou português.
pub fn parse_ping_latency(output: &str) -> Option<f32> {
    for line in output.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(ms) = latency_from_line(&lower) {
            return Some(ms);
        }
    }
    None
}

fn latency_from_line(line: &str) -> Option<f32> {
    for key in ["time=", "tempo=", "time<", "tempo<"] {
        if let Some(at) = line.find(key) {
            let rest = &line[at + key.len()..];
            let num: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if key.ends_with('<') {
                return Some(0.5);
            }
            if let Ok(v) = num.parse::<f32>() {
                return Some(v);
            }
        }
    }
    None
}

/// Indica se a saída do ping descreve resposta bem-sucedida.
pub fn ping_succeeded(output: &str) -> bool {
    let lower = output.to_ascii_lowercase();
    (lower.contains("ttl=") || lower.contains("ttl ="))
        && !lower.contains("timed out")
        && !lower.contains("esgotado")
        && !lower.contains("could not find host")
        && !lower.contains("não foi possível")
}

pub fn ping_host(target: &str) -> PingResult {
    let started = std::time::Instant::now();
    match crate::sys_tools::run_system(
        "ping",
        &["-n", "2", "-w", "2000", target],
        Duration::from_secs(8),
    ) {
        Ok((out, err)) => {
            let text = if out.is_empty() { err } else { out };
            let ok = ping_succeeded(&text);
            PingResult {
                target: target.to_owned(),
                role: String::new(),
                ok,
                latency_ms: parse_ping_latency(&text),
                detail: text
                    .lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("")
                    .to_owned(),
            }
        }
        Err(e) => PingResult {
            target: target.to_owned(),
            role: String::new(),
            ok: false,
            latency_ms: None,
            detail: format!("{e} ({:?})", started.elapsed()),
        },
    }
}

pub fn resolve_name(name: &str) -> DnsResult {
    let query = if name.contains(':') {
        name.to_owned()
    } else {
        format!("{name}:0")
    };
    match query.to_socket_addrs() {
        Ok(iter) => {
            let addresses: Vec<String> = iter.map(|a: SocketAddr| a.ip().to_string()).collect();
            DnsResult {
                name: name.to_owned(),
                ok: !addresses.is_empty(),
                addresses,
                detail: String::new(),
            }
        }
        Err(e) => DnsResult {
            name: name.to_owned(),
            ok: false,
            addresses: Vec::new(),
            detail: e.to_string(),
        },
    }
}

/// Hosts extras gravados pelo técnico (um por linha).
pub fn extra_hosts_path() -> std::path::PathBuf {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    local.join("BRSWTM").join("net-test-hosts.txt")
}

pub fn load_extra_hosts() -> Vec<String> {
    std::fs::read_to_string(extra_hosts_path())
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(ToOwned::to_owned)
        .collect()
}

pub fn save_extra_hosts(hosts: &[String]) -> Result<(), String> {
    let path = extra_hosts_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, hosts.join("\n")).map_err(|e| e.to_string())
}

pub fn default_gateway_and_dns() -> (Option<String>, Vec<String>) {
    let (gateways, dns) = local_gateways_and_dns();
    (gateways.into_iter().next(), dns)
}

/// Gateways e DNS da rede local. Win32 primeiro; `ipconfig` só se vier vazio.
pub fn local_gateways_and_dns() -> (Vec<String>, Vec<String>) {
    let (mut gateways, mut dns) = wtm_sys::net_info::gateways_and_dns();
    if gateways.is_empty() && dns.is_empty() {
        let (gateway, parsed) = ipconfig_gateway_and_dns();
        if let Some(g) = gateway {
            gateways.push(g);
        }
        dns = parsed;
    }
    (gateways, dns)
}

fn ipconfig_gateway_and_dns() -> (Option<String>, Vec<String>) {
    let mut gateway = None;
    let mut dns = Vec::new();
    if let Ok((out, _)) =
        crate::sys_tools::run_system("ipconfig", &["/all"], Duration::from_secs(10))
    {
        for line in out.lines() {
            let trimmed = line.trim();
            let lower = trimmed.to_ascii_lowercase();
            if (lower.contains("default gateway")
                || lower.contains("gateway padrão")
                || lower.contains("gateway padrao"))
                && let Some(ip) = first_ipv4(trimmed)
            {
                gateway = Some(ip);
            }
            if (lower.contains("dns servers") || lower.contains("servidores dns"))
                && let Some(ip) = first_ipv4(trimmed)
            {
                dns.push(ip);
            } else if !dns.is_empty()
                && first_ipv4(trimmed).is_some()
                && trimmed.chars().next().is_some_and(|c| c.is_ascii_digit())
            {
                dns.push(first_ipv4(trimmed).unwrap());
            }
        }
    }
    dns.sort();
    dns.dedup();
    (gateway, dns)
}

/// Alvos do ping: gateway e DNS da rede primeiro, depois os públicos.
pub fn assemble_targets(
    gateways: &[String],
    dns_servers: &[String],
    extra: &[String],
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut push = |role: &str, host: &str| {
        let host = host.trim();
        if host.is_empty() {
            return;
        }
        if seen.insert(host.to_ascii_lowercase()) {
            out.push((role.to_owned(), host.to_owned()));
        }
    };
    for gateway in gateways {
        push("gateway", gateway);
    }
    for server in dns_servers {
        push("DNS da rede", server);
    }
    push("", "8.8.8.8");
    push("", "1.1.1.1");
    for host in extra {
        push("", host);
    }
    out
}

fn first_ipv4(text: &str) -> Option<String> {
    for part in text.split(|c: char| !c.is_ascii_digit() && c != '.') {
        let bits: Vec<_> = part.split('.').collect();
        if bits.len() == 4 && bits.iter().all(|b| b.parse::<u8>().is_ok()) {
            return Some(part.to_owned());
        }
    }
    None
}

/// Executa o teste. `extra` soma-se à lista gravada.
pub fn run(extra: &[String]) -> NetTestReport {
    let (gateways, dns_servers) = local_gateways_and_dns();
    let gateway = gateways.first().cloned();
    let mut extras = load_extra_hosts();
    extras.extend(extra.iter().cloned());
    let targets = assemble_targets(&gateways, &dns_servers, &extras);

    let pings = targets
        .iter()
        .map(|(role, target)| {
            let mut ping = ping_host(target);
            ping.role = role.clone();
            ping
        })
        .collect();
    let mut names = vec!["www.msftconnecttest.com".into(), "dns.google".into()];
    names.extend(
        extra
            .iter()
            .filter(|h| h.parse::<std::net::IpAddr>().is_err())
            .cloned(),
    );
    names.sort();
    names.dedup();
    let dns = names.iter().map(|n| resolve_name(n)).collect();
    NetTestReport {
        gateway,
        dns_servers,
        pings,
        dns,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_english_and_portuguese_ping() {
        let en = "Reply from 8.8.8.8: bytes=32 time=12ms TTL=117";
        assert_eq!(parse_ping_latency(en), Some(12.0));
        assert!(ping_succeeded(en));
        let pt = "Resposta de 1.1.1.1: bytes=32 tempo=4ms TTL=58";
        assert_eq!(parse_ping_latency(pt), Some(4.0));
        let fast = "Reply from 127.0.0.1: bytes=32 time<1ms TTL=128";
        assert_eq!(parse_ping_latency(fast), Some(0.5));
        let fail = "Request timed out.";
        assert_eq!(parse_ping_latency(fail), None);
        assert!(!ping_succeeded(fail));
    }

    #[test]
    fn finds_ipv4_in_ipconfig_lines() {
        assert_eq!(
            first_ipv4("   Default Gateway . . . . . . . . . : 192.168.0.1"),
            Some("192.168.0.1".into())
        );
        assert_eq!(first_ipv4("sem endereço"), None);
    }

    #[test]
    fn local_targets_come_first_and_keep_their_labels() {
        let targets = assemble_targets(
            &["192.168.0.1".into()],
            &["192.168.0.1".into(), "8.8.8.8".into(), "1.1.1.1".into()],
            &["tef.loja".into()],
        );
        assert_eq!(
            targets,
            vec![
                ("gateway".into(), "192.168.0.1".into()),
                ("DNS da rede".into(), "8.8.8.8".into()),
                ("DNS da rede".into(), "1.1.1.1".into()),
                ("".into(), "tef.loja".into()),
            ]
        );
    }
}
