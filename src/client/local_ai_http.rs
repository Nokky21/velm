use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

const PROBE_CONNECT_TIMEOUT: Duration = Duration::from_millis(450);
const PROBE_READ_TIMEOUT: Duration = Duration::from_millis(1500);
const COMPLETE_CONNECT_TIMEOUT: Duration = Duration::from_millis(900);
const COMPLETE_READ_TIMEOUT: Duration = Duration::from_secs(12);
const MAX_HTTP_RESPONSE_BYTES: usize = 512 * 1024;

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
    pub server_without_models: Option<(String, String)>,
    pub probed_summary: Vec<String>,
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

pub(crate) fn default_candidates() -> Vec<ProbeCandidateSpec> {
    let mut specs = Vec::new();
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
                label: "Local AI".to_string(),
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
            label: "Jan".to_string(),
            base_url: "http://127.0.0.1:1337/v1".to_string(),
            default_port: 1337,
        },
    ]);
    specs
}

pub(crate) fn normalize_loopback_env_url(raw: &str, default_port: u16) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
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

pub(crate) fn resolve_loopback_http_url(
    raw_url: &str,
) -> Result<(SocketAddr, String, String), String> {
    let trimmed = raw_url.trim().trim_end_matches('/');
    let after_scheme = trimmed
        .strip_prefix("http://")
        .ok_or_else(|| "solo se permite http:// loopback para IA local".to_string())?;
    let (authority, path_raw) = match after_scheme.find('/') {
        Some(idx) => (&after_scheme[..idx], &after_scheme[idx..]),
        None => (after_scheme, ""),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err("autoridad URL inválida".to_string());
    }
    let (host, port) = parse_host_port(authority)
        .ok_or_else(|| "puerto o host inválido en URL de IA local".to_string())?;

    let addr = if host.eq_ignore_ascii_case("localhost") {
        let resolved: Vec<SocketAddr> = (host, port)
            .to_socket_addrs()
            .map_err(|_| "no se pudo resolver localhost".to_string())?
            .collect();
        if resolved.is_empty() || !resolved.iter().all(|a| a.ip().is_loopback()) {
            return Err("localhost resolvió fuera de loopback".to_string());
        }
        resolved
            .iter()
            .copied()
            .find(|a| a.is_ipv4())
            .unwrap_or(resolved[0])
    } else if host.starts_with('[') && host.ends_with(']') {
        let inner = &host[1..host.len() - 1];
        let ip: Ipv6Addr = inner
            .parse()
            .map_err(|_| "dirección IPv6 inválida".to_string())?;
        if !ip.is_loopback() {
            return Err("la IA local solo acepta direcciones loopback".to_string());
        }
        SocketAddr::new(IpAddr::V6(ip), port)
    } else {
        let ip: IpAddr = host
            .parse()
            .map_err(|_| "solo se permiten direcciones IP loopback locales".to_string())?;
        if !ip.is_loopback() {
            return Err("la IA local solo acepta direcciones loopback".to_string());
        }
        SocketAddr::new(ip, port)
    };

    let base_path = if path_raw.is_empty() {
        "/v1".to_string()
    } else {
        let clean = path_raw.trim_end_matches('/');
        if clean.ends_with("/v1") {
            clean.to_string()
        } else {
            format!("{clean}/v1")
        }
    };
    let normalized_url = format!("http://{authority}{base_path}");
    Ok((addr, authority.to_string(), normalized_url))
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
    if base_url.contains(":11434") {
        return "Ollama".to_string();
    }
    if base_url.contains(":1234") {
        return "LM Studio".to_string();
    }
    if base_url.contains(":8080") {
        return "llama.cpp".to_string();
    }
    if base_url.contains(":1337") {
        return "Jan".to_string();
    }
    match configured_server.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("ollama") => "Ollama".to_string(),
        Some("lmstudio") => "LM Studio".to_string(),
        Some("llamacpp") => "llama.cpp".to_string(),
        Some("openai-compatible") => "Local AI".to_string(),
        _ => default_label.to_string(),
    }
}

