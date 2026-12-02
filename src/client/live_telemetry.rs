use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const POLL_INTERVAL: Duration = Duration::from_secs(6);
const LOOPBACK_TIMEOUT: Duration = Duration::from_millis(120);
const CONTEXT_WINDOW_TOKENS: f64 = 200_000.0;
const TAIL_BYTES: u64 = 32 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LiveTelemetrySnapshot {
    pub(crate) probed: bool,
    pub(crate) ai_online: bool,
    pub(crate) ai_label: String,
    pub(crate) context_pct: Option<u8>,
    pub(crate) total_cost_usd: Option<f64>,
    pub(crate) active_sessions: usize,
}

impl LiveTelemetrySnapshot {
    pub(crate) fn top_bar_ai_pill(&self) -> (String, bool) {
        if self.ai_online {
            let label = if self.ai_label.is_empty() {
                "local"
            } else {
                &self.ai_label
            };
            (format!(" ● IA: {label} "), true)
        } else {
            (" ○ IA: off ".to_string(), false)
        }
    }

    pub(crate) fn top_bar_tokens_pill(&self) -> String {
        match (self.context_pct, self.total_cost_usd) {
            (Some(pct), Some(cost)) if cost >= 0.005 => format!(" ◈ {pct}% · ${cost:.2} "),
            (Some(pct), _) => format!(" ◈ ctx {pct}% "),
            _ => " ◈ tokens ".to_string(),
        }
    }

    pub(crate) fn sidebar_tokens_line(&self) -> String {
        match (self.context_pct, self.total_cost_usd) {
            (Some(pct), Some(cost)) if cost >= 0.005 => {
                format!(" ◈ ctx {pct}% · ${cost:.2}")
            }
            (Some(pct), _) => format!(" ◈ ctx {pct}%"),
            _ => " ◈ tokens · en vivo".to_string(),
        }
    }
}

pub(crate) struct LiveTelemetryPoller {
    latest: Arc<Mutex<LiveTelemetrySnapshot>>,
    stop: Arc<AtomicBool>,
}

impl LiveTelemetryPoller {
    pub(crate) fn spawn() -> Self {
        let latest = Arc::new(Mutex::new(LiveTelemetrySnapshot::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let latest_bg = Arc::clone(&latest);
        let stop_bg = Arc::clone(&stop);

        let _ = std::thread::Builder::new()
            .name("velm-live-telemetry".into())
            .spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    let snapshot = probe_once();
                    if let Ok(mut guard) = latest_bg.lock() {
                        *guard = snapshot;
                    }
                    let mut slept = Duration::ZERO;
                    while slept < POLL_INTERVAL && !stop_bg.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(250));
                        slept += Duration::from_millis(250);
                    }
                }
            });

        Self { latest, stop }
    }

    pub(crate) fn try_snapshot(&self) -> Option<LiveTelemetrySnapshot> {
        self.latest.try_lock().ok().map(|guard| guard.clone())
    }
}

impl Drop for LiveTelemetryPoller {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub(crate) fn probe_once() -> LiveTelemetrySnapshot {
    let (ai_online, ai_label) = probe_local_ai_loopback();
    let (context_pct, total_cost_usd, active_sessions) = scan_recent_claude_usage();
    LiveTelemetrySnapshot {
        probed: true,
        ai_online,
        ai_label,
        context_pct,
        total_cost_usd,
        active_sessions,
    }
}

fn probe_local_ai_loopback() -> (bool, String) {
    let ollama: SocketAddr = ([127, 0, 0, 1], 11434).into();
    if TcpStream::connect_timeout(&ollama, LOOPBACK_TIMEOUT).is_ok() {
        return (true, "Ollama".to_string());
    }
    let lmstudio: SocketAddr = ([127, 0, 0, 1], 1234).into();
    if TcpStream::connect_timeout(&lmstudio, LOOPBACK_TIMEOUT).is_ok() {
        return (true, "LM Studio".to_string());
    }
    let llamacpp: SocketAddr = ([127, 0, 0, 1], 8080).into();
    if TcpStream::connect_timeout(&llamacpp, LOOPBACK_TIMEOUT).is_ok() {
        return (true, "llama.cpp".to_string());
    }
    (false, String::new())
}

fn claude_projects_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)?;
    let dir = home.join(".claude").join("projects");
    dir.is_dir().then_some(dir)
}

