use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use crate::client::local_ai_http::{discover_local_ai_catalog, LocalAiModelEntry};

const POLL_INTERVAL: Duration = Duration::from_secs(6);
const CONTEXT_WINDOW_TOKENS: f64 = 200_000.0;
const TAIL_BYTES: u64 = 32 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LiveTelemetrySnapshot {
    pub(crate) probed: bool,
    pub(crate) ai_online: bool,
    pub(crate) ai_server_up_no_model: bool,
    pub(crate) ai_label: String,
    pub(crate) ai_model: String,
    pub(crate) ai_recommended_model: String,
    pub(crate) system_ram_gb: Option<u32>,
    pub(crate) ai_base_url: String,
    pub(crate) ai_models: Vec<LocalAiModelEntry>,
    pub(crate) ai_probe_summary: Vec<String>,
    pub(crate) ai_probe_diagnostics: Vec<String>,
    pub(crate) context_pct: Option<u8>,
    pub(crate) total_cost_usd: Option<f64>,
    pub(crate) active_sessions: usize,
}

pub(crate) fn short_model_name(model: &str) -> String {
    let trimmed = model.trim();
    let no_latest = trimmed.strip_suffix(":latest").unwrap_or(trimmed);
    let mut out = String::new();
    for ch in no_latest.chars() {
        if out.chars().count() >= 18 {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

impl LiveTelemetrySnapshot {
    pub(crate) fn ai_source_badge(&self) -> String {
        let base = if self.ai_label.is_empty() {
            "IA local"
        } else {
            self.ai_label.as_str()
        };
        if self.ai_model.is_empty() {
            base.to_string()
        } else {
            format!("{base} / {}", short_model_name(&self.ai_model))
        }
    }

    pub(crate) fn top_bar_ai_pill(&self) -> (String, bool) {
        if self.ai_online {
            let label = if self.ai_label.is_empty() {
                "local"
            } else {
                &self.ai_label
            };
            if self.ai_model.is_empty() {
                (format!(" • {label} "), true)
            } else {
                (
                    format!(" • {label} / {} ", short_model_name(&self.ai_model)),
                    true,
                )
            }
        } else if self.ai_server_up_no_model {
            (" ! Sin modelos ".to_string(), false)
        } else if !self.ai_models.is_empty() {
            (format!(" o {} en disco ", self.ai_models.len()), false)
        } else {
            (" o Elegir modelo ".to_string(), false)
        }
    }

    pub(crate) fn top_bar_tokens_pill(&self) -> Option<String> {
        match (self.context_pct, self.total_cost_usd) {
            (Some(pct), Some(cost)) if cost >= 0.005 => Some(format!(" ctx {pct}% · ${cost:.2} ")),
            (Some(pct), _) => Some(format!(" ctx {pct}% ")),
            _ => None,
        }
    }
}

pub(crate) struct LiveTelemetryPoller {
    latest: Arc<Mutex<LiveTelemetrySnapshot>>,
    stop: Arc<AtomicBool>,
    force_refresh: Arc<AtomicBool>,
}

impl LiveTelemetryPoller {
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn spawn() -> Self {
        Self::spawn_inner(None)
    }

    pub(in crate::client) fn spawn_with_wakeup(
        event_tx: tokio::sync::mpsc::Sender<crate::client::events::ClientLoopEvent>,
    ) -> Self {
        Self::spawn_inner(Some(event_tx))
    }

    fn spawn_inner(
        event_tx: Option<tokio::sync::mpsc::Sender<crate::client::events::ClientLoopEvent>>,
    ) -> Self {
        let latest = Arc::new(Mutex::new(LiveTelemetrySnapshot::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let force_refresh = Arc::new(AtomicBool::new(false));
        let latest_bg = Arc::clone(&latest);
        let stop_bg = Arc::clone(&stop);
        let refresh_bg = Arc::clone(&force_refresh);

        let _ = std::thread::Builder::new()
            .name("velm-live-telemetry".into())
            .spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    refresh_bg.store(false, Ordering::Relaxed);
                    let snapshot = probe_once();
                    if let Ok(mut guard) = latest_bg.lock() {
                        *guard = snapshot;
                    }
                    if let Some(tx) = event_tx.as_ref() {
                        let _ = tx.try_send(crate::client::events::ClientLoopEvent::TelemetryReady);
                    }
                    let mut slept = Duration::ZERO;
                    while slept < POLL_INTERVAL
                        && !stop_bg.load(Ordering::Relaxed)
                        && !refresh_bg.load(Ordering::Relaxed)
                    {
                        std::thread::sleep(Duration::from_millis(120));
                        slept += Duration::from_millis(120);
                    }
                }
            });

        Self {
            latest,
            stop,
            force_refresh,
        }
    }

    pub(crate) fn refresh_now(&self) {
        self.force_refresh.store(true, Ordering::Relaxed);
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
    let catalog = discover_local_ai_catalog();
    let (ai_online, ai_server_up_no_model, ai_label, ai_model, ai_base_url) =
        if let Some(ep) = catalog.active {
            (true, false, ep.label, ep.model, ep.base_url)
        } else if let Some((label, base_url)) = catalog.server_without_models {
            (false, true, label, String::new(), base_url)
        } else {
            (false, false, String::new(), String::new(), String::new())
        };
    let (context_pct, total_cost_usd, active_sessions) = scan_recent_claude_usage();
    let ai_recommended_model = catalog.recommended_model.unwrap_or_default();
    let system_ram_gb = catalog.system_ram_gb;
    LiveTelemetrySnapshot {
        probed: true,
        ai_online,
        ai_server_up_no_model,
        ai_label,
        ai_model,
        ai_recommended_model,
        system_ram_gb,
        ai_base_url,
        ai_models: catalog.models,
        ai_probe_summary: catalog.probed_summary,
        ai_probe_diagnostics: catalog.probe_diagnostics,
        context_pct,
        total_cost_usd,
        active_sessions,
    }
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
            (" o Elegir modelo ".to_string(), false)
        );
        assert_eq!(offline.top_bar_tokens_pill(), None);

        let online = LiveTelemetrySnapshot {
            probed: true,
            ai_online: true,
            ai_label: "Ollama".into(),
            context_pct: Some(64),
            total_cost_usd: Some(0.42),
            active_sessions: 2,
            ..Default::default()
        };
        assert_eq!(online.top_bar_ai_pill(), (" • Ollama ".to_string(), true));
        assert_eq!(
            online.top_bar_tokens_pill().as_deref(),
            Some(" ctx 64% · $0.42 ")
        );

        let with_model = LiveTelemetrySnapshot {
            ai_model: "qwen2.5-coder:latest".into(),
            ..online
        };
        assert_eq!(
            with_model.top_bar_ai_pill(),
            (" • Ollama / qwen2.5-coder ".to_string(), true)
        );

        let no_model = LiveTelemetrySnapshot {
            probed: true,
            ai_server_up_no_model: true,
            ai_label: "Ollama".into(),
            ..Default::default()
        };
        assert_eq!(
            no_model.top_bar_ai_pill(),
            (" ! Sin modelos ".to_string(), false)
        );
    }
}
