use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const PROBE_CONNECT_TIMEOUT: Duration = Duration::from_millis(750);
const PROBE_READ_TIMEOUT: Duration = Duration::from_millis(2500);
const COMPLETE_CONNECT_TIMEOUT: Duration = Duration::from_millis(900);
const COMPLETE_READ_TIMEOUT: Duration = Duration::from_secs(15);
const STREAM_READ_POLL_TIMEOUT: Duration = Duration::from_millis(250);
const STREAM_TOTAL_TIMEOUT: Duration = Duration::from_secs(90);
const OLLAMA_CLI_TIMEOUT: Duration = Duration::from_millis(1200);
const LMSTUDIO_CLI_TIMEOUT: Duration = Duration::from_millis(1500);
const MAX_HTTP_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_STREAM_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LocalAiEndpoint {
    pub label: String,
    pub base_url: String,
    pub addr: SocketAddr,
    pub model: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LocalAiModelEntry {
    pub model: String,
    pub server_label: String,
    pub server_key: String,
    pub base_url: String,
    pub running: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LocalAiCatalog {
    pub models: Vec<LocalAiModelEntry>,
    pub active: Option<LocalAiEndpoint>,
    pub recommended_model: Option<String>,
    pub system_ram_gb: Option<u32>,
    pub ollama_http_online: bool,
    pub lmstudio_http_online: bool,
    pub server_without_models: Option<(String, String)>,
    pub probed_summary: Vec<String>,
    pub probe_diagnostics: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LocalAiProbeOutcome {
    Ready(LocalAiEndpoint),
    ServerWithoutModels { label: String, base_url: String },
    Offline,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LocalAiFileConfig {
    pub enabled: Option<bool>,
    pub server: Option<String>,
    pub url: Option<String>,
    pub model: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct ProbeCandidateSpec {
    pub label: String,
    pub base_url: String,
    pub default_port: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChatApiMessage {
    pub role: String,
    pub content: String,
}

/// Strip terminal escape sequences (CSI, OSC including OSC 52, 2-byte ESC) and
/// C0/C1 control characters from untrusted model output, model names, or server strings.
pub(crate) fn sanitize_untrusted_text(raw: &str, allow_newlines: bool) -> String {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b == 0x1b {
            i += 1;
            if i >= bytes.len() {
                break;
            }
            match bytes[i] {
                b'[' => {
                    // CSI: ESC [ params intermediates final (0x40..=0x7e)
                    i += 1;
                    while i < bytes.len() {
                        let c = bytes[i];
                        i += 1;
                        if (0x40..=0x7e).contains(&c) {
                            break;
                        }
                    }
                }
                b']' | b'P' | b'^' | b'_' | b'X' => {
                    // OSC / DCS / PM / APC / SOS terminated by BEL (0x07) or ST (ESC \)
                    i += 1;
                    while i < bytes.len() {
                        if bytes[i] == 0x07 {
                            i += 1;
                            break;
                        }
                        if bytes[i] == 0x1b && bytes.get(i + 1) == Some(&b'\\') {
                            i += 2;
                            break;
                        }
                        if bytes[i] == 0x9c {
                            i += 1;
                            break;
                        }
                        i += 1;
                    }
                }
                _ => {
                    // 2-byte escape sequence (or charset designator ESC ( X)
                    let next = bytes[i];
                    i += 1;
                    if matches!(next, b'(' | b')' | b'*' | b'+' | b'-' | b'.' | b'/')
                        && i < bytes.len()
                    {
                        i += 1;
                    }
                }
            }
            continue;
        }
        // Single-byte C1 CSI / OSC / DCS / ST
        if b == 0x9b {
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                i += 1;
                if (0x40..=0x7e).contains(&c) {
                    break;
                }
            }
            continue;
        }
        if matches!(b, 0x9d | 0x90 | 0x9e | 0x9f | 0x98) {
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                i += 1;
                if c == 0x07 || c == 0x9c {
                    break;
                }
                if c == 0x1b && bytes.get(i) == Some(&b'\\') {
                    i += 1;
                    break;
                }
            }
            continue;
        }

        let Some(ch) = raw[i..].chars().next() else {
            break;
        };
        i += ch.len_utf8();
        let code = ch as u32;
        if ch == '\r' {
            if allow_newlines {
                // Skip CR; LF handles line break.
                continue;
            }
            continue;
        }
        if ch == '\n' || ch == '\t' {
            if allow_newlines {
                out.push(ch);
            } else {
                out.push(' ');
            }
            continue;
        }
        // Filter C0 (0x00..=0x1f), DEL (0x7f), C1 (0x80..=0x9f) and bidi overrides.
        if code <= 0x1f
            || (0x7f..=0x9f).contains(&code)
            || matches!(
                code,
                0x202a..=0x202e | 0x2066..=0x2069 | 0x200e | 0x200f
            )
        {
            continue;
        }
        out.push(ch);
    }

    if allow_newlines {
        out
    } else {
        out.trim().to_string()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RecommendedLocalModel {
    pub ollama_tag: &'static str,
    pub lmstudio_slug: &'static str,
    pub size_label: &'static str,
    pub purpose: &'static str,
    pub primary: bool,
}

pub(crate) fn is_embedding_or_non_chat_model(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "embed",
        "bge-",
        "rerank",
        "nomic-embed",
        "mxbai-embed",
        "all-minilm",
        "snowflake-arctic-embed",
        "e5-",
        "whisper",
        "mmproj",
        "text-embedding",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

pub(crate) fn recommended_download_models(ram_gb: Option<u32>) -> Vec<RecommendedLocalModel> {
    match ram_gb {
        Some(r) if r <= 8 => vec![
            RecommendedLocalModel {
                ollama_tag: "qwen2.5-coder:3b",
                lmstudio_slug: "Qwen/Qwen2.5-Coder-3B-Instruct-GGUF",
                size_label: "2.0 GB",
                purpose: "codigo ligero (8 GB)",
                primary: true,
            },
            RecommendedLocalModel {
                ollama_tag: "qwen2.5-coder:1.5b",
                lmstudio_slug: "Qwen/Qwen2.5-Coder-1.5B-Instruct-GGUF",
                size_label: "1.0 GB",
                purpose: "ultra rapido en CPU",
                primary: false,
            },
            RecommendedLocalModel {
                ollama_tag: "llama3.2:3b",
                lmstudio_slug: "lmstudio-community/Llama-3.2-3B-Instruct-GGUF",
                size_label: "2.0 GB",
                purpose: "chat general ligero",
                primary: false,
            },
        ],
        Some(r) if r > 20 => vec![
            RecommendedLocalModel {
                ollama_tag: "qwen2.5-coder:14b",
                lmstudio_slug: "Qwen/Qwen2.5-Coder-14B-Instruct-GGUF",
                size_label: "9.0 GB",
                purpose: "alta precision codigo",
                primary: true,
            },
            RecommendedLocalModel {
                ollama_tag: "qwen2.5-coder:7b",
                lmstudio_slug: "Qwen/Qwen2.5-Coder-7B-Instruct-GGUF",
                size_label: "4.7 GB",
                purpose: "autocompletado muy rapido",
                primary: false,
            },
            RecommendedLocalModel {
                ollama_tag: "llama3.1:8b",
                lmstudio_slug: "lmstudio-community/Meta-Llama-3.1-8B-Instruct-GGUF",
                size_label: "4.9 GB",
                purpose: "chat general rapido",
                primary: false,
            },
        ],
        _ => vec![
            RecommendedLocalModel {
                ollama_tag: "qwen2.5-coder:7b",
                lmstudio_slug: "Qwen/Qwen2.5-Coder-7B-Instruct-GGUF",
                size_label: "4.7 GB",
                purpose: "codigo y autocompletar",
                primary: true,
            },
            RecommendedLocalModel {
                ollama_tag: "qwen2.5-coder:3b",
                lmstudio_slug: "Qwen/Qwen2.5-Coder-3B-Instruct-GGUF",
                size_label: "2.0 GB",
                purpose: "autocompletado instantaneo",
                primary: false,
            },
            RecommendedLocalModel {
                ollama_tag: "llama3.2:3b",
                lmstudio_slug: "lmstudio-community/Llama-3.2-3B-Instruct-GGUF",
                size_label: "2.0 GB",
                purpose: "chat general ligero",
                primary: false,
            },
        ],
    }
}

pub(crate) fn score_model_for_autocomplete_and_chat(
    model: &str,
    running: bool,
    ram_gb: Option<u32>,
) -> i32 {
    if is_embedding_or_non_chat_model(model) {
        return -1000;
    }
    let lower = model.to_ascii_lowercase();
    let mut score = 0i32;
    if running {
        score += 40;
    }
    if lower.contains("coder") || lower.contains("code") {
        score += 50;
    }
    if lower.contains("qwen") {
        score += 30;
    } else if lower.contains("llama") || lower.contains("deepseek") || lower.contains("gemma") {
        score += 15;
    }
    if lower.contains("instruct") || lower.contains("chat") {
        score += 10;
    }
    match ram_gb {
        Some(r) if r <= 8 => {
            if lower.contains("1.5b") || lower.contains("3b") || lower.contains("4b") {
                score += 25;
            } else if lower.contains("14b") || lower.contains("32b") || lower.contains("70b") {
                score -= 25;
            }
        }
        Some(r) if r > 20 => {
            if lower.contains("14b") || lower.contains("8b") || lower.contains("7b") {
                score += 25;
            }
        }
        _ => {
            if lower.contains("7b") || lower.contains("8b") || lower.contains("3b") {
                score += 25;
            } else if lower.contains("32b") || lower.contains("70b") {
                score -= 20;
            }
        }
    }
    score
}

pub(crate) fn pick_recommended_installed_model(
    models: &[LocalAiModelEntry],
    ram_gb: Option<u32>,
) -> Option<String> {
    models
        .iter()
        .filter(|m| !is_embedding_or_non_chat_model(&m.model))
        .max_by_key(|m| score_model_for_autocomplete_and_chat(&m.model, m.running, ram_gb))
        .map(|m| m.model.clone())
}

fn lmstudio_http_config_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        paths.push(
            PathBuf::from(home)
                .join(".lmstudio")
                .join(".internal")
                .join("http-server-config.json"),
        );
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(profile)
            .join(".lmstudio")
            .join(".internal")
            .join("http-server-config.json");
        if !paths.contains(&p) {
            paths.push(p);
        }
    }
    #[cfg(windows)]
    if let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(appdata)
            .join("LM Studio")
            .join(".internal")
            .join("http-server-config.json");
        if !paths.contains(&p) {
            paths.push(p);
        }
    }
    paths
}

fn read_lmstudio_configured_port() -> Option<u16> {
    for path in lmstudio_http_config_paths() {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        let port = json
            .get("port")
            .or_else(|| json.get("lastPort"))
            .and_then(|v| v.as_u64())
            .and_then(|p| u16::try_from(p).ok())
            .filter(|&p| p >= 1024);
        if port.is_some() {
            return port;
        }
    }
    None
}

pub(crate) fn default_candidates() -> Vec<ProbeCandidateSpec> {
    let mut specs = Vec::new();
    if let Some(port) = read_lmstudio_configured_port().filter(|&p| p != 1234) {
        specs.push(ProbeCandidateSpec {
            label: "LM Studio".to_string(),
            base_url: format!("http://127.0.0.1:{port}/v1"),
            default_port: port,
        });
    }
    if let Ok(raw_ollama) = std::env::var("OLLAMA_HOST") {
        if let Some(url) = normalize_loopback_env_url(&raw_ollama, 11434) {
            specs.push(ProbeCandidateSpec {
                label: "Ollama".to_string(),
                base_url: url,
                default_port: 11434,
            });
        }
    }
    if let Ok(raw_lms) = std::env::var("LM_STUDIO_URL") {
        if let Some(url) = normalize_loopback_env_url(&raw_lms, 1234) {
            specs.push(ProbeCandidateSpec {
                label: "LM Studio".to_string(),
                base_url: url,
                default_port: 1234,
            });
        }
    }
    if let Ok(raw_oai) = std::env::var("OPENAI_BASE_URL") {
        if let Some(url) = normalize_loopback_env_url(&raw_oai, 1234) {
            specs.push(ProbeCandidateSpec {
                label: infer_server_label(None, &url, "Local AI"),
                base_url: url,
                default_port: 1234,
            });
        }
    }
    specs.extend([
        ProbeCandidateSpec {
            label: "Ollama".to_string(),
            base_url: "http://127.0.0.1:11434/v1".to_string(),
            default_port: 11434,
        },
        ProbeCandidateSpec {
            label: "Ollama".to_string(),
            base_url: "http://[::1]:11434/v1".to_string(),
            default_port: 11434,
        },
        ProbeCandidateSpec {
            label: "LM Studio".to_string(),
            base_url: "http://127.0.0.1:1234/v1".to_string(),
            default_port: 1234,
        },
        ProbeCandidateSpec {
            label: "LM Studio".to_string(),
            base_url: "http://[::1]:1234/v1".to_string(),
            default_port: 1234,
        },
        ProbeCandidateSpec {
            label: "llama.cpp".to_string(),
            base_url: "http://127.0.0.1:8080/v1".to_string(),
            default_port: 8080,
        },
        ProbeCandidateSpec {
            label: "llama.cpp".to_string(),
            base_url: "http://[::1]:8080/v1".to_string(),
            default_port: 8080,
        },
        ProbeCandidateSpec {
            label: "llama.cpp".to_string(),
            base_url: "http://127.0.0.1:8081/v1".to_string(),
            default_port: 8081,
        },
        ProbeCandidateSpec {
            label: "Jan".to_string(),
            base_url: "http://127.0.0.1:1337/v1".to_string(),
            default_port: 1337,
        },
        ProbeCandidateSpec {
            label: "Jan".to_string(),
            base_url: "http://[::1]:1337/v1".to_string(),
            default_port: 1337,
        },
        ProbeCandidateSpec {
            label: "GPT4All".to_string(),
            base_url: "http://127.0.0.1:4891/v1".to_string(),
            default_port: 4891,
        },
        ProbeCandidateSpec {
            label: "KoboldCpp".to_string(),
            base_url: "http://127.0.0.1:5001/v1".to_string(),
            default_port: 5001,
        },
        ProbeCandidateSpec {
            label: "vLLM".to_string(),
            base_url: "http://127.0.0.1:8000/v1".to_string(),
            default_port: 8000,
        },
        ProbeCandidateSpec {
            label: "Docker Model".to_string(),
            base_url: "http://127.0.0.1:12434/engines/llama.cpp/v1".to_string(),
            default_port: 12434,
        },
    ]);
    specs
}

pub(crate) fn normalize_loopback_env_url(raw: &str, default_port: u16) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() || contains_forbidden_url_chars(trimmed) {
        return None;
    }
    let with_scheme = if trimmed.starts_with("http://") {
        trimmed.to_string()
    } else if trimmed.starts_with("https://") {
        return None;
    } else if let Some(port_only) = trimmed.strip_prefix(':') {
        format!("http://127.0.0.1:{port_only}")
    } else if let Some(rest) = trimmed.strip_prefix("0.0.0.0") {
        if rest.is_empty() {
            format!("http://127.0.0.1:{default_port}")
        } else {
            format!("http://127.0.0.1{rest}")
        }
    } else if let Some(rest) = trimmed.strip_prefix("[::]") {
        if rest.is_empty() {
            format!("http://[::1]:{default_port}")
        } else {
            format!("http://[::1]{rest}")
        }
    } else if !trimmed.contains(':') {
        format!("http://{trimmed}:{default_port}")
    } else {
        format!("http://{trimmed}")
    };
    let normalized_bind = with_scheme
        .replace("http://0.0.0.0:", "http://127.0.0.1:")
        .replace("http://[::]:", "http://[::1]:");
    resolve_loopback_http_url(&normalized_bind)
        .ok()
        .map(|(_, _, normalized)| normalized)
}

fn contains_forbidden_url_chars(s: &str) -> bool {
    s.bytes()
        .any(|b| b <= 0x20 || b == 0x7f || matches!(b, b'?' | b'#' | b'\\' | b'@'))
}

fn is_strict_loopback(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback(),
        // In Rust std, Ipv6Addr::is_loopback() is strictly ::1 (rejects ::ffff:127.0.0.1).
        IpAddr::V6(v6) => v6.is_loopback() && v6.to_ipv4_mapped().is_none(),
    }
}

fn candidate_config_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    paths.push(crate::config::config_dir().join("config.toml"));
    if let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
    {
        let home = PathBuf::from(home);
        let velm_path = home.join(".config").join("velm").join("config.toml");
        if !paths.contains(&velm_path) {
            paths.push(velm_path);
        }
        let term_path = home.join(".config").join("term").join("config.toml");
        if !paths.contains(&term_path) {
            paths.push(term_path);
        }
    }
    #[cfg(windows)]
    if let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
        let win_velm = PathBuf::from(appdata).join("velm").join("config.toml");
        if !paths.contains(&win_velm) {
            paths.push(win_velm);
        }
    }
    paths
}

