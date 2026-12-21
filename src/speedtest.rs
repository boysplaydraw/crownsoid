//! Boosteroid server latency (MS) / jitter tester.
//! Uses only std TCP connect timing against validated *.boosteroid.com hosts.
//! Never sends Boosteroid account tokens, cookies, or auth headers to probe hosts.
use crate::account::{self, Session};
use json::JsonValue;
use std::{
    net::{TcpStream, ToSocketAddrs},
    sync::mpsc::{channel, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

const DEFAULT_HOST: &str = "cloud.boosteroid.com";
const DEFAULT_PORT: u16 = 443;
const PROBE_SAMPLES: usize = 3;
const CONNECT_TIMEOUT: Duration = Duration::from_millis(2500);
const MAX_GATEWAYS: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GatewayEntry {
    pub label: String,
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Debug)]
pub struct ServerResult {
    pub label: String,
    pub host: String,
    pub avg_ms: u32,
    pub min_ms: u32,
    pub jitter_ms: u32,
}

#[derive(Clone, Debug)]
pub struct SpeedReport {
    pub servers: Vec<ServerResult>,
    pub best: Option<ServerResult>,
    pub quality: &'static str,
    pub recommended: &'static str,
}

#[derive(Clone, Debug, Default)]
pub enum SpeedState {
    #[default]
    Idle,
    Running,
    Done(SpeedReport),
    Error(String),
}

pub struct SpeedTester {
    pub state: SpeedState,
    rx: Option<Receiver<Result<SpeedReport, String>>>,
}

impl Default for SpeedTester {
    fn default() -> Self {
        Self {
            state: SpeedState::Idle,
            rx: None,
        }
    }
}

pub fn is_boosteroid_host(raw: &str) -> bool {
    let h = raw.trim().to_ascii_lowercase();
    if h.is_empty() || h.len() > 253 || !h.ends_with(".boosteroid.com") {
        return false;
    }
    if h.starts_with('.') || h.contains("..") {
        return false;
    }
    h.split('.').all(|part| {
        !part.is_empty()
            && !part.starts_with('-')
            && !part.ends_with('-')
            && part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

fn extract_host_port(raw: &str) -> Option<(String, u16)> {
    let mut s = raw.trim();
    for prefix in ["https://", "http://", "wss://", "ws://"] {
        if let Some(rest) = s
            .get(..prefix.len())
            .filter(|p| p.eq_ignore_ascii_case(prefix))
            .and_then(|_| s.get(prefix.len()..))
        {
            s = rest;
            break;
        }
    }
    let authority = s.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().ok().filter(|&n| n > 0)?),
        None => (authority, DEFAULT_PORT),
    };
    let host = host.to_ascii_lowercase();
    is_boosteroid_host(&host).then_some((host, port))
}

fn label_for(entry: &JsonValue, host: &str) -> String {
    for key in ["name", "location", "city", "region", "country"] {
        if let Some(val) = entry[key].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            return val.chars().take(36).collect();
        }
    }
    host.strip_suffix(".boosteroid.com")
        .unwrap_or(host)
        .to_owned()
}

pub fn parse_gateways(raw: &str) -> Vec<GatewayEntry> {
    let Ok(root) = json::parse(raw) else {
        return vec![];
    };
    let mut out = vec![];
    fn walk(val: &JsonValue, out: &mut Vec<GatewayEntry>, depth: u8) {
        if depth == 0 || out.len() >= MAX_GATEWAYS {
            return;
        }
        if val.is_array() {
            for item in val.members() {
                walk(item, out, depth - 1);
            }
            return;
        }
        if let Some(s) = val.as_str() {
            if let Some((host, port)) = extract_host_port(s) {
                if !out.iter().any(|g| g.host == host && g.port == port) {
                    let label = label_for(&JsonValue::Null, &host);
                    out.push(GatewayEntry { label, host, port });
                }
            }
            return;
        }
        if val.is_object() {
            for key in ["url", "address", "host", "hostname", "domain", "gateway", "gw"] {
                if let Some(s) = val[key].as_str() {
                    if let Some((host, port)) = extract_host_port(s) {
                        if !out.iter().any(|g| g.host == host && g.port == port) {
                            let label = label_for(val, &host);
                            out.push(GatewayEntry { label, host, port });
                        }
                        break;
                    }
                }
            }
            for key in ["data", "gateways", "items", "results", "gateway", "gw"] {
                let child = &val[key];
                if child.is_array() || child.is_object() {
                    walk(child, out, depth - 1);
                }
            }
        }
    }
    walk(&root, &mut out, 6);
    out
}

pub fn quality_for_ms(avg_ms: u32) -> (&'static str, &'static str) {
    if avg_ms < 30 {
        ("Mükemmel", "1080p/4K 60-120 FPS")
    } else if avg_ms <= 60 {
        ("İyi", "1080p 60 FPS")
    } else if avg_ms <= 100 {
        ("Orta", "720p/1080p 30-60 FPS")
    } else {
        ("Yüksek gecikme", "720p 30 FPS / düşük bitrate")
    }
}

pub fn compute_stats(samples_ms: &[u32]) -> Option<(u32, u32, u32)> {
    if samples_ms.is_empty() {
        return None;
    }
    let min_ms = *samples_ms.iter().min()?;
    let max_ms = *samples_ms.iter().max()?;
    let sum: u64 = samples_ms.iter().map(|&v| u64::from(v)).sum();
    let avg_ms = (sum / samples_ms.len() as u64) as u32;
    let jitter_ms = max_ms.saturating_sub(min_ms);
    Some((avg_ms, min_ms, jitter_ms))
}

fn probe_gateway(entry: &GatewayEntry) -> Option<ServerResult> {
    let addr = (entry.host.as_str(), entry.port)
        .to_socket_addrs()
        .ok()?
        .next()?;
    let mut samples = Vec::with_capacity(PROBE_SAMPLES);
    for _ in 0..PROBE_SAMPLES {
        let start = Instant::now();
        if TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT).is_ok() {
            let ms = start.elapsed().as_millis().max(1).min(u32::MAX as u128) as u32;
            samples.push(ms);
        }
    }
    let (avg_ms, min_ms, jitter_ms) = compute_stats(&samples)?;
    Some(ServerResult {
        label: entry.label.clone(),
        host: entry.host.clone(),
        avg_ms,
        min_ms,
        jitter_ms,
    })
}