fn scan_recent_claude_usage() -> (Option<u8>, Option<f64>, usize) {
    let Some(root) = claude_projects_dir() else {
        return (None, None, 0);
    };

    let mut files: Vec<(SystemTime, PathBuf)> = Vec::new();
    let Ok(project_dirs) = fs::read_dir(root) else {
        return (None, None, 0);
    };

    for entry in project_dirs.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Ok(children) = fs::read_dir(path) else {
            continue;
        };
        for child in children.flatten() {
            let p = child.path();
            if p.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                continue;
            }
            let modified = child
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            files.push((modified, p));
        }
    }

    files.sort_by_key(|b| std::cmp::Reverse(b.0));
    let recent_cutoff = SystemTime::now()
        .checked_sub(Duration::from_secs(60 * 60 * 24))
        .unwrap_or(SystemTime::UNIX_EPOCH);

    let mut max_ctx_pct: Option<u8> = None;
    let mut total_cost = 0.0_f64;
    let mut counted_sessions = 0_usize;

    for (modified, path) in files.into_iter().take(8) {
        if modified < recent_cutoff {
            continue;
        }
        if let Some((pct, cost)) = parse_jsonl_tail_usage(&path) {
            counted_sessions += 1;
            max_ctx_pct = Some(max_ctx_pct.map_or(pct, |prev| prev.max(pct)));
            total_cost += cost;
        }
    }

    let cost_opt = (counted_sessions > 0).then_some(total_cost);
    (max_ctx_pct, cost_opt, counted_sessions)
}

fn parse_jsonl_tail_usage(path: &PathBuf) -> Option<(u8, f64)> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len == 0 {
        return None;
    }
    let start = len.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut raw = String::new();
    file.read_to_string(&mut raw).ok()?;

    let mut last_ctx_tokens: u64 = 0;
    let mut sum_input: u64 = 0;
    let mut sum_output: u64 = 0;
    let mut found_usage = false;

    for line in raw.lines() {
        if !line.contains("\"usage\"") {
            continue;
        }
        let Ok(val) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let usage = val
            .get("message")
            .and_then(|m| m.get("usage"))
            .or_else(|| val.get("usage"));
        let Some(usage) = usage else {
            continue;
        };
        let input = usage
            .get("input_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let cache_read = usage
            .get("cache_read_input_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let cache_create = usage
            .get("cache_creation_input_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let output = usage
            .get("output_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);

        let ctx_total = input + cache_read + cache_create;
        if ctx_total > 0 || output > 0 {
            found_usage = true;
            last_ctx_tokens = ctx_total;
            sum_input += input + cache_create;
            sum_output += output;
        }
    }

    if !found_usage {
        return None;
    }

    let pct = ((last_ctx_tokens as f64 / CONTEXT_WINDOW_TOKENS) * 100.0)
        .round()
        .clamp(0.0, 100.0) as u8;
    let approx_cost =
        (sum_input as f64 / 1_000_000.0) * 3.0 + (sum_output as f64 / 1_000_000.0) * 15.0;
    Some((pct, approx_cost))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_formatting_handles_online_and_offline_states() {
        let offline = LiveTelemetrySnapshot::default();
        assert_eq!(
            offline.top_bar_ai_pill(),
            (" ○ IA: off ".to_string(), false)
        );
        assert_eq!(offline.top_bar_tokens_pill(), " ◈ tokens ");

        let online = LiveTelemetrySnapshot {
            probed: true,
            ai_online: true,
            ai_label: "Ollama".into(),
            context_pct: Some(64),
            total_cost_usd: Some(0.42),
            active_sessions: 2,
        };
        assert_eq!(
            online.top_bar_ai_pill(),
            (" ● IA: Ollama ".to_string(), true)
        );
        assert_eq!(online.top_bar_tokens_pill(), " ◈ 64% · $0.42 ");
    }
}