pub(crate) fn read_local_ai_file_config() -> LocalAiFileConfig {
    let mut merged = LocalAiFileConfig::default();
    for path in candidate_config_paths() {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let parsed = parse_local_ai_file_config_str(&raw);
        if merged.enabled.is_none() {
            merged.enabled = parsed.enabled;
        }
        if merged.server.is_none() {
            merged.server = parsed.server;
        }
        if merged.url.is_none() {
            merged.url = parsed.url;
        }
        if merged.model.is_none() {
            merged.model = parsed.model;
        }
    }
    merged
}

pub(crate) fn parse_local_ai_file_config_str(raw: &str) -> LocalAiFileConfig {
    let stripped = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let Ok(val) = stripped.parse::<toml::Value>() else {
        return LocalAiFileConfig::default();
    };
    let Some(ai) = val.get("term").and_then(|t| t.get("ai")) else {
        return LocalAiFileConfig::default();
    };
    let enabled = ai.get("enabled").and_then(|v| v.as_bool());
    let server = ai
        .get("server")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let url = ai
        .get("url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let model = ai
        .get("model")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    LocalAiFileConfig {
        enabled,
        server,
        url,
        model,
    }
}

pub(crate) fn resolve_loopback_http_urls(
    raw_url: &str,
) -> Result<(Vec<SocketAddr>, String, String), String> {
    let trimmed = raw_url.trim().trim_end_matches('/');
    if contains_forbidden_url_chars(trimmed) {
        return Err("URL de IA local contiene caracteres no permitidos".to_string());
    }
    let after_scheme = trimmed
        .strip_prefix("http://")
        .ok_or_else(|| "solo se permite http:// loopback para IA local".to_string())?;
    let (authority, path_raw) = match after_scheme.find('/') {
        Some(idx) => (&after_scheme[..idx], &after_scheme[idx..]),
        None => (after_scheme, ""),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err("autoridad URL invalida".to_string());
    }
    let (host, port) = parse_host_port(authority)
        .ok_or_else(|| "puerto o host invalido en URL de IA local".to_string())?;
    if port == 0 {
        return Err("puerto invalido en URL de IA local".to_string());
    }

    let addrs = if host.eq_ignore_ascii_case("localhost") {
        let mut resolved: Vec<SocketAddr> = (host, port)
            .to_socket_addrs()
            .map_err(|_| "no se pudo resolver localhost".to_string())?
            .collect();
        if resolved.is_empty() || !resolved.iter().all(|a| is_strict_loopback(a.ip())) {
            return Err("localhost resolvio fuera de loopback".to_string());
        }
        // Prefer IPv4 first while keeping IPv6 loopback candidates.
        resolved.sort_by_key(|a| u8::from(!a.is_ipv4()));
        resolved.dedup();
        resolved
    } else if host.starts_with('[') && host.ends_with(']') {
        let inner = &host[1..host.len() - 1];
        let ip: Ipv6Addr = inner
            .parse()
            .map_err(|_| "direccion IPv6 invalida".to_string())?;
        if !is_strict_loopback(IpAddr::V6(ip)) {
            return Err("la IA local solo acepta direcciones loopback".to_string());
        }
        vec![SocketAddr::new(IpAddr::V6(ip), port)]
    } else {
        let ip: IpAddr = host
            .parse()
            .map_err(|_| "solo se permiten direcciones IP loopback locales".to_string())?;
        if !is_strict_loopback(ip) {
            return Err("la IA local solo acepta direcciones loopback".to_string());
        }
        vec![SocketAddr::new(ip, port)]
    };

    let base_path = if path_raw.is_empty() {
        "/v1".to_string()
    } else {
        let clean = path_raw.trim_end_matches('/');
        if clean.contains("..") {
            return Err("ruta URL no permitida".to_string());
        }
        if clean.ends_with("/v1") {
            clean.to_string()
        } else {
            format!("{clean}/v1")
        }
    };
    let normalized_url = format!("http://{authority}{base_path}");
    Ok((addrs, authority.to_string(), normalized_url))
}

pub(crate) fn resolve_loopback_http_url(
    raw_url: &str,
) -> Result<(SocketAddr, String, String), String> {
    let (addrs, authority, normalized_url) = resolve_loopback_http_urls(raw_url)?;
    let addr = addrs
        .first()
        .copied()
        .ok_or_else(|| "no se pudo resolver direccion loopback".to_string())?;
    Ok((addr, authority, normalized_url))
}

fn validate_http_path(path: &str) -> Result<(), String> {
    if !path.starts_with('/')
        || path.contains("..")
        || path.bytes().any(|b| b <= 0x20 || b == 0x7f || b == b'\\')
    {
        return Err("ruta HTTP local invalida".to_string());
    }
    Ok(())
}

fn validate_http_header_value(value: &str) -> Result<(), String> {
    if value.is_empty()
        || value
            .bytes()
            .any(|b| b < 0x20 || b == 0x7f || b == b'\r' || b == b'\n')
    {
        return Err("cabecera Host HTTP invalida".to_string());
    }
    Ok(())
}

fn parse_host_port(authority: &str) -> Option<(&str, u16)> {
    if let Some(after_open) = authority.strip_prefix('[') {
        let close = after_open.find(']')?;
        let host = &authority[..close + 2];
        let rest = &after_open[close + 1..];
        if rest.is_empty() {
            return Some((host, 80));
        }
        let port = rest.strip_prefix(':')?.parse::<u16>().ok()?;
        return Some((host, port));
    }
    match authority.split_once(':') {
        Some((host, port_str)) => {
            let port = port_str.parse::<u16>().ok()?;
            Some((host, port))
        }
        None => Some((authority, 80)),
    }
}

fn base_path_from_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    let after = trimmed.strip_prefix("http://").unwrap_or(trimmed);
    match after.find('/') {
        Some(idx) => {
            let path = after[idx..].trim_end_matches('/');
            if path.is_empty() {
                "/v1".to_string()
            } else {
                path.to_string()
            }
        }
        None => "/v1".to_string(),
    }
}

fn infer_server_label(
    configured_server: Option<&str>,
    base_url: &str,
    default_label: &str,
) -> String {
    if !default_label.is_empty() && !default_label.eq_ignore_ascii_case("Local AI") {
        return default_label.to_string();
    }
    if base_url.contains(":11434") {
        return "Ollama".to_string();
    }
    if base_url.contains(":1234") {
        return "LM Studio".to_string();
    }
    if base_url.contains(":12434") {
        return "Docker Model".to_string();
    }
    if base_url.contains(":8080") || base_url.contains(":8081") {
        return "llama.cpp".to_string();
    }
    if base_url.contains(":1337") {
        return "Jan".to_string();
    }
    if base_url.contains(":4891") {
        return "GPT4All".to_string();
    }
    if base_url.contains(":5001") {
        return "KoboldCpp".to_string();
    }
    if base_url.contains(":8000") {
        return "vLLM".to_string();
    }
    match configured_server.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("ollama") => "Ollama".to_string(),
        Some("lmstudio") => "LM Studio".to_string(),
        Some("llamacpp") => "llama.cpp".to_string(),
        Some("jan") => "Jan".to_string(),
        Some("gpt4all") => "GPT4All".to_string(),
        Some("koboldcpp") => "KoboldCpp".to_string(),
        Some("vllm") => "vLLM".to_string(),
        Some("docker") => "Docker Model".to_string(),
        Some("openai-compatible") => "Local AI".to_string(),
        _ => default_label.to_string(),
    }
}

pub(crate) fn server_key_for_label(label: &str) -> String {
    match label.to_ascii_lowercase().as_str() {
        "ollama" => "ollama".to_string(),
        "lm studio" | "lmstudio" => "lmstudio".to_string(),
        "llama.cpp" | "llamacpp" => "llamacpp".to_string(),
        "jan" => "jan".to_string(),
        "gpt4all" => "gpt4all".to_string(),
        "koboldcpp" => "koboldcpp".to_string(),
        "vllm" => "vllm".to_string(),
        "docker model" | "docker" => "docker".to_string(),
        _ => "openai-compatible".to_string(),
    }
}

fn push_unique_models(target: &mut Vec<String>, incoming: Vec<String>) {
    for raw in incoming {
        let model = sanitize_untrusted_text(&raw, false);
        if model.is_empty() {
            continue;
        }
        if !target.iter().any(|m| m.eq_ignore_ascii_case(&model)) {
            target.push(model);
        }
    }
}