fn run_speed_test(session: Option<Session>) -> Result<SpeedReport, String> {
    let mut gateways = if let Some(s) = session.as_ref() {
        account::fetch_gateways_raw(Some(s))
            .map(|raw| parse_gateways(&raw))
            .unwrap_or_default()
    } else {
        vec![]
    };
    if gateways.is_empty() {
        gateways.push(GatewayEntry {
            label: "Boosteroid Bulut".to_owned(),
            host: DEFAULT_HOST.to_owned(),
            port: DEFAULT_PORT,
        });
    }
    let mut servers: Vec<ServerResult> = gateways.iter().filter_map(probe_gateway).collect();
    if servers.is_empty() {
        return Err("Boosteroid sunucularına ulaşılamadı.".to_owned());
    }
    servers.sort_by_key(|s| s.avg_ms);
    let best = servers.first().cloned();
    let (quality, recommended) = best
        .as_ref()
        .map(|s| quality_for_ms(s.avg_ms))
        .unwrap_or(("Bilinmiyor", "-"));
    Ok(SpeedReport {
        servers,
        best,
        quality,
        recommended,
    })
}

impl SpeedTester {
    pub fn running(&self) -> bool {
        matches!(self.state, SpeedState::Running)
    }

    pub fn start(&mut self, session: Option<Session>) {
        if self.running() {
            return;
        }
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.state = SpeedState::Running;
        thread::spawn(move || {
            let _ = tx.send(run_speed_test(session));
        });
    }