pub(crate) fn server_key_for_label(label: &str) -> String {
    match label.to_ascii_lowercase().as_str() {
        "ollama" => "ollama".to_string(),
        "lm studio" | "lmstudio" => "lmstudio".to_string(),
        "llama.cpp" | "llamacpp" => "llamacpp".to_string(),
        _ => "openai-compatible".to_string(),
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
            candidates.sort_by_key(|c| u8::from(c.default_port != 8080));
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

    // Also include Ollama models pulled on disk even if `ollama serve` is not running yet.
    let disk_models = discover_ollama_disk_models();
    for model in disk_models {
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
}

fn probe_single_candidate(
    candidate: &ProbeCandidateSpec,
    configured_server: Option<&str>,
) -> Option<SingleCandidateProbe> {
    let (addr, host_header, normalized_url) =
        resolve_loopback_http_url(&candidate.base_url).ok()?;
    let label = infer_server_label(configured_server, &normalized_url, &candidate.label);
    let server_key = server_key_for_label(&label);
    let base_path = base_path_from_url(&normalized_url);
    let models_path = format!("{base_path}/models");
    let is_ollama_port = addr.port() == 11434 || server_key == "ollama";
    let is_lmstudio_port = addr.port() == 1234 || server_key == "lmstudio";

    let mut responded = false;
    let mut models = Vec::new();

    match http_get_json(
        &addr,
        &host_header,
        &models_path,
        PROBE_CONNECT_TIMEOUT,
        PROBE_READ_TIMEOUT,
    ) {
        Ok((status, body)) if (200..300).contains(&status) => {
            responded = true;
            models = parse_v1_models_list(&body);
            if models.is_empty() && is_ollama_port {
                if let Ok((tag_status, tag_body)) = http_get_json(
                    &addr,
                    &host_header,
                    "/api/tags",
                    PROBE_CONNECT_TIMEOUT,
                    PROBE_READ_TIMEOUT,
                ) {
                    if (200..300).contains(&tag_status) {
                        models = parse_ollama_tags_list(&tag_body);
                    }
                }
            }
            if is_lmstudio_port {
                if let Ok((v0_status, v0_body)) = http_get_json(
                    &addr,
                    &host_header,
                    "/api/v0/models",
                    PROBE_CONNECT_TIMEOUT,
                    PROBE_READ_TIMEOUT,
                ) {
                    if (200..300).contains(&v0_status) {
                        let prioritized = parse_lmstudio_v0_models(&v0_body);
                        if !prioritized.is_empty() {
                            let mut merged = prioritized;
                            for m in models {
                                if !merged.iter().any(|p| p.eq_ignore_ascii_case(&m)) {
                                    merged.push(m);
                                }
                            }
                            models = merged;
                        }
                    }
                }
            }
        }
        Ok((status, _)) if status >= 400 && is_ollama_port => {
            if let Ok((tag_status, tag_body)) = http_get_json(
                &addr,
                &host_header,
                "/api/tags",
                PROBE_CONNECT_TIMEOUT,
                PROBE_READ_TIMEOUT,
            ) {
                if (200..300).contains(&tag_status) {
                    responded = true;
                    models = parse_ollama_tags_list(&tag_body);
                }
            }
        }
        _ => {}
    }

    Some(SingleCandidateProbe {
        label,
        server_key,
        base_url: normalized_url,
        addr,
        responded,
        models,
    })
}

pub(crate) fn discover_local_ai_catalog_with_candidates(
    candidates: &[ProbeCandidateSpec],
    preferred_model: Option<&str>,
    configured_server: Option<&str>,
) -> LocalAiCatalog {
    // Deduplicate by resolved (SocketAddr, base_path) preserving priority order.
    let mut seen_addrs: HashSet<(SocketAddr, String)> = HashSet::new();
    let mut unique_candidates: Vec<&ProbeCandidateSpec> = Vec::new();
    for candidate in candidates {
        let Ok((addr, _, normalized)) = resolve_loopback_http_url(&candidate.base_url) else {
            continue;
        };
        let key = (addr, base_path_from_url(&normalized));
        if seen_addrs.insert(key) {
            unique_candidates.push(candidate);
        }
    }

    // Probe all local loopback endpoints in parallel so closed Windows ports never block live ones.
    let probes: Vec<Option<SingleCandidateProbe>> = std::thread::scope(|scope| {
        let handles: Vec<_> = unique_candidates
            .iter()
            .map(|candidate| {
                scope.spawn(move || probe_single_candidate(candidate, configured_server))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().ok().flatten())
            .collect()
    });

    let mut catalog = LocalAiCatalog::default();
    let mut seen_models: HashSet<(String, String)> = HashSet::new();
    let mut seen_summary_ports: HashSet<(String, u16)> = HashSet::new();
    let mut ready_endpoints: Vec<(SingleCandidateProbe, String)> = Vec::new();

    for probe in probes.into_iter().flatten() {
        if probe.responded {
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
    if let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
    {
        roots.push(
            PathBuf::from(home)
                .join(".ollama")
                .join("models")
                .join("manifests"),
        );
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
            let ns_name = ns.file_name().to_string_lossy().into_owned();
            let Ok(repos) = std::fs::read_dir(&ns_path) else {
                continue;
            };
            for repo in repos.flatten() {
                let repo_path = repo.path();
                if !repo_path.is_dir() {
                    continue;
                }
                let repo_name = repo.file_name().to_string_lossy().into_owned();
                let Ok(tags) = std::fs::read_dir(&repo_path) else {
                    continue;
                };
                for tag in tags.flatten() {
                    if !tag.path().is_file() {
                        continue;
                    }
                    let tag_name = tag.file_name().to_string_lossy().into_owned();
                    let full = if ns_name == "library" {
                        format!("{repo_name}:{tag_name}")
                    } else {
                        format!("{ns_name}/{repo_name}:{tag_name}")
                    };
                    out.push(full);
                }
            }
        }
    }
    out.sort();
    out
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
    if let Some(chat_model) = models.iter().find(|m| {
        let lower = m.to_ascii_lowercase();
        !lower.contains("embed") && !lower.contains("bge-") && !lower.contains("rerank")
    }) {
        return Some(chat_model.clone());
    }
    models.first().cloned()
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
                .or_else(|| item.get("name"))
                .or_else(|| item.get("model"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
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
        let Some(id) = item
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let is_loaded = item
            .get("state")
            .and_then(|v| v.as_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("loaded"));
        if is_loaded {
            loaded.push(id.to_string());
        } else {
            others.push(id.to_string());
        }
    }
    loaded.extend(others);
    loaded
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
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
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
    if !endpoint.addr.ip().is_loopback() {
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

    let payload = serde_json::json!({
        "model": endpoint.model,
        "stream": false,
        "temperature": 0.0,
        "max_tokens": 220,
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
        return Err(format!("el servidor local devolvió HTTP {status}"));
    }

    let json: serde_json::Value = serde_json::from_slice(&body)
        .map_err(|e| format!("respuesta JSON inválida del modelo local: {e}"))?;
    let content = json
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|v| v.as_str())
        .or_else(|| json.get("response").and_then(|v| v.as_str()))
        .unwrap_or_default();

    Ok(extract_clean_command(content))
}

pub(crate) fn extract_clean_command(raw: &str) -> Option<String> {
    let without_think = strip_think_blocks(raw);
    let trimmed = without_think.trim();
    if trimmed.is_empty() || trimmed.contains("NO_COMMAND") {
        return None;
    }

    let candidate = if let Some(block) = extract_first_code_block(trimmed) {
        block
    } else if !trimmed.contains('\n') {
        trimmed.to_string()
    } else {
        // Multi-line prose without fences: pick first non-empty line only if there's 1 real line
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

    if cleaned.is_empty() || cleaned.eq_ignore_ascii_case("NO_COMMAND") {
        None
    } else {
        Some(cleaned)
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
        .map_err(|e| format!("error enviando petición HTTP local: {e}"))?;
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
    let Some(header_end) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return false;
    };
    let headers_str = String::from_utf8_lossy(&raw[..header_end]);
    let body = &raw[header_end + 4..];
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
        return body.starts_with(b"0\r\n\r\n") || body.windows(7).any(|w| w == b"\r\n0\r\n\r\n");
    }
    if let Some(len) = content_length {
        return body.len() >= len;
    }
    false
}

pub(crate) fn decode_http_response(raw: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let header_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "respuesta HTTP incompleta del servidor local".to_string())?;
    let headers_str = String::from_utf8_lossy(&raw[..header_end]);
    let mut lines = headers_str.lines();
    let status_line = lines.next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("estado HTTP inválido: {status_line}"))?;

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

    let body_raw = &raw[header_end + 4..];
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
        let Some(rel_crlf) = raw[pos..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = String::from_utf8_lossy(&raw[pos..pos + rel_crlf]);
        let hex_part = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(hex_part, 16)
            .map_err(|_| "tamaño de chunk HTTP inválido".to_string())?;
        pos += rel_crlf + 2;
        if size == 0 {
            break;
        }
        let end = pos.saturating_add(size).min(raw.len());
        out.extend_from_slice(&raw[pos..end]);
        pos = end;
        if raw.get(pos..pos + 2) == Some(b"\r\n") {
            pos += 2;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    type MockHttpResponse = (&'static str, Vec<(&'static str, &'static str)>, String);

    fn spawn_mock_http(responses: Vec<MockHttpResponse>) -> (SocketAddr, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            for (status, headers, body) in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req_buf = [0u8; 2048];
                let _ = stream.read(&mut req_buf);
                let mut header_str = format!("HTTP/1.1 {status}\r\n");
                for (k, v) in headers {
                    header_str.push_str(&format!("{k}: {v}\r\n"));
                }
                header_str.push_str("Connection: close\r\n\r\n");
                let _ = stream.write_all(header_str.as_bytes());
                let _ = stream.write_all(body.as_bytes());
                let _ = stream.flush();
            }
        });
        (addr, handle)
    }

    #[test]
    fn decodes_content_length_and_chunked_http_responses() {
        let plain = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhelloextra";
        let (st1, b1) = decode_http_response(plain).unwrap();
        assert_eq!(st1, 200);
        assert_eq!(b1, b"hello");

        let chunked =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        let (st2, b2) = decode_http_response(chunked).unwrap();
        assert_eq!(st2, 200);
        assert_eq!(b2, b"hello world");
    }

    #[test]
    fn probes_empty_vs_populated_servers_and_skips_embedding_models() {
        let (empty_addr, h_empty) = spawn_mock_http(vec![
            (
                "200 OK",
                vec![("Content-Type", "application/json")],
                r#"{"data":[]}"#.to_string(),
            ),
            (
                "200 OK",
                vec![("Content-Type", "application/json")],
                r#"{"models":[]}"#.to_string(),
            ),
        ]);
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

        let (empty2_addr, h_e2) = spawn_mock_http(vec![
            (
                "200 OK",
                vec![("Content-Type", "application/json")],
                r#"{"data":[]}"#.to_string(),
            ),
            (
                "200 OK",
                vec![("Content-Type", "application/json")],
                r#"{"models":[]}"#.to_string(),
            ),
        ]);
        let (pop_addr, h_pop) = spawn_mock_http(vec![
            (
                "200 OK",
                vec![("Content-Type", "application/json")],
                r#"{"data":[{"id":"nomic-embed-text:latest"},{"id":"qwen2.5-coder:7b"}]}"#
                    .to_string(),
            ),
            (
                "404 Not Found",
                vec![("Content-Type", "application/json")],
                r#"{"error":"not found"}"#.to_string(),
            ),
        ]);
        let candidates = vec![
            ProbeCandidateSpec {
                label: "Ollama".to_string(),
                base_url: format!("http://{empty2_addr}/v1"),
                default_port: empty2_addr.port(),
            },
            ProbeCandidateSpec {
                label: "LM Studio".to_string(),
                base_url: format!("http://{pop_addr}/v1"),
                default_port: pop_addr.port(),
            },
        ];
        let catalog = discover_local_ai_catalog_with_candidates(&candidates, None, None);
        assert_eq!(catalog.models.len(), 2);
        assert_eq!(
            catalog.active.as_ref().map(|ep| ep.model.as_str()),
            Some("qwen2.5-coder:7b")
        );
        h_e2.join().unwrap();
        h_pop.join().unwrap();
    }

    #[test]
    fn normalizes_loopback_env_urls_and_rejects_remote_hosts() {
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
    }

    #[test]
    fn discovers_ollama_models_from_disk_manifests() {
        let base =
            std::env::temp_dir().join(format!("velm-ollama-manifests-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let llama_dir = base
            .join("registry.ollama.ai")
            .join("library")
            .join("llama3.2");
        let qwen_dir = base
            .join("registry.ollama.ai")
            .join("library")
            .join("qwen2.5-coder");
        std::fs::create_dir_all(&llama_dir).unwrap();
        std::fs::create_dir_all(&qwen_dir).unwrap();
        std::fs::write(llama_dir.join("latest"), "{}").unwrap();
        std::fs::write(qwen_dir.join("7b"), "{}").unwrap();

        let models = discover_ollama_disk_models_in(&base);
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(
            models,
            vec![
                "llama3.2:latest".to_string(),
                "qwen2.5-coder:7b".to_string()
            ]
        );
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
    fn rejects_non_loopback_hosts() {
        assert!(resolve_loopback_http_url("http://10.0.0.5:11434/v1").is_err());
        assert!(resolve_loopback_http_url("https://127.0.0.1:11434/v1").is_err());
        assert!(resolve_loopback_http_url("http://127.0.0.1:11434/v1").is_ok());
    }
}