pub(crate) fn discover_local_ai_catalog() -> LocalAiCatalog {
    let cfg = read_local_ai_file_config();
    let mut candidates = Vec::new();
    if let Some(url) = cfg.url.as_deref() {
        candidates.push(ProbeCandidateSpec {
            label: infer_server_label(cfg.server.as_deref(), url, "Local AI"),
            base_url: url.to_string(),
            default_port: 11434,
        });
    }
    candidates.extend(default_candidates());

    match cfg
        .server
        .as_deref()
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("lmstudio") => {
            candidates.sort_by_key(|c| u8::from(c.default_port != 1234));
        }
        Some("llamacpp") => {
            candidates.sort_by_key(|c| u8::from(c.default_port != 8080 && c.default_port != 8081));
        }
        Some("ollama") => {
            candidates.sort_by_key(|c| u8::from(c.default_port != 11434));
        }
        _ => {}
    }

    let mut catalog = discover_local_ai_catalog_with_candidates(
        &candidates,
        cfg.model.as_deref(),
        cfg.server.as_deref(),
    );

    // Ollama: live HTTP is strictly authoritative; otherwise CLI `ollama list`;
    // only fall back to blob-verified disk manifests when neither is available.
    if !catalog.ollama_http_online {
        let (source, ollama_offline) = match discover_ollama_cli_models() {
            Some(cli_models) => ("ollama list", cli_models),
            None => ("ollama disco", discover_ollama_disk_models()),
        };
        catalog
            .probe_diagnostics
            .push(format!("{source}: {} modelo(s)", ollama_offline.len()));
        for model in ollama_offline {
            let already_listed = catalog
                .models
                .iter()
                .any(|m| m.server_key == "ollama" && m.model.eq_ignore_ascii_case(&model));
            if !already_listed {
                catalog.models.push(LocalAiModelEntry {
                    model,
                    server_label: "Ollama".to_string(),
                    server_key: "ollama".to_string(),
                    base_url: "http://127.0.0.1:11434/v1".to_string(),
                    running: false,
                });
            }
        }
    }

    // LM Studio: live HTTP is strictly authoritative; otherwise CLI `lms ls --json`;
    // only fall back to disk scan (honoring downloadsFolder) when neither is available.
    if !catalog.lmstudio_http_online {
        let (source, lms_offline) = match discover_lmstudio_cli_models() {
            Some(cli_models) => ("lms ls", cli_models),
            None => ("lm studio disco", discover_lmstudio_disk_models()),
        };
        if !lms_offline.is_empty() || source == "lms ls" {
            catalog
                .probe_diagnostics
                .push(format!("{source}: {} modelo(s)", lms_offline.len()));
        }
        let default_lms_port = read_lmstudio_configured_port().unwrap_or(1234);
        let default_lms_url = format!("http://127.0.0.1:{default_lms_port}/v1");
        for model in lms_offline {
            let already_listed = catalog
                .models
                .iter()
                .any(|m| m.server_key == "lmstudio" && m.model.eq_ignore_ascii_case(&model));
            if !already_listed {
                catalog.models.push(LocalAiModelEntry {
                    model,
                    server_label: "LM Studio".to_string(),
                    server_key: "lmstudio".to_string(),
                    base_url: default_lms_url.clone(),
                    running: false,
                });
            }
        }
    }

    catalog.system_ram_gb = crate::platform::total_system_memory_gb();
    catalog.recommended_model =
        pick_recommended_installed_model(&catalog.models, catalog.system_ram_gb);
    catalog
}

pub(crate) fn probe_local_ai() -> LocalAiProbeOutcome {
    let catalog = discover_local_ai_catalog();
    if let Some(ep) = catalog.active {
        return LocalAiProbeOutcome::Ready(ep);
    }
    if let Some((label, base_url)) = catalog.server_without_models {
        return LocalAiProbeOutcome::ServerWithoutModels { label, base_url };
    }
    LocalAiProbeOutcome::Offline
}

struct SingleCandidateProbe {
    label: String,
    server_key: String,
    base_url: String,
    addr: SocketAddr,
    responded: bool,
    models: Vec<String>,
    diagnostic: String,
}

struct ResolvedCandidate {
    label: String,
    base_url: String,
    host_header: String,
    addr: SocketAddr,
}

fn probe_single_candidate(
    candidate: &ResolvedCandidate,
    configured_server: Option<&str>,
) -> SingleCandidateProbe {
    let label = infer_server_label(configured_server, &candidate.base_url, &candidate.label);
    let server_key = server_key_for_label(&label);
    let base_path = base_path_from_url(&candidate.base_url);
    let models_path = format!("{base_path}/models");
    let is_ollama = candidate.addr.port() == 11434 || server_key == "ollama";
    let is_lmstudio = candidate.addr.port() == 1234 || server_key == "lmstudio";
    let is_llamacpp = matches!(candidate.addr.port(), 8080 | 8081) || server_key == "llamacpp";

    let mut tcp_connected = false;
    let mut responded = false;
    let mut models: Vec<String> = Vec::new();
    let mut notes: Vec<String> = Vec::new();

    let is_valid_json = |bytes: &[u8]| serde_json::from_slice::<serde_json::Value>(bytes).is_ok();

    match http_get_json(
        &candidate.addr,
        &candidate.host_header,
        &models_path,
        PROBE_CONNECT_TIMEOUT,
        PROBE_READ_TIMEOUT,
    ) {
        Ok((status, body)) if (200..300).contains(&status) => {
            tcp_connected = true;
            if is_valid_json(&body) {
                responded = true;
                let parsed = parse_v1_models_list(&body);
                notes.push(format!("{models_path} -> HTTP {status} ({})", parsed.len()));
                push_unique_models(&mut models, parsed);
            } else {
                notes.push(format!("{models_path} -> HTTP {status} (no JSON)"));
            }
        }
        Ok((status, _)) => {
            tcp_connected = true;
            notes.push(format!("{models_path} -> HTTP {status}"));
        }
        Err(err) => {
            notes.push(format!("{models_path} -> sin respuesta ({err})"));
        }
    }

    if tcp_connected && is_ollama {
        // Probe /api/ps first so currently loaded models are prioritized.
        let mut ollama_authoritative = false;
        let mut loaded_models = Vec::new();
        if let Ok((ps_status, ps_body)) = http_get_json(
            &candidate.addr,
            &candidate.host_header,
            "/api/ps",
            PROBE_CONNECT_TIMEOUT,
            PROBE_READ_TIMEOUT,
        ) {
            if (200..300).contains(&ps_status) && is_valid_json(&ps_body) {
                responded = true;
                ollama_authoritative = true;
                loaded_models = parse_ollama_tags_list(&ps_body)
                    .into_iter()
                    .filter(|m| !is_embedding_or_non_chat_model(m))
                    .collect();
                notes.push(format!(
                    "/api/ps -> HTTP {ps_status} ({})",
                    loaded_models.len()
                ));
            } else {
                notes.push(format!("/api/ps -> HTTP {ps_status}"));
            }
        }
        let mut tag_models = Vec::new();
        if let Ok((tag_status, tag_body)) = http_get_json(
            &candidate.addr,
            &candidate.host_header,
            "/api/tags",
            PROBE_CONNECT_TIMEOUT,
            PROBE_READ_TIMEOUT,
        ) {
            if (200..300).contains(&tag_status) && is_valid_json(&tag_body) {
                responded = true;
                ollama_authoritative = true;
                tag_models = parse_ollama_tags_list(&tag_body)
                    .into_iter()
                    .filter(|m| !is_embedding_or_non_chat_model(m))
                    .collect();
                notes.push(format!(
                    "/api/tags -> HTTP {tag_status} ({})",
                    tag_models.len()
                ));
            } else {
                notes.push(format!("/api/tags -> HTTP {tag_status}"));
            }
        }
        if ollama_authoritative {
            let mut merged = Vec::new();
            push_unique_models(&mut merged, loaded_models);
            push_unique_models(&mut merged, tag_models);
            models = merged;
        }
    }

    if tcp_connected && is_lmstudio {
        let mut lms_authoritative = false;
        let mut lms_priority = Vec::new();
        if let Ok((v0_status, v0_body)) = http_get_json(
            &candidate.addr,
            &candidate.host_header,
            "/api/v0/models",
            PROBE_CONNECT_TIMEOUT,
            PROBE_READ_TIMEOUT,
        ) {
            if (200..300).contains(&v0_status) && is_valid_json(&v0_body) {
                responded = true;
                lms_authoritative = true;
                let parsed = parse_lmstudio_v0_models(&v0_body);
                notes.push(format!(
                    "/api/v0/models -> HTTP {v0_status} ({})",
                    parsed.len()
                ));
                push_unique_models(&mut lms_priority, parsed);
            } else {
                notes.push(format!("/api/v0/models -> HTTP {v0_status}"));
            }
        }
        if let Ok((v1_status, v1_body)) = http_get_json(
            &candidate.addr,
            &candidate.host_header,
            "/api/v1/models",
            PROBE_CONNECT_TIMEOUT,
            PROBE_READ_TIMEOUT,
        ) {
            if (200..300).contains(&v1_status) && is_valid_json(&v1_body) {
                responded = true;
                lms_authoritative = true;
                let parsed = parse_lmstudio_v1_models(&v1_body);
                notes.push(format!(
                    "/api/v1/models -> HTTP {v1_status} ({})",
                    parsed.len()
                ));
                push_unique_models(&mut lms_priority, parsed);
            } else {
                notes.push(format!("/api/v1/models -> HTTP {v1_status}"));
            }
        }
        if lms_authoritative {
            models = lms_priority;
        } else {
            models.retain(|m| !is_embedding_or_non_chat_model(m));
        }
    }

    if tcp_connected && is_llamacpp && models.is_empty() {
        if let Ok((props_status, props_body)) = http_get_json(
            &candidate.addr,
            &candidate.host_header,
            "/props",
            PROBE_CONNECT_TIMEOUT,
            PROBE_READ_TIMEOUT,
        ) {
            if (200..300).contains(&props_status) && is_valid_json(&props_body) {
                responded = true;
                let parsed: Vec<String> = parse_llamacpp_props_models(&props_body)
                    .into_iter()
                    .filter(|m| !is_embedding_or_non_chat_model(m))
                    .collect();
                notes.push(format!("/props -> HTTP {props_status} ({})", parsed.len()));
                push_unique_models(&mut models, parsed);
            } else {
                notes.push(format!("/props -> HTTP {props_status}"));
            }
        }
    }

    models.retain(|m| !is_embedding_or_non_chat_model(m));

    let diagnostic = format!(
        "{label} {} [{}]: {}",
        candidate.addr,
        if responded { "online" } else { "offline" },
        notes.join(", ")
    );

    SingleCandidateProbe {
        label,
        server_key,
        base_url: candidate.base_url.clone(),
        addr: candidate.addr,
        responded,
        models,
        diagnostic,
    }
}

pub(crate) fn discover_local_ai_catalog_with_candidates(
    candidates: &[ProbeCandidateSpec],
    preferred_model: Option<&str>,
    configured_server: Option<&str>,
) -> LocalAiCatalog {
    // Expand localhost to all loopback SocketAddrs (IPv4 + IPv6) and deduplicate.
    let mut seen_addrs: HashSet<(SocketAddr, String)> = HashSet::new();
    let mut resolved_candidates: Vec<ResolvedCandidate> = Vec::new();
    let mut invalid_diagnostics: Vec<String> = Vec::new();

    for candidate in candidates {
        match resolve_loopback_http_urls(&candidate.base_url) {
            Ok((addrs, host_header, normalized)) => {
                let path = base_path_from_url(&normalized);
                for addr in addrs {
                    let key = (addr, path.clone());
                    if seen_addrs.insert(key) {
                        resolved_candidates.push(ResolvedCandidate {
                            label: candidate.label.clone(),
                            base_url: normalized.clone(),
                            host_header: host_header.clone(),
                            addr,
                        });
                    }
                }
            }
            Err(err) => {
                invalid_diagnostics.push(format!(
                    "{} ({}) omitido: {err}",
                    candidate.label, candidate.base_url
                ));
            }
        }
    }

    // Probe all local loopback endpoints in parallel so closed ports never block live ones.
    let probes: Vec<Option<SingleCandidateProbe>> = std::thread::scope(|scope| {
        let handles: Vec<_> = resolved_candidates
            .iter()
            .map(|candidate| {
                scope.spawn(move || probe_single_candidate(candidate, configured_server))
            })
            .collect();
        handles.into_iter().map(|h| h.join().ok()).collect()
    });

    let mut catalog = LocalAiCatalog::default();
    catalog.probe_diagnostics.extend(invalid_diagnostics);
    let mut seen_models: HashSet<(String, String)> = HashSet::new();
    let mut seen_summary_ports: HashSet<(String, u16)> = HashSet::new();
    let mut ready_endpoints: Vec<(SingleCandidateProbe, String)> = Vec::new();

    for probe in probes.into_iter().flatten() {
        catalog.probe_diagnostics.push(probe.diagnostic.clone());
        if probe.responded {
            if probe.server_key == "ollama" {
                catalog.ollama_http_online = true;
            } else if probe.server_key == "lmstudio" {
                catalog.lmstudio_http_online = true;
            }
            let port_key = (probe.server_key.clone(), probe.addr.port());
            if seen_summary_ports.insert(port_key) {
                catalog.probed_summary.push(format!(
                    "{} :{} ({} modelo{})",
                    probe.label,
                    probe.addr.port(),
                    probe.models.len(),
                    if probe.models.len() == 1 { "" } else { "s" }
                ));
            }
            if let Some(best) = pick_best_model(&probe.models, preferred_model) {
                for model in &probe.models {
                    let dedup_key = (probe.server_key.clone(), model.to_ascii_lowercase());
                    if seen_models.insert(dedup_key) {
                        catalog.models.push(LocalAiModelEntry {
                            model: model.clone(),
                            server_label: probe.label.clone(),
                            server_key: probe.server_key.clone(),
                            base_url: probe.base_url.clone(),
                            running: true,
                        });
                    }
                }
                ready_endpoints.push((probe, best));
            } else if catalog.server_without_models.is_none() {
                catalog.server_without_models = Some((probe.label, probe.base_url));
            }
        }
    }

    // Prefer an endpoint that directly hosts the user's preferred_model if specified.
    let chosen = if let Some(pref) = preferred_model.map(str::trim).filter(|s| !s.is_empty()) {
        ready_endpoints
            .iter()
            .position(|(p, _)| p.models.iter().any(|m| m.eq_ignore_ascii_case(pref)))
            .map(|idx| ready_endpoints.remove(idx))
            .or_else(|| {
                if !ready_endpoints.is_empty() {
                    Some(ready_endpoints.remove(0))
                } else {
                    None
                }
            })
    } else if !ready_endpoints.is_empty() {
        Some(ready_endpoints.remove(0))
    } else {
        None
    };

    if let Some((probe, model)) = chosen {
        catalog.active = Some(LocalAiEndpoint {
            label: probe.label,
            base_url: probe.base_url,
            addr: probe.addr,
            model,
        });
    }

    catalog.system_ram_gb = crate::platform::total_system_memory_gb();
    catalog.recommended_model =
        pick_recommended_installed_model(&catalog.models, catalog.system_ram_gb);
    catalog
}