    pub fn poll(&mut self) {
        let Some(rx) = self.rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(report)) => {
                self.rx = None;
                self.state = SpeedState::Done(report);
            }
            Ok(Err(err)) => {
                self.rx = None;
                self.state = SpeedState::Error(err);
            }
            Err(TryRecvError::Disconnected) => {
                self.rx = None;
                if self.running() {
                    self.state = SpeedState::Error("Hız testi yarıda kesildi.".to_owned());
                }
            }
            Err(TryRecvError::Empty) => {}
        }
    }

    pub fn summary_line(&self) -> String {
        match &self.state {
            SpeedState::Idle => "Desteklenen Boosteroid ağ geçitlerine TCP gecikme (ms) ölçülür.".to_owned(),
            SpeedState::Running => "Boosteroid sunucuları ölçülüyor…".to_owned(),
            SpeedState::Done(report) => match &report.best {
                Some(best) => format!(
                    "En yakın: {}  •  {} ms (±{} ms)  •  {}",
                    best.label, best.avg_ms, best.jitter_ms, report.quality
                ),
                None => "Sunucu ölçümü boş döndü.".to_owned(),
            },
            SpeedState::Error(err) => err.clone(),
        }
    }

    pub fn detail_line(&self) -> String {
        match &self.state {
            SpeedState::Done(report) => {
                let mut parts = vec![format!("Önerilen: {}", report.recommended)];
                for s in report.servers.iter().skip(1).take(2) {
                    parts.push(format!("{}: {} ms", s.label, s.avg_ms));
                }
                parts.join("  •  ")
            }
            SpeedState::Running => "3 örnek × TCP 443 ölçümü yapılıyor (hesap anahtarı gönderilmez).".to_owned(),
            _ => "Hesap anahtarların hiçbir test sunucusuna gönderilmez.".to_owned(),
        }
    }

    pub fn diagnostic_summary(&self) -> Option<String> {
        if let SpeedState::Done(report) = &self.state {
            if let Some(best) = &report.best {
                return Some(format!(
                    "{} ({} ms, ±{} ms, {})",
                    best.label, best.avg_ms, best.jitter_ms, report.quality
                ));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_boosteroid_hosts_strictly() {
        assert!(is_boosteroid_host("cloud.boosteroid.com"));
        assert!(is_boosteroid_host("eu-west-1.boosteroid.com"));
        assert!(!is_boosteroid_host("boosteroid.com"));
        assert!(!is_boosteroid_host("boosteroid.com.evil.com"));
        assert!(!is_boosteroid_host("127.0.0.1"));
        assert!(!is_boosteroid_host("evil.example"));
        assert!(!is_boosteroid_host("bad..boosteroid.com"));
        assert!(!is_boosteroid_host("-bad.boosteroid.com"));
    }

    #[test]
    fn parses_valid_gateways_and_rejects_foreign_hosts() {
        let raw = r#"{"data":{"gateways":[
            {"name":"Frankfurt","url":"wss://fra-1.boosteroid.com:443/ws"},
            {"city":"Paris","host":"par-2.boosteroid.com"},
            {"name":"Local","url":"https://127.0.0.1:443"},
            {"name":"Evil","host":"boosteroid.com.evil.org"},
            {"name":"Dup","url":"https://fra-1.boosteroid.com"}
        ]}}"#;
        let list = parse_gateways(raw);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].label, "Frankfurt");
        assert_eq!(list[0].host, "fra-1.boosteroid.com");
        assert_eq!(list[0].port, 443);
        assert_eq!(list[1].label, "Paris");
        assert_eq!(list[1].host, "par-2.boosteroid.com");
    }

    #[test]
    fn computes_latency_stats_and_quality() {
        assert_eq!(compute_stats(&[]), None);
        assert_eq!(compute_stats(&[20, 24, 28]), Some((24, 20, 8)));
        assert_eq!(quality_for_ms(18).0, "Mükemmel");
        assert_eq!(quality_for_ms(45).0, "İyi");
        assert_eq!(quality_for_ms(80).0, "Orta");
        assert_eq!(quality_for_ms(140).0, "Yüksek gecikme");
    }
}