#[cfg(test)]
pub(crate) fn probe_local_ai_with_candidates(
    candidates: &[ProbeCandidateSpec],
    preferred_model: Option<&str>,
    configured_server: Option<&str>,
) -> LocalAiProbeOutcome {
    let catalog =
        discover_local_ai_catalog_with_candidates(candidates, preferred_model, configured_server);
    if let Some(ep) = catalog.active {
        return LocalAiProbeOutcome::Ready(ep);
    }
    if let Some((label, base_url)) = catalog.server_without_models {
        return LocalAiProbeOutcome::ServerWithoutModels { label, base_url };
    }
    LocalAiProbeOutcome::Offline
}

pub(crate) fn discover_ollama_disk_models() -> Vec<String> {
    let mut roots = Vec::new();
    if let Some(custom) = std::env::var_os("OLLAMA_MODELS").filter(|v| !v.is_empty()) {
        roots.push(PathBuf::from(custom).join("manifests"));
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        roots.push(
            PathBuf::from(home)
                .join(".ollama")
                .join("models")
                .join("manifests"),
        );
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(profile)
            .join(".ollama")
            .join("models")
            .join("manifests");
        if !roots.contains(&p) {
            roots.push(p);
        }
    }
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            let p = PathBuf::from(local)
                .join("Ollama")
                .join("models")
                .join("manifests");
            if !roots.contains(&p) {
                roots.push(p);
            }
        }
        if let Some(pd) = std::env::var_os("PROGRAMDATA").filter(|v| !v.is_empty()) {
            let p = PathBuf::from(pd)
                .join("Ollama")
                .join("models")
                .join("manifests");
            if !roots.contains(&p) {
                roots.push(p);
            }
        }
    }
    let mut models = Vec::new();
    for root in roots {
        for model in discover_ollama_disk_models_in(&root) {
            if !models
                .iter()
                .any(|m: &String| m.eq_ignore_ascii_case(&model))
            {
                models.push(model);
            }
        }
    }
    models
}

pub(crate) fn discover_ollama_disk_models_in(manifests_root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let blobs_dir = manifests_root
        .parent()
        .map(|p| p.join("blobs"))
        .filter(|p| p.is_dir());
    let Ok(registries) = std::fs::read_dir(manifests_root) else {
        return out;
    };
    for reg in registries.flatten() {
        let reg_path = reg.path();
        if !reg_path.is_dir() {
            continue;
        }
        let Ok(namespaces) = std::fs::read_dir(&reg_path) else {
            continue;
        };
        for ns in namespaces.flatten() {
            let ns_path = ns.path();
            if !ns_path.is_dir() {
                continue;
            }
            let ns_name = sanitize_untrusted_text(&ns.file_name().to_string_lossy(), false);
            if ns_name.is_empty() {
                continue;
            }
            let Ok(repos) = std::fs::read_dir(&ns_path) else {
                continue;
            };
            for repo in repos.flatten() {
                let repo_path = repo.path();
                if !repo_path.is_dir() {
                    continue;
                }
                let repo_name = sanitize_untrusted_text(&repo.file_name().to_string_lossy(), false);
                if repo_name.is_empty() {
                    continue;
                }
                let Ok(tags) = std::fs::read_dir(&repo_path) else {
                    continue;
                };
                for tag in tags.flatten() {
                    let tag_path = tag.path();
                    if !tag_path.is_file() {
                        continue;
                    }
                    if !ollama_manifest_is_intact(&tag_path, blobs_dir.as_deref()) {
                        continue;
                    }
                    let tag_name =
                        sanitize_untrusted_text(&tag.file_name().to_string_lossy(), false);
                    if tag_name.is_empty() {
                        continue;
                    }
                    let full = if ns_name == "library" {
                        format!("{repo_name}:{tag_name}")
                    } else {
                        format!("{ns_name}/{repo_name}:{tag_name}")
                    };
                    if !is_embedding_or_non_chat_model(&full) {
                        out.push(full);
                    }
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

fn ollama_manifest_is_intact(manifest_path: &Path, blobs_dir: Option<&Path>) -> bool {
    let Ok(bytes) = std::fs::read(manifest_path) else {
        return false;
    };
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return false;
    };
    let Some(blobs) = blobs_dir else {
        return false;
    };
    let mut digests = Vec::new();
    if let Some(cfg_digest) = json
        .get("config")
        .and_then(|c| c.get("digest"))
        .and_then(|v| v.as_str())
    {
        if cfg_digest.starts_with("sha256:") {
            digests.push(cfg_digest);
        }
    }
    if let Some(layers) = json.get("layers").and_then(|l| l.as_array()) {
        for layer in layers {
            if let Some(d) = layer.get("digest").and_then(|v| v.as_str()) {
                if d.starts_with("sha256:") {
                    digests.push(d);
                }
            }
        }
    }
    if digests.is_empty() {
        return false;
    }
    digests.into_iter().all(|digest| {
        let hex = &digest["sha256:".len()..];
        let blob_path = blobs.join(format!("sha256-{hex}"));
        std::fs::metadata(blob_path).is_ok_and(|m| m.is_file() && m.len() > 0)
    })
}

pub(crate) fn discover_ollama_cli_models() -> Option<Vec<String>> {
    let exe = crate::integration::resolve_agent_executable(&["ollama"])?;
    let mut cmd = Command::new(exe);
    cmd.arg("list")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().ok()?;
    let deadline = Instant::now() + OLLAMA_CLI_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let mut stdout = String::new();
                if let Some(mut pipe) = child.stdout.take() {
                    let _ = pipe.read_to_string(&mut stdout);
                }
                let models: Vec<String> = parse_ollama_cli_list(&stdout)
                    .into_iter()
                    .filter(|m| !is_embedding_or_non_chat_model(m))
                    .collect();
                return Some(models);
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(25));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn parse_ollama_cli_list(stdout: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in stdout.lines().skip(1) {
        let Some(first) = line.split_whitespace().next() else {
            continue;
        };
        let cleaned = sanitize_untrusted_text(first, false);
        if cleaned.is_empty() || cleaned.eq_ignore_ascii_case("NAME") || cleaned.starts_with('-') {
            continue;
        }
        if !out
            .iter()
            .any(|m: &String| m.eq_ignore_ascii_case(&cleaned))
        {
            out.push(cleaned);
        }
    }
    out
}

pub(crate) fn resolve_lmstudio_cli_executable() -> Option<PathBuf> {
    if let Some(found) = crate::integration::resolve_agent_executable(&["lms"]) {
        return Some(found);
    }
    let mut candidates = Vec::new();
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        let home = PathBuf::from(home);
        candidates.push(home.join(".lmstudio").join("bin").join("lms"));
        candidates.push(
            home.join(".cache")
                .join("lm-studio")
                .join("bin")
                .join("lms"),
        );
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        let profile = PathBuf::from(profile);
        candidates.push(profile.join(".lmstudio").join("bin").join("lms.exe"));
        candidates.push(
            profile
                .join(".cache")
                .join("lm-studio")
                .join("bin")
                .join("lms.exe"),
        );
    }
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        candidates.push(
            PathBuf::from(local)
                .join("LM-Studio")
                .join("resources")
                .join("app")
                .join(".webpack")
                .join("lms.exe"),
        );
    }
    #[cfg(target_os = "macos")]
    candidates.push(PathBuf::from(
        "/Applications/LM Studio.app/Contents/Resources/app/.webpack/lms",
    ));
    candidates.into_iter().find(|p| p.is_file())
}

pub(crate) fn discover_lmstudio_cli_models() -> Option<Vec<String>> {
    let exe = resolve_lmstudio_cli_executable()?;
    let mut cmd = Command::new(exe);
    cmd.args(["ls", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().ok()?;
    let deadline = Instant::now() + LMSTUDIO_CLI_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let mut stdout = String::new();
                if let Some(mut pipe) = child.stdout.take() {
                    let _ = pipe.read_to_string(&mut stdout);
                }
                return parse_lmstudio_cli_json(&stdout);
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(25));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn parse_lmstudio_cli_json(stdout: &str) -> Option<Vec<String>> {
    let json = serde_json::from_str::<serde_json::Value>(stdout.trim()).ok()?;
    let items = json.as_array()?;
    let mut out = Vec::new();
    for item in items {
        let model_type = item
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        if model_type.to_ascii_lowercase().contains("embed") {
            continue;
        }
        let Some(raw) = item
            .get("modelKey")
            .or_else(|| item.get("path"))
            .or_else(|| item.get("displayName"))
            .or_else(|| item.get("id"))
            .and_then(|v| v.as_str())
        else {
            continue;
        };
        let cleaned = sanitize_untrusted_text(raw, false);
        if cleaned.is_empty() || is_embedding_or_non_chat_model(&cleaned) {
            continue;
        }
        if !out
            .iter()
            .any(|m: &String| m.eq_ignore_ascii_case(&cleaned))
        {
            out.push(cleaned);
        }
    }
    Some(out)
}

fn lmstudio_settings_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        paths.push(PathBuf::from(home).join(".lmstudio").join("settings.json"));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(profile)
            .join(".lmstudio")
            .join("settings.json");
        if !paths.contains(&p) {
            paths.push(p);
        }
    }
    #[cfg(windows)]
    if let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(appdata)
            .join("LM Studio")
            .join("settings.json");
        if !paths.contains(&p) {
            paths.push(p);
        }
    }
    paths
}

fn read_lmstudio_downloads_folder() -> Option<PathBuf> {
    for path in lmstudio_settings_paths() {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        if let Some(folder) = json.get("downloadsFolder").and_then(|v| v.as_str()) {
            let trimmed = folder.trim();
            if !trimmed.is_empty() {
                let p = PathBuf::from(trimmed);
                if p.is_dir() {
                    return Some(p);
                }
            }
        }
    }
    None
}

pub(crate) fn discover_lmstudio_disk_models() -> Vec<String> {
    if let Some(custom) = read_lmstudio_downloads_folder() {
        return discover_lmstudio_disk_models_in(&custom);
    }
    if let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
    {
        let home = PathBuf::from(home);
        let primary = home.join(".lmstudio").join("models");
        if primary.is_dir() {
            return discover_lmstudio_disk_models_in(&primary);
        }
        let legacy = home.join(".cache").join("lm-studio").join("models");
        if legacy.is_dir() {
            return discover_lmstudio_disk_models_in(&legacy);
        }
    }
    Vec::new()
}

pub(crate) fn discover_lmstudio_disk_models_in(models_root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    scan_lmstudio_dir(models_root, models_root, 0, 4, &mut out);
    out.sort();
    out.dedup();
    out
}

fn strip_gguf_shard_suffix(stem: &str) -> &str {
    // Collapse split GGUF shards like "Model-00001-of-00003" -> "Model".
    let Some((prefix, total)) = stem.rsplit_once("-of-") else {
        return stem;
    };
    if total.len() != 5 || !total.bytes().all(|b| b.is_ascii_digit()) {
        return stem;
    }
    let Some((base, idx)) = prefix.rsplit_once('-') else {
        return stem;
    };
    if idx.len() != 5 || !idx.bytes().all(|b| b.is_ascii_digit()) || base.is_empty() {
        return stem;
    }
    base
}

fn dir_has_non_empty_weights(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let has_ext = p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "safetensors" | "npz" | "bin"
            )
        });
        if has_ext && std::fs::metadata(&p).is_ok_and(|m| m.len() > 0) {
            return true;
        }
    }
    false
}

fn scan_lmstudio_dir(
    root: &Path,
    current: &Path,
    depth: usize,
    max_depth: usize,
    out: &mut Vec<String>,
) {
    if depth > max_depth {
        return;
    }
    if depth > 0 && current.join("config.json").is_file() && dir_has_non_empty_weights(current) {
        if let Ok(rel) = current.strip_prefix(root) {
            let comps: Vec<String> = rel
                .components()
                .map(|c| sanitize_untrusted_text(&c.as_os_str().to_string_lossy(), false))
                .filter(|s| !s.is_empty())
                .collect();
            let label = match comps.as_slice() {
                [] => String::new(),
                [single] => single.clone(),
                [.., prev, last] => format!("{prev}/{last}"),
            };
            if !label.is_empty()
                && !is_embedding_or_non_chat_model(&label)
                && !out.iter().any(|m| m.eq_ignore_ascii_case(&label))
            {
                out.push(label);
            }
        }
        return;
    }
    let Ok(entries) = std::fs::read_dir(current) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_lmstudio_dir(root, &path, depth + 1, max_depth, out);
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let lower_name = file_name.to_ascii_lowercase();
        if lower_name.ends_with(".part")
            || lower_name.ends_with(".download")
            || lower_name.ends_with(".tmp")
            || lower_name.contains("mmproj")
        {
            continue;
        }
        let is_gguf = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("gguf"));
        if !is_gguf {
            continue;
        }
        if !std::fs::metadata(&path).is_ok_and(|m| m.len() > 0) {
            continue;
        }
        let stem = file_name
            .strip_suffix(".gguf")
            .or_else(|| file_name.strip_suffix(".GGUF"))
            .unwrap_or(&file_name);
        let collapsed = strip_gguf_shard_suffix(stem);
        let cleaned = sanitize_untrusted_text(collapsed, false);
        if !cleaned.is_empty()
            && !is_embedding_or_non_chat_model(&cleaned)
            && !out.iter().any(|m| m.eq_ignore_ascii_case(&cleaned))
        {
            out.push(cleaned);
        }
    }
}

pub(crate) fn pick_best_model(models: &[String], preferred: Option<&str>) -> Option<String> {
    if models.is_empty() {
        return None;
    }
    if let Some(pref) = preferred.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(found) = models.iter().find(|m| m.eq_ignore_ascii_case(pref)) {
            return Some(found.clone());
        }
        let pref_base = pref.strip_suffix(":latest").unwrap_or(pref);
        if let Some(found) = models.iter().find(|m| {
            let m_base = m.strip_suffix(":latest").unwrap_or(m.as_str());
            m_base.eq_ignore_ascii_case(pref_base)
        }) {
            return Some(found.clone());
        }
    }
    let ram_gb = crate::platform::total_system_memory_gb();
    models
        .iter()
        .filter(|m| !is_embedding_or_non_chat_model(m))
        .max_by_key(|m| score_model_for_autocomplete_and_chat(m, true, ram_gb))
        .cloned()
        .or_else(|| models.first().cloned())
}

fn parse_v1_models_list(body: &[u8]) -> Vec<String> {
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(body) else {
        return Vec::new();
    };
    let items = json
        .get("data")
        .and_then(|d| d.as_array())
        .or_else(|| json.get("models").and_then(|d| d.as_array()))
        .or_else(|| json.as_array());
    let Some(items) = items else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            item.get("id")
                .or_else(|| item.get("key"))
                .or_else(|| item.get("name"))
                .or_else(|| item.get("model"))
                .and_then(|v| v.as_str())
                .map(|s| sanitize_untrusted_text(s, false))
                .filter(|s| !s.is_empty() && !is_embedding_or_non_chat_model(s))
        })
        .collect()
}

fn parse_lmstudio_v0_models(body: &[u8]) -> Vec<String> {
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(body) else {
        return Vec::new();
    };
    let Some(items) = json.get("data").and_then(|d| d.as_array()) else {
        return Vec::new();
    };
    let mut loaded = Vec::new();
    let mut others = Vec::new();
    for item in items {
        let model_type = item
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        if model_type.to_ascii_lowercase().contains("embed") {
            continue;
        }
        let Some(id) = item
            .get("id")
            .and_then(|v| v.as_str())
            .map(|s| sanitize_untrusted_text(s, false))
            .filter(|s| !s.is_empty() && !is_embedding_or_non_chat_model(s))
        else {
            continue;
        };
        let is_loaded = item
            .get("state")
            .and_then(|v| v.as_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("loaded"));
        if is_loaded {
            loaded.push(id);
        } else {
            others.push(id);
        }
    }
    loaded.extend(others);
    loaded
}

fn parse_lmstudio_v1_models(body: &[u8]) -> Vec<String> {
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(body) else {
        return Vec::new();
    };
    let Some(items) = json
        .get("models")
        .or_else(|| json.get("data"))
        .and_then(|d| d.as_array())
    else {
        return Vec::new();
    };
    let mut loaded = Vec::new();
    let mut others = Vec::new();
    for item in items {
        let model_type = item
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        if model_type.to_ascii_lowercase().contains("embed") {
            continue;
        }
        let Some(id) = item
            .get("key")
            .or_else(|| item.get("id"))
            .and_then(|v| v.as_str())
            .map(|s| sanitize_untrusted_text(s, false))
            .filter(|s| !s.is_empty() && !is_embedding_or_non_chat_model(s))
        else {
            continue;
        };
        let is_loaded = item
            .get("loaded_instances")
            .and_then(|v| v.as_array())
            .is_some_and(|arr| !arr.is_empty());
        if is_loaded {
            loaded.push(id);
        } else {
            others.push(id);
        }
    }
    loaded.extend(others);
    loaded
}

fn parse_llamacpp_props_models(body: &[u8]) -> Vec<String> {
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(body) else {
        return Vec::new();
    };
    let candidate = json
        .get("model_alias")
        .and_then(|v| v.as_str())
        .or_else(|| {
            json.get("default_generation_settings")
                .and_then(|s| s.get("model"))
                .and_then(|v| v.as_str())
        })
        .or_else(|| json.get("model_path").and_then(|v| v.as_str()));
    let Some(raw) = candidate else {
        return Vec::new();
    };
    let leaf = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let cleaned = sanitize_untrusted_text(leaf, false);
    if cleaned.is_empty() {
        Vec::new()
    } else {
        vec![cleaned]
    }
}

fn parse_ollama_tags_list(body: &[u8]) -> Vec<String> {
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(body) else {
        return Vec::new();
    };
    let Some(items) = json.get("models").and_then(|d| d.as_array()) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            item.get("name")
                .or_else(|| item.get("model"))
                .and_then(|v| v.as_str())
                .map(|s| sanitize_untrusted_text(s, false))
                .filter(|s| !s.is_empty())
        })
        .collect()
}

pub(crate) fn request_inline_completion(
    endpoint: &LocalAiEndpoint,
    shell_dialect: &str,
    cwd: Option<&str>,
    typed_input: &str,
    force_transform: bool,
) -> Result<Option<String>, String> {
    if !is_strict_loopback(endpoint.addr.ip()) {
        return Err("la IA local solo acepta direcciones loopback".to_string());
    }
    let (_, host_header, normalized_url) = resolve_loopback_http_url(&endpoint.base_url)?;
    let base_path = base_path_from_url(&normalized_url);
    let chat_path = format!("{base_path}/chat/completions");

    let mode_instruction = if force_transform {
        format!(
            "Convert or complete the user's terminal input into ONE runnable {shell_dialect} command. \
             If the input is already a complete command with minor issues, return the clean command. \
             Output ONLY the raw command inside a single line or a single code fence with no prose."
        )
    } else {
        format!(
            "You provide inline terminal autocomplete for {shell_dialect}. \
             If the input looks like a command prefix (for example `git st` or `docker ps`), return the FULL completed single-line {shell_dialect} command starting with that exact prefix. \
             If the input is a natural-language request in Spanish or English (or starts with `#`), return the single equivalent {shell_dialect} command. \
             Output ONLY the raw command with no explanation, no prompt prefix (`$` or `PS>`), and no prose. If unsure or not a command, reply exactly NO_COMMAND."
        )
    };

    let system_prompt = format!("{mode_instruction}\n/no_think");
    let mut user_msg = String::new();
    if let Some(dir) = cwd.map(str::trim).filter(|s| !s.is_empty()) {
        user_msg.push_str("cwd: ");
        user_msg.push_str(dir);
        user_msg.push('\n');
    }
    user_msg.push_str("shell: ");
    user_msg.push_str(shell_dialect);
    user_msg.push_str("\ninput: ");
    user_msg.push_str(typed_input);
    user_msg.push_str("\n/no_think");

    let is_ollama = endpoint.label.eq_ignore_ascii_case("ollama") || endpoint.addr.port() == 11434;
    if is_ollama {
        let ollama_payload = serde_json::json!({
            "model": endpoint.model,
            "think": false,
            "stream": false,
            "options": {
                "temperature": 0.0,
                "num_predict": 160
            },
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_msg }
            ]
        });
        let ollama_bytes = serde_json::to_vec(&ollama_payload)
            .map_err(|e| format!("error serializando JSON: {e}"))?;
        let (status, body) = http_post_json(
            &endpoint.addr,
            &host_header,
            "/api/chat",
            &ollama_bytes,
            COMPLETE_CONNECT_TIMEOUT,
            COMPLETE_READ_TIMEOUT,
        )?;
        if (200..300).contains(&status) {
            let json: serde_json::Value = serde_json::from_slice(&body)
                .map_err(|e| format!("respuesta JSON invalida del modelo local: {e}"))?;
            let content = json
                .get("message")
                .and_then(|m| m.get("content"))
                .and_then(|v| v.as_str())
                .or_else(|| json.get("response").and_then(|v| v.as_str()))
                .unwrap_or_default();
            return Ok(extract_clean_command(content));
        }
        if status != 404 {
            return Err(format!("el servidor local devolvio HTTP {status}"));
        }
    }

    let payload = serde_json::json!({
        "model": endpoint.model,
        "stream": false,
        "temperature": 0.0,
        "max_tokens": 256,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_msg }
        ]
    });
    let payload_bytes =
        serde_json::to_vec(&payload).map_err(|e| format!("error serializando JSON: {e}"))?;

    let (status, body) = http_post_json(
        &endpoint.addr,
        &host_header,
        &chat_path,
        &payload_bytes,
        COMPLETE_CONNECT_TIMEOUT,
        COMPLETE_READ_TIMEOUT,
    )?;

    if !(200..300).contains(&status) {
        return Err(format!("el servidor local devolvio HTTP {status}"));
    }

    let json: serde_json::Value = serde_json::from_slice(&body)
        .map_err(|e| format!("respuesta JSON invalida del modelo local: {e}"))?;
    let content = json
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| {
            c.get("message")
                .and_then(|m| m.get("content"))
                .or_else(|| c.get("text"))
        })
        .and_then(|v| v.as_str())
        .or_else(|| json.get("response").and_then(|v| v.as_str()))
        .unwrap_or_default();

    Ok(extract_clean_command(content))
}

#[derive(Default)]
struct ThinkTagFilter {
    in_think: bool,
    pending: String,
}

impl ThinkTagFilter {
    fn push(&mut self, chunk: &str, mut on_thinking: impl FnMut(bool)) -> String {
        self.pending.push_str(chunk);
        let mut visible = String::new();
        loop {
            if self.in_think {
                if let Some(close) = self.pending.find("</think>") {
                    let after = self.pending[close + "</think>".len()..].to_string();
                    self.pending = after;
                    self.in_think = false;
                    on_thinking(false);
                } else {
                    // Retain up to 7 chars in case "</think>" is split across chunks.
                    let keep = trailing_prefix_len(&self.pending, "</think>");
                    let drop_len = self.pending.len().saturating_sub(keep);
                    let safe_drop = floor_char_boundary(&self.pending, drop_len);
                    self.pending.drain(..safe_drop);
                    break;
                }
            } else if let Some(open) = self.pending.find("<think>") {
                visible.push_str(&self.pending[..open]);
                let after = self.pending[open + "<think>".len()..].to_string();
                self.pending = after;
                self.in_think = true;
                on_thinking(true);
            } else {
                let keep = trailing_prefix_len(&self.pending, "<think>");
                let emit_len =
                    floor_char_boundary(&self.pending, self.pending.len().saturating_sub(keep));
                if emit_len > 0 {
                    visible.push_str(&self.pending[..emit_len]);
                    self.pending.drain(..emit_len);
                }
                break;
            }
        }
        visible
    }

    fn finish(self) -> String {
        if self.in_think {
            String::new()
        } else {
            self.pending
        }
    }
}

fn trailing_prefix_len(text: &str, tag: &str) -> usize {
    let max_len = text.len().min(tag.len().saturating_sub(1));
    for len in (1..=max_len).rev() {
        let start = text.len() - len;
        if text.is_char_boundary(start) && tag.starts_with(&text[start..]) {
            return len;
        }
    }
    0
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

struct ChunkStreamDecoder {
    raw: Vec<u8>,
    remaining_chunk: Option<usize>,
    done: bool,
}

impl ChunkStreamDecoder {
    fn new() -> Self {
        Self {
            raw: Vec::new(),
            remaining_chunk: None,
            done: false,
        }
    }

    fn feed(&mut self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        self.raw.extend_from_slice(bytes);
        let mut out = Vec::new();
        while !self.done {
            if let Some(rem) = self.remaining_chunk {
                if rem == 0 {
                    if self.raw.len() < 2 {
                        break;
                    }
                    if self.raw.starts_with(b"\r\n") {
                        self.raw.drain(..2);
                    } else if self.raw.starts_with(b"\n") {
                        self.raw.drain(..1);
                    }
                    self.remaining_chunk = None;
                    continue;
                }
                let take = rem.min(self.raw.len());
                if take == 0 {
                    break;
                }
                out.extend_from_slice(&self.raw[..take]);
                self.raw.drain(..take);
                self.remaining_chunk = Some(rem - take);
            } else {
                let Some((line_end, sep_len)) = find_line_end(&self.raw) else {
                    break;
                };
                let size_line = String::from_utf8_lossy(&self.raw[..line_end]).into_owned();
                let hex = size_line.split(';').next().unwrap_or("").trim();
                self.raw.drain(..line_end + sep_len);
                if hex.is_empty() {
                    continue;
                }
                let size = usize::from_str_radix(hex, 16)
                    .map_err(|_| "tamano de chunk HTTP invalido".to_string())?;
                if size == 0 {
                    self.done = true;
                    break;
                }
                self.remaining_chunk = Some(size);
            }
        }
        Ok(out)
    }
}

fn find_line_end(buf: &[u8]) -> Option<(usize, usize)> {
    for i in 0..buf.len() {
        if buf[i] == b'\n' {
            if i > 0 && buf[i - 1] == b'\r' {
                return Some((i - 1, 2));
            }
            return Some((i, 1));
        }
    }
    None
}

fn find_header_end(buf: &[u8]) -> Option<(usize, usize)> {
    let crlf = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|p| (p, 4));
    let lf = buf.windows(2).position(|w| w == b"\n\n").map(|p| (p, 2));
    match (crlf, lf) {
        (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

/// Stream a chat completion over strictly validated loopback HTTP.
/// Supports OpenAI-compatible SSE (`/v1/chat/completions`), non-streaming JSON fallback,
/// and Ollama native NDJSON fallback (`/api/chat`) if `/v1/chat/completions` returns 404.
pub(crate) fn stream_chat_completion(
    endpoint: &LocalAiEndpoint,
    messages: &[ChatApiMessage],
    cancel: &AtomicBool,
    mut on_chunk: impl FnMut(&str),
    mut on_thinking: impl FnMut(bool),
) -> Result<(), String> {
    if !is_strict_loopback(endpoint.addr.ip()) {
        return Err("la IA local solo acepta direcciones loopback".to_string());
    }
    let (_, host_header, normalized_url) = resolve_loopback_http_url(&endpoint.base_url)?;
    let base_path = base_path_from_url(&normalized_url);
    let chat_path = format!("{base_path}/chat/completions");

    let msg_json: Vec<serde_json::Value> = messages
        .iter()
        .map(|m| serde_json::json!({ "role": m.role, "content": m.content }))
        .collect();
    let payload = serde_json::json!({
        "model": endpoint.model,
        "stream": true,
        "temperature": 0.3,
        "messages": msg_json,
    });
    let payload_bytes =
        serde_json::to_vec(&payload).map_err(|e| format!("error serializando JSON: {e}"))?;

    match stream_http_post(
        &endpoint.addr,
        &host_header,
        &chat_path,
        &payload_bytes,
        false,
        cancel,
        &mut on_chunk,
        &mut on_thinking,
    ) {
        Ok(()) => Ok(()),
        Err(StreamError::NotFound) => {
            // Fallback to native Ollama /api/chat NDJSON endpoint.
            let ollama_payload = serde_json::json!({
                "model": endpoint.model,
                "stream": true,
                "messages": msg_json,
            });
            let ollama_bytes = serde_json::to_vec(&ollama_payload)
                .map_err(|e| format!("error serializando JSON: {e}"))?;
            stream_http_post(
                &endpoint.addr,
                &host_header,
                "/api/chat",
                &ollama_bytes,
                true,
                cancel,
                &mut on_chunk,
                &mut on_thinking,
            )
            .map_err(|e| e.into_message())
        }
        Err(err) => Err(err.into_message()),
    }
}

enum StreamError {
    NotFound,
    Other(String),
}

impl StreamError {
    fn into_message(self) -> String {
        match self {
            Self::NotFound => "el endpoint de chat local devolvio HTTP 404".to_string(),
            Self::Other(msg) => msg,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stream_http_post(
    addr: &SocketAddr,
    host_header: &str,
    path: &str,
    body: &[u8],
    ndjson_mode: bool,
    cancel: &AtomicBool,
    on_chunk: &mut impl FnMut(&str),
    on_thinking: &mut impl FnMut(bool),
) -> Result<(), StreamError> {
    validate_http_path(path).map_err(StreamError::Other)?;
    validate_http_header_value(host_header).map_err(StreamError::Other)?;

    let mut stream = TcpStream::connect_timeout(addr, COMPLETE_CONNECT_TIMEOUT)
        .map_err(|e| StreamError::Other(format!("no se pudo conectar a {addr}: {e}")))?;
    let _ = stream.set_read_timeout(Some(STREAM_READ_POLL_TIMEOUT));
    let _ = stream.set_write_timeout(Some(COMPLETE_CONNECT_TIMEOUT));

    let accept = if ndjson_mode {
        "application/x-ndjson, application/json"
    } else {
        "text/event-stream, application/json"
    };
    let header = format!(
        "POST {path} HTTP/1.1\r\nHost: {host_header}\r\nContent-Type: application/json\r\nAccept: {accept}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(header.as_bytes())
        .and_then(|_| stream.write_all(body))
        .and_then(|_| stream.flush())
        .map_err(|e| StreamError::Other(format!("error enviando peticion al modelo: {e}")))?;

    let deadline = Instant::now() + STREAM_TOTAL_TIMEOUT;
    let mut header_buf = Vec::new();
    let mut headers_parsed = false;
    let mut is_chunked = false;
    let mut is_sse = false;
    let mut content_length: Option<usize> = None;
    let mut chunk_decoder = ChunkStreamDecoder::new();
    let mut body_bytes_read = 0usize;
    let mut total_bytes_read = 0usize;
    let mut decoded_text_buf = Vec::<u8>::new();
    let mut think_filter = ThinkTagFilter::default();
    let mut stream_done = false;
    let mut read_buf = [0u8; 4096];

    while !stream_done && total_bytes_read < MAX_STREAM_RESPONSE_BYTES {
        if cancel.load(Ordering::Relaxed) {
            return Err(StreamError::Other("generacion cancelada".to_string()));
        }
        if Instant::now() >= deadline {
            return Err(StreamError::Other(
                "tiempo maximo agotado esperando respuesta del modelo".to_string(),
            ));
        }
        match stream.read(&mut read_buf) {
            Ok(0) => break,
            Ok(n) => {
                total_bytes_read += n;
                let slice = &read_buf[..n];
                let payload_piece = if !headers_parsed {
                    header_buf.extend_from_slice(slice);
                    let Some((hend, sep_len)) = find_header_end(&header_buf) else {
                        continue;
                    };
                    let hdr_str = String::from_utf8_lossy(&header_buf[..hend]);
                    let mut lines = hdr_str.lines();
                    let status_line = lines.next().unwrap_or("");
                    let status = status_line
                        .split_whitespace()
                        .nth(1)
                        .and_then(|s| s.parse::<u16>().ok())
                        .ok_or_else(|| {
                            StreamError::Other(format!("estado HTTP invalido: {status_line}"))
                        })?;
                    if status == 404 && !ndjson_mode {
                        return Err(StreamError::NotFound);
                    }
                    if !(200..300).contains(&status) {
                        return Err(StreamError::Other(format!(
                            "el servidor local devolvio HTTP {status}"
                        )));
                    }
                    for line in lines {
                        let lower = line.to_ascii_lowercase();
                        if lower.starts_with("transfer-encoding:") && lower.contains("chunked") {
                            is_chunked = true;
                        } else if lower.starts_with("content-type:")
                            && lower.contains("text/event-stream")
                        {
                            is_sse = true;
                        } else if let Some(val) = lower.strip_prefix("content-length:") {
                            content_length = val.trim().parse::<usize>().ok();
                        }
                    }
                    headers_parsed = true;
                    header_buf.split_off(hend + sep_len)
                } else {
                    slice.to_vec()
                };

                let decoded = if is_chunked {
                    chunk_decoder
                        .feed(&payload_piece)
                        .map_err(StreamError::Other)?
                } else {
                    payload_piece
                };
                body_bytes_read += decoded.len();
                decoded_text_buf.extend_from_slice(&decoded);

                if ndjson_mode || is_sse {
                    while let Some((line_end, sep_len)) = find_line_end(&decoded_text_buf) {
                        let line_bytes: Vec<u8> =
                            decoded_text_buf.drain(..line_end + sep_len).collect();
                        let line = String::from_utf8_lossy(&line_bytes[..line_end]);
                        if process_stream_line(
                            &line,
                            ndjson_mode,
                            &mut think_filter,
                            on_chunk,
                            on_thinking,
                        ) {
                            stream_done = true;
                            break;
                        }
                    }
                }

                if is_chunked && chunk_decoder.done {
                    break;
                }
                if let Some(cl) = content_length {
                    if body_bytes_read >= cl {
                        break;
                    }
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(err) => {
                return Err(StreamError::Other(format!(
                    "error leyendo respuesta del modelo: {err}"
                )));
            }
        }
    }

    if !headers_parsed {
        return Err(StreamError::Other(
            "respuesta HTTP incompleta del servidor local".to_string(),
        ));
    }

    if !decoded_text_buf.is_empty() && !stream_done {
        let tail = String::from_utf8_lossy(&decoded_text_buf);
        if ndjson_mode || is_sse {
            for line in tail.lines() {
                if process_stream_line(line, ndjson_mode, &mut think_filter, on_chunk, on_thinking)
                {
                    break;
                }
            }
        } else if let Ok(json) = serde_json::from_str::<serde_json::Value>(&tail) {
            let content = json
                .get("choices")
                .and_then(|c| c.get(0))
                .and_then(|c| c.get("message"))
                .and_then(|m| m.get("content"))
                .and_then(|v| v.as_str())
                .or_else(|| {
                    json.get("message")
                        .and_then(|m| m.get("content"))
                        .and_then(|v| v.as_str())
                })
                .or_else(|| json.get("response").and_then(|v| v.as_str()))
                .unwrap_or_default();
            let visible = think_filter.push(content, &mut *on_thinking);
            let sanitized = sanitize_untrusted_text(&visible, true);
            if !sanitized.is_empty() {
                on_chunk(&sanitized);
            }
        }
    }

    let final_tail = think_filter.finish();
    let sanitized_tail = sanitize_untrusted_text(&final_tail, true);
    if !sanitized_tail.is_empty() {
        on_chunk(&sanitized_tail);
    }

    Ok(())
}

fn process_stream_line(
    raw_line: &str,
    ndjson_mode: bool,
    think_filter: &mut ThinkTagFilter,
    on_chunk: &mut impl FnMut(&str),
    on_thinking: &mut impl FnMut(bool),
) -> bool {
    let line = raw_line.trim();
    if line.is_empty() || line.starts_with(':') {
        return false;
    }
    let json_str = if ndjson_mode {
        line
    } else if let Some(data) = line.strip_prefix("data:") {
        let trimmed = data.trim();
        if trimmed == "[DONE]" {
            return true;
        }
        trimmed
    } else {
        return false;
    };

    let Ok(json) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return false;
    };

    if ndjson_mode {
        if let Some(content) = json
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(|v| v.as_str())
            .or_else(|| json.get("response").and_then(|v| v.as_str()))
        {
            if !content.is_empty() {
                let visible = think_filter.push(content, &mut *on_thinking);
                let sanitized = sanitize_untrusted_text(&visible, true);
                if !sanitized.is_empty() {
                    on_chunk(&sanitized);
                }
            }
        }
        return json.get("done").and_then(|v| v.as_bool()).unwrap_or(false);
    }

    let choice0 = json.get("choices").and_then(|c| c.get(0));
    if let Some(delta) = choice0.and_then(|c| c.get("delta")) {
        if delta
            .get("reasoning_content")
            .and_then(|v| v.as_str())
            .is_some_and(|s| !s.is_empty())
        {
            on_thinking(true);
        }
        if let Some(content) = delta.get("content").and_then(|v| v.as_str()) {
            if !content.is_empty() {
                let visible = think_filter.push(content, &mut *on_thinking);
                let sanitized = sanitize_untrusted_text(&visible, true);
                if !sanitized.is_empty() {
                    on_chunk(&sanitized);
                }
            }
        }
    } else if let Some(content) = choice0
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|v| v.as_str())
    {
        if !content.is_empty() {
            let visible = think_filter.push(content, &mut *on_thinking);
            let sanitized = sanitize_untrusted_text(&visible, true);
            if !sanitized.is_empty() {
                on_chunk(&sanitized);
            }
        }
    }
    choice0
        .and_then(|c| c.get("finish_reason"))
        .is_some_and(|v| !v.is_null())
}

pub(crate) fn extract_clean_command(raw: &str) -> Option<String> {
    let without_think = strip_think_blocks(raw);
    let sanitized = sanitize_untrusted_text(&without_think, true);
    let trimmed = sanitized.trim();
    if trimmed.is_empty() || trimmed.contains("NO_COMMAND") {
        return None;
    }

    let candidate = if let Some(block) = extract_first_code_block(trimmed) {
        block
    } else if !trimmed.contains('\n') {
        trimmed.to_string()
    } else {
        let non_empty: Vec<&str> = trimmed
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if non_empty.len() == 1 {
            non_empty[0].to_string()
        } else {
            return None;
        }
    };

    let cleaned = candidate
        .lines()
        .map(|line| {
            let line = line.trim().strip_suffix('\r').unwrap_or(line.trim());
            let line = line.strip_prefix("PS> ").unwrap_or(line);
            let line = line.strip_prefix("PS > ").unwrap_or(line);
            let line = line.strip_prefix("$ ").unwrap_or(line);
            line.strip_prefix("> ").unwrap_or(line)
        })
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .trim_matches('`')
        .trim()
        .to_string();

    let final_clean = sanitize_untrusted_text(&cleaned, false);
    if final_clean.is_empty() || final_clean.eq_ignore_ascii_case("NO_COMMAND") {
        None
    } else {
        Some(final_clean)
    }
}

fn strip_think_blocks(raw: &str) -> String {
    let mut rest = raw;
    let mut out = String::with_capacity(raw.len());
    while let Some(open) = rest.find("<think>") {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + "<think>".len()..];
        if let Some(close) = after_open.find("</think>") {
            rest = &after_open[close + "</think>".len()..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn extract_first_code_block(text: &str) -> Option<String> {
    let open = text.find("```")?;
    let after_ticks = &text[open + 3..];
    let nl = after_ticks.find('\n')?;
    let body_start = open + 3 + nl + 1;
    let rest = &text[body_start..];
    let close = rest
        .starts_with("```")
        .then_some(0)
        .or_else(|| rest.find("\n```").map(|p| p + 1))
        .or_else(|| rest.find("```"))?;
    Some(rest[..close].trim_end_matches('\r').to_string())
}

fn http_get_json(
    addr: &SocketAddr,
    host_header: &str,
    path: &str,
    connect_timeout: Duration,
    read_timeout: Duration,
) -> Result<(u16, Vec<u8>), String> {
    validate_http_path(path)?;
    validate_http_header_value(host_header)?;
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_header}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    http_exchange(addr, req.as_bytes(), connect_timeout, read_timeout)
}

fn http_post_json(
    addr: &SocketAddr,
    host_header: &str,
    path: &str,
    body: &[u8],
    connect_timeout: Duration,
    read_timeout: Duration,
) -> Result<(u16, Vec<u8>), String> {
    validate_http_path(path)?;
    validate_http_header_value(host_header)?;
    let header = format!(
        "POST {path} HTTP/1.1\r\nHost: {host_header}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let mut full = Vec::with_capacity(header.len() + body.len());
    full.extend_from_slice(header.as_bytes());
    full.extend_from_slice(body);
    http_exchange(addr, &full, connect_timeout, read_timeout)
}

fn http_exchange(
    addr: &SocketAddr,
    request_bytes: &[u8],
    connect_timeout: Duration,
    read_timeout: Duration,
) -> Result<(u16, Vec<u8>), String> {
    let mut stream = TcpStream::connect_timeout(addr, connect_timeout)
        .map_err(|e| format!("no se pudo conectar a {addr}: {e}"))?;
    let _ = stream.set_read_timeout(Some(read_timeout));
    let _ = stream.set_write_timeout(Some(connect_timeout));
    stream
        .write_all(request_bytes)
        .map_err(|e| format!("error enviando peticion HTTP local: {e}"))?;
    let _ = stream.flush();

    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    while raw.len() < MAX_HTTP_RESPONSE_BYTES {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let remaining = MAX_HTTP_RESPONSE_BYTES - raw.len();
                raw.extend_from_slice(&buf[..n.min(remaining)]);
                if http_response_is_complete(&raw) {
                    break;
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if raw.is_empty() {
                    return Err("tiempo de espera agotado esperando al modelo local".to_string());
                }
                break;
            }
            Err(err) => return Err(format!("error leyendo respuesta HTTP local: {err}")),
        }
    }

    decode_http_response(&raw)
}

fn http_response_is_complete(raw: &[u8]) -> bool {
    let Some((header_end, sep_len)) = find_header_end(raw) else {
        return false;
    };
    let headers_str = String::from_utf8_lossy(&raw[..header_end]);
    let body = &raw[header_end + sep_len..];
    let mut is_chunked = false;
    let mut content_length: Option<usize> = None;
    for line in headers_str.lines().skip(1) {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("transfer-encoding:") && lower.contains("chunked") {
            is_chunked = true;
        } else if let Some(val) = lower.strip_prefix("content-length:") {
            content_length = val.trim().parse::<usize>().ok();
        }
    }
    if is_chunked {
        return body.starts_with(b"0\r\n\r\n")
            || body.windows(7).any(|w| w == b"\r\n0\r\n\r\n")
            || body.starts_with(b"0\r\n")
            || body.windows(5).any(|w| w == b"\r\n0\r\n");
    }
    if let Some(len) = content_length {
        return body.len() >= len;
    }
    false
}

pub(crate) fn decode_http_response(raw: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let (header_end, sep_len) = find_header_end(raw)
        .ok_or_else(|| "respuesta HTTP incompleta del servidor local".to_string())?;
    let headers_str = String::from_utf8_lossy(&raw[..header_end]);
    let mut lines = headers_str.lines();
    let status_line = lines.next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("estado HTTP invalido: {status_line}"))?;

    let mut is_chunked = false;
    let mut content_length: Option<usize> = None;
    for line in lines {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("transfer-encoding:") && lower.contains("chunked") {
            is_chunked = true;
        } else if let Some(val) = lower.strip_prefix("content-length:") {
            content_length = val.trim().parse::<usize>().ok();
        }
    }

    let body_raw = &raw[header_end + sep_len..];
    if is_chunked {
        let decoded = decode_chunked_body(body_raw)?;
        return Ok((status, decoded));
    }
    if let Some(len) = content_length {
        return Ok((status, body_raw[..body_raw.len().min(len)].to_vec()));
    }
    Ok((status, body_raw.to_vec()))
}

fn decode_chunked_body(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < raw.len() {
        let Some((rel_end, sep_len)) = find_line_end(&raw[pos..]) else {
            break;
        };
        let size_line = String::from_utf8_lossy(&raw[pos..pos + rel_end]);
        let hex_part = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(hex_part, 16)
            .map_err(|_| "tamano de chunk HTTP invalido".to_string())?;
        pos += rel_end + sep_len;
        if size == 0 {
            break;
        }
        let end = pos.saturating_add(size).min(raw.len());
        out.extend_from_slice(&raw[pos..end]);
        pos = end;
        if raw.get(pos..pos + 2) == Some(b"\r\n") {
            pos += 2;
        } else if raw.get(pos) == Some(&b'\n') {
            pos += 1;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::thread;

    type MockRouteHandler = Box<
        dyn Fn(&str) -> (&'static str, Vec<(&'static str, &'static str)>, Vec<u8>) + Send + Sync,
    >;

    fn spawn_mock_router(
        max_requests: usize,
        handler: MockRouteHandler,
    ) -> (SocketAddr, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handler = Arc::new(handler);
        let handle = thread::spawn(move || {
            for _ in 0..max_requests {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut req_buf = Vec::new();
                let mut chunk = [0u8; 2048];
                let mut header_end = None;
                let mut expected_body = 0usize;
                loop {
                    match stream.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(n) => {
                            req_buf.extend_from_slice(&chunk[..n]);
                            if header_end.is_none() {
                                if let Some((pos, sep)) = find_header_end(&req_buf) {
                                    header_end = Some(pos + sep);
                                    let head = String::from_utf8_lossy(&req_buf[..pos]);
                                    for line in head.lines().skip(1) {
                                        if let Some((k, v)) = line.split_once(':') {
                                            if k.trim().eq_ignore_ascii_case("content-length") {
                                                expected_body =
                                                    v.trim().parse::<usize>().unwrap_or(0);
                                            }
                                        }
                                    }
                                }
                            }
                            if let Some(end) = header_end {
                                if req_buf.len() >= end + expected_body {
                                    break;
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
                let req_str = String::from_utf8_lossy(&req_buf);
                let path = req_str
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                let (status, headers, body) = handler(path);
                let mut header_str = format!("HTTP/1.1 {status}\r\n");
                for (k, v) in headers {
                    header_str.push_str(&format!("{k}: {v}\r\n"));
                }
                header_str.push_str("Connection: close\r\n\r\n");
                let _ = stream.write_all(header_str.as_bytes());
                let _ = stream.write_all(&body);
                let _ = stream.flush();
                let _ = stream.shutdown(std::net::Shutdown::Write);
            }
        });
        (addr, handle)
    }

    #[test]
    fn decodes_content_length_lf_headers_and_chunked_http_responses() {
        let plain = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhelloextra";
        let (st1, b1) = decode_http_response(plain).unwrap();
        assert_eq!(st1, 200);
        assert_eq!(b1, b"hello");

        let lf_only = b"HTTP/1.1 200 OK\nContent-Length: 2\n\n{}";
        let (st_lf, b_lf) = decode_http_response(lf_only).unwrap();
        assert_eq!(st_lf, 200);
        assert_eq!(b_lf, b"{}");

        let chunked =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        let (st2, b2) = decode_http_response(chunked).unwrap();
        assert_eq!(st2, 200);
        assert_eq!(b2, b"hello world");
    }

    #[test]
    fn probes_empty_vs_populated_servers_and_skips_embedding_models() {
        let (empty_addr, h_empty) = spawn_mock_router(
            3,
            Box::new(|path| match path {
                "/v1/models" => (
                    "200 OK",
                    vec![("Content-Type", "application/json")],
                    br#"{"data":[]}"#.to_vec(),
                ),
                "/api/tags" | "/api/ps" => (
                    "200 OK",
                    vec![("Content-Type", "application/json")],
                    br#"{"models":[]}"#.to_vec(),
                ),
                _ => (
                    "404 Not Found",
                    vec![("Content-Type", "application/json")],
                    br#"{"error":"not found"}"#.to_vec(),
                ),
            }),
        );
        let only_empty = vec![ProbeCandidateSpec {
            label: "Ollama".to_string(),
            base_url: format!("http://{empty_addr}/v1"),
            default_port: empty_addr.port(),
        }];
        let empty_outcome = probe_local_ai_with_candidates(&only_empty, None, None);
        assert!(matches!(
            empty_outcome,
            LocalAiProbeOutcome::ServerWithoutModels { .. }
        ));
        h_empty.join().unwrap();

        let (pop_addr, h_pop) = spawn_mock_router(
            3,
            Box::new(|path| {
                match path {
                "/v1/models" => (
                    "404 Not Found",
                    vec![("Content-Type", "application/json")],
                    br#"{"error":"disabled"}"#.to_vec(),
                ),
                "/api/v0/models" => (
                    "200 OK",
                    vec![("Content-Type", "application/json")],
                    br#"{"data":[{"id":"nomic-embed-text","state":"not-loaded"},{"id":"qwen2.5-coder:7b","state":"loaded"}]}"#.to_vec(),
                ),
                "/api/v1/models" => (
                    "200 OK",
                    vec![("Content-Type", "application/json")],
                    br#"{"models":[{"key":"llama-3.2-3b","type":"llm","loaded_instances":[]},{"key":"embed-model","type":"embedding","loaded_instances":[]}]}"#.to_vec(),
                ),
                _ => (
                    "404 Not Found",
                    vec![("Content-Type", "application/json")],
                    br#"{"error":"not found"}"#.to_vec(),
                ),
            }
            }),
        );
        let candidates = vec![ProbeCandidateSpec {
            label: "LM Studio".to_string(),
            base_url: format!("http://{pop_addr}/v1"),
            default_port: pop_addr.port(),
        }];
        let catalog = discover_local_ai_catalog_with_candidates(&candidates, None, None);
        assert_eq!(catalog.models.len(), 2);
        assert!(catalog
            .models
            .iter()
            .all(|m| !m.model.to_ascii_lowercase().contains("embed")));
        assert_eq!(
            catalog.active.as_ref().map(|ep| ep.model.as_str()),
            Some("qwen2.5-coder:7b")
        );
        assert!(!catalog.probe_diagnostics.is_empty());
        h_pop.join().unwrap();
    }

    #[test]
    fn normalizes_loopback_env_urls_and_rejects_remote_or_malformed_hosts() {
        assert_eq!(
            normalize_loopback_env_url("0.0.0.0:11434", 11434).as_deref(),
            Some("http://127.0.0.1:11434/v1")
        );
        assert_eq!(
            normalize_loopback_env_url(":11435", 11434).as_deref(),
            Some("http://127.0.0.1:11435/v1")
        );
        assert_eq!(
            normalize_loopback_env_url("http://127.0.0.1:1234", 1234).as_deref(),
            Some("http://127.0.0.1:1234/v1")
        );
        assert!(normalize_loopback_env_url("http://192.168.1.20:11434", 11434).is_none());
        assert!(normalize_loopback_env_url("https://api.openai.com/v1", 1234).is_none());
        assert!(resolve_loopback_http_url("http://127.0.0.1:11434/v1?x=1").is_err());
        assert!(resolve_loopback_http_url("http://127.0.0.1:11434/v1#frag").is_err());
        assert!(resolve_loopback_http_url("http://127.0.0.1:11434/v1\r\nX-Evil: 1").is_err());
        assert!(resolve_loopback_http_url("http://[::ffff:127.0.0.1]:11434/v1").is_err());
        assert!(resolve_loopback_http_url("http://[::ffff:192.168.1.1]:11434/v1").is_err());
        assert!(resolve_loopback_http_url("http://user@127.0.0.1:11434/v1").is_err());
        assert!(resolve_loopback_http_url("http://10.0.0.5:11434/v1").is_err());
        assert!(resolve_loopback_http_url("https://127.0.0.1:11434/v1").is_err());
        assert!(resolve_loopback_http_url("http://127.0.0.1:11434/v1").is_ok());
    }

    #[test]
    fn sanitizes_osc52_csi_and_control_bytes() {
        let dirty = "ok\x1b]52;c;ZXZpbA==\x07 \x1b[31mred\x1b[0m\x00\x08\r\nline2";
        assert_eq!(sanitize_untrusted_text(dirty, true), "ok red\nline2");
        assert_eq!(sanitize_untrusted_text(dirty, false), "ok red line2");
    }

    #[test]
    fn detects_complete_http_responses_without_waiting_for_eof() {
        assert!(http_response_is_complete(
            b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\n{\"a\""
        ));
        assert!(!http_response_is_complete(
            b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n{\"a\""
        ));
        assert!(http_response_is_complete(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{}\r\n0\r\n\r\n"
        ));
        assert!(http_response_is_complete(
            b"HTTP/1.1 200 OK\nTransfer-Encoding: chunked\n\n2\r\n{}\r\n0\r\n"
        ));
    }

    #[test]
    fn discovers_ollama_and_lmstudio_models_from_disk() {
        let base =
            std::env::temp_dir().join(format!("velm-ollama-manifests-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let manifests = base.join("manifests");
        let blobs = base.join("blobs");
        let llama_dir = manifests
            .join("registry.ollama.ai")
            .join("library")
            .join("llama3.2");
        let qwen_dir = manifests
            .join("registry.ollama.ai")
            .join("library")
            .join("qwen3.8");
        let ghost_dir = manifests
            .join("registry.ollama.ai")
            .join("library")
            .join("qwen3-ghost");
        std::fs::create_dir_all(&llama_dir).unwrap();
        std::fs::create_dir_all(&qwen_dir).unwrap();
        std::fs::create_dir_all(&ghost_dir).unwrap();
        std::fs::create_dir_all(&blobs).unwrap();

        let digest_ok = "sha256:abcdef0123456789";
        let digest_missing = "sha256:deadbeef00000000";
        std::fs::write(blobs.join("sha256-abcdef0123456789"), b"blob").unwrap();

        let valid_manifest = format!(
            r#"{{"config":{{"digest":"{digest_ok}"}},"layers":[{{"digest":"{digest_ok}"}}]}}"#
        );
        let ghost_manifest = format!(
            r#"{{"config":{{"digest":"{digest_ok}"}},"layers":[{{"digest":"{digest_missing}"}}]}}"#
        );
        std::fs::write(llama_dir.join("latest"), &valid_manifest).unwrap();
        std::fs::write(qwen_dir.join("7b"), &valid_manifest).unwrap();
        std::fs::write(ghost_dir.join("8b"), &ghost_manifest).unwrap();

        let models = discover_ollama_disk_models_in(&manifests);
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(
            models,
            vec!["llama3.2:latest".to_string(), "qwen3.8:7b".to_string()]
        );

        let lms = std::env::temp_dir().join(format!("velm-lms-gguf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&lms);
        let repo = lms.join("lmstudio-community").join("Qwen3.8-Coder-7B");
        let sharded = lms.join("local").join("Gemma-4");
        let mlx = lms.join("mlx-community").join("Inkling-2");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::create_dir_all(&sharded).unwrap();
        std::fs::create_dir_all(&mlx).unwrap();
        std::fs::write(repo.join("Qwen3.8-Coder-7B-Q4_K_M.gguf"), b"weights").unwrap();
        std::fs::write(repo.join("empty-deleted.gguf"), b"").unwrap();
        std::fs::write(repo.join("mmproj-model-f16.gguf"), b"vision").unwrap();
        std::fs::write(repo.join("partial.gguf.part"), b"tmp").unwrap();
        std::fs::write(sharded.join("Gemma-4-Q4_K_M-00001-of-00002.gguf"), b"w1").unwrap();
        std::fs::write(sharded.join("Gemma-4-Q4_K_M-00002-of-00002.gguf"), b"w2").unwrap();
        std::fs::write(mlx.join("config.json"), b"{}").unwrap();
        std::fs::write(mlx.join("model.safetensors"), b"tensor").unwrap();

        let lms_models = discover_lmstudio_disk_models_in(&lms);
        let _ = std::fs::remove_dir_all(&lms);
        assert_eq!(
            lms_models,
            vec![
                "Gemma-4-Q4_K_M".to_string(),
                "Qwen3.8-Coder-7B-Q4_K_M".to_string(),
                "mlx-community/Inkling-2".to_string(),
            ]
        );
    }

    #[test]
    fn streams_sse_chunks_strips_think_and_sanitizes_ansi() {
        let sse = concat!(
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"plan\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"<thi\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"nk>secret</think>Hola \\u001b]52;c;bad\\u0007\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"mundo\\n`ls`\"}}]}\n\n",
            "data: [DONE]\n\n"
        );
        let chunk_payload = format!("{:x}\r\n{}\r\n0\r\n\r\n", sse.len(), sse);
        let (addr, handle) = spawn_mock_router(
            1,
            Box::new(move |_| {
                (
                    "200 OK",
                    vec![
                        ("Content-Type", "text/event-stream"),
                        ("Transfer-Encoding", "chunked"),
                    ],
                    chunk_payload.as_bytes().to_vec(),
                )
            }),
        );
        let ep = LocalAiEndpoint {
            label: "Ollama".to_string(),
            base_url: format!("http://{addr}/v1"),
            addr,
            model: "qwen2.5-coder:7b".to_string(),
        };
        let cancel = AtomicBool::new(false);
        let mut out = String::new();
        let mut saw_thinking = false;
        stream_chat_completion(
            &ep,
            &[ChatApiMessage {
                role: "user".to_string(),
                content: "hola".to_string(),
            }],
            &cancel,
            |delta| out.push_str(delta),
            |thinking| {
                if thinking {
                    saw_thinking = true;
                }
            },
        )
        .unwrap();
        handle.join().unwrap();
        assert!(saw_thinking);
        assert_eq!(out, "Hola mundo\n`ls`");
    }

    #[test]
    fn streams_respect_cancellation_flag() {
        let (addr, handle) = spawn_mock_router(
            1,
            Box::new(|_| {
                std::thread::sleep(Duration::from_millis(400));
                (
                    "200 OK",
                    vec![("Content-Type", "text/event-stream")],
                    b"data: [DONE]\n\n".to_vec(),
                )
            }),
        );
        let ep = LocalAiEndpoint {
            label: "Ollama".to_string(),
            base_url: format!("http://{addr}/v1"),
            addr,
            model: "qwen".to_string(),
        };
        let cancel = AtomicBool::new(true);
        let res = stream_chat_completion(
            &ep,
            &[ChatApiMessage {
                role: "user".to_string(),
                content: "hola".to_string(),
            }],
            &cancel,
            |_| {},
            |_| {},
        );
        let _ = handle.join();
        assert!(res.is_err());
    }

    #[test]
    fn extracts_clean_command_stripping_think_and_prompts() {
        let raw = "<think>considering options</think>\n```powershell\nPS> Get-Process | Sort-Object WorkingSet -Descending\n```";
        assert_eq!(
            extract_clean_command(raw).as_deref(),
            Some("Get-Process | Sort-Object WorkingSet -Descending")
        );
        assert_eq!(extract_clean_command("NO_COMMAND"), None);
        assert_eq!(
            extract_clean_command("<think>unclosed reasoning only"),
            None
        );
    }

    #[test]
    fn parses_lmstudio_cli_json_custom_names_and_skips_embeddings() {
        let json = r#"[
            {"type":"llm","modelKey":"qwen3.8-instruct","displayName":"Qwen 3.8"},
            {"type":"llm","path":"custom/gemma-4-it"},
            {"type":"llm","id":"inkling-2"},
            {"type":"embedding","modelKey":"nomic-embed-text-v1.5"},
            {"type":"llm","modelKey":"bge-large-en-v1.5"}
        ]"#;
        assert_eq!(
            parse_lmstudio_cli_json(json),
            Some(vec![
                "qwen3.8-instruct".to_string(),
                "custom/gemma-4-it".to_string(),
                "inkling-2".to_string(),
            ])
        );
        assert_eq!(parse_lmstudio_cli_json("not json"), None);
    }

    #[test]
    fn recommends_models_by_ram_tier_and_scores_installed_models() {
        let low = recommended_download_models(Some(8));
        assert_eq!(low[0].ollama_tag, "qwen2.5-coder:3b");
        assert!(low[0].primary);

        let mid = recommended_download_models(Some(16));
        assert_eq!(mid[0].ollama_tag, "qwen2.5-coder:7b");
        assert!(mid[0].primary);

        let high = recommended_download_models(Some(32));
        assert_eq!(high[0].ollama_tag, "qwen2.5-coder:14b");
        assert!(high[0].primary);

        let installed = vec![
            LocalAiModelEntry {
                model: "inkling-2".to_string(),
                server_label: "LM Studio".to_string(),
                server_key: "lmstudio".to_string(),
                base_url: "http://127.0.0.1:1234/v1".to_string(),
                running: false,
            },
            LocalAiModelEntry {
                model: "qwen3.8-coder:7b".to_string(),
                server_label: "Ollama".to_string(),
                server_key: "ollama".to_string(),
                base_url: "http://127.0.0.1:11434/v1".to_string(),
                running: true,
            },
            LocalAiModelEntry {
                model: "nomic-embed-text".to_string(),
                server_label: "Ollama".to_string(),
                server_key: "ollama".to_string(),
                base_url: "http://127.0.0.1:11434/v1".to_string(),
                running: true,
            },
        ];
        assert_eq!(
            pick_recommended_installed_model(&installed, Some(16)).as_deref(),
            Some("qwen3.8-coder:7b")
        );
    }

    #[test]
    fn ollama_inline_completion_sends_think_false_to_api_chat() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut req_buf = Vec::new();
            let mut chunk = [0u8; 2048];
            let mut header_end = None;
            let mut expected_body = 0usize;
            loop {
                match stream.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        req_buf.extend_from_slice(&chunk[..n]);
                        if header_end.is_none() {
                            if let Some((pos, sep)) = find_header_end(&req_buf) {
                                header_end = Some(pos + sep);
                                let head = String::from_utf8_lossy(&req_buf[..pos]);
                                for line in head.lines().skip(1) {
                                    if let Some((k, v)) = line.split_once(':') {
                                        if k.trim().eq_ignore_ascii_case("content-length") {
                                            expected_body = v.trim().parse::<usize>().unwrap_or(0);
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(end) = header_end {
                            if req_buf.len() >= end + expected_body {
                                break;
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            let body = br#"{"message":{"content":"git status -sb"}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.write_all(body);
            let _ = stream.flush();
            let _ = stream.shutdown(std::net::Shutdown::Write);
            String::from_utf8_lossy(&req_buf).into_owned()
        });

        let ep = LocalAiEndpoint {
            label: "Ollama".to_string(),
            base_url: format!("http://{addr}/v1"),
            addr,
            model: "qwen3.8".to_string(),
        };
        let cmd =
            request_inline_completion(&ep, "Linux bash", Some("/tmp"), "git st", false).unwrap();
        let captured = handle.join().unwrap();
        assert_eq!(cmd.as_deref(), Some("git status -sb"));
        assert!(captured.starts_with("POST /api/chat HTTP/1.1"));
        assert!(captured.contains("\"think\":false"));
    }
}
