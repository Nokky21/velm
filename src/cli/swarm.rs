use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::api::schema::{
    EmptyParams, Method, PaneRenameParams, PaneSendInputParams, PaneSplitParams, Request,
    SplitDirection, TabCreateParams, WorkspaceCloseParams, WorkspaceCreateParams,
};

const SWARM_PREFIX: &str = "swarm";
const ALLOWED_SWARM_CLIS: &[&str] = &[
    "auto",
    "agy",
    "antigravity",
    "antigravity-cli",
    "claude",
    "claude-code",
    "codex",
    "opencode",
    "ollama",
    "none",
    "shell",
];

fn validate_swarm_cli(raw: &str) -> Result<String, String> {
    let normalized = raw.trim().to_ascii_lowercase();
    if ALLOWED_SWARM_CLIS.contains(&normalized.as_str()) {
        Ok(normalized)
    } else {
        Err(format!(
            "CLI desconocido '{raw}'. Usa: auto, agy, claude, codex, opencode, ollama o shell"
        ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SwarmPreset {
    Dev,
    Audit,
    Research,
}

impl SwarmPreset {
    pub(crate) fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "dev" | "build" | "desarrollo" => Ok(Self::Dev),
            "audit" | "auditoria" | "security" => Ok(Self::Audit),
            "research" | "investigacion" | "explore" => Ok(Self::Research),
            other => Err(format!(
                "preset desconocido '{other}' (usa: dev, audit o research)"
            )),
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Audit => "audit",
            Self::Research => "research",
        }
    }

    pub(crate) fn worker_roles(self, total_agents: usize) -> Vec<(&'static str, &'static str)> {
        let workers = total_agents.saturating_sub(1).clamp(1, 3);
        let all: [(&str, &str); 3] = match self {
            Self::Dev => [
                (
                    "implementador",
                    "Implementa los cambios de código de forma limpia y modular",
                ),
                (
                    "revisor-tests",
                    "Escribe y ejecuta tests, revisa edge cases y regresiones",
                ),
                (
                    "docs-ux",
                    "Actualiza documentación, textos de interfaz y limpieza final",
                ),
            ],
            Self::Audit => [
                (
                    "arquitectura",
                    "Revisa diseño, acoplamiento, rendimiento y mantenibilidad",
                ),
                (
                    "seguridad",
                    "Audita permisos, entradas no confiables, secretos y privacidad",
                ),
                (
                    "tests-ci",
                    "Detecta huecos de cobertura y valida CI multiplataforma",
                ),
            ],
            Self::Research => [
                (
                    "explorador-a",
                    "Analiza el código actual y mapea dependencias y puntos clave",
                ),
                (
                    "explorador-b",
                    "Compara alternativas técnicas, riesgos y trade-offs",
                ),
                ("sintesis", "Consolida hallazgos y propone plan ejecutable"),
            ],
        };
        all.into_iter().take(workers).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SwarmPlan {
    pub(crate) goal: String,
    pub(crate) preset: SwarmPreset,
    pub(crate) agents: usize,
    pub(crate) cli: String,
    pub(crate) worktrees: bool,
    pub(crate) open_tokens: bool,
    pub(crate) assume_yes: bool,
}

pub(super) fn run_swarm_command(args: &[String]) -> io::Result<i32> {
    if args.is_empty()
        || matches!(
            args.first().map(String::as_str),
            Some("-h" | "--help" | "help")
        )
    {
        print_help();
        return Ok(0);
    }

    match args[0].as_str() {
        "status" => return run_swarm_status(),
        "stop" => return run_swarm_stop(),
        _ => {}
    }

    let plan = match parse_swarm_args(args) {
        Ok(plan) => plan,
        Err(err) => {
            eprintln!("error: {err}");
            eprintln!("usa `velm swarm --help` para ver opciones.");
            return Ok(2);
        }
    };

    let resolved = resolve_agent_cli(&plan.cli);
    print_consumption_warning(&plan, resolved.command.as_deref());
    if let Some(note) = resolved.note.as_deref() {
        println!("[info] {note}\n");
    }

    if !plan.assume_yes {
        let mut stdin = io::stdin().lock();
        let mut stdout = io::stdout();
        write!(
            stdout,
            "¿Confirmas que entiendes el mayor consumo y quieres lanzar el enjambre? [s/N]: "
        )?;
        stdout.flush()?;
        let mut line = String::new();
        let _ = stdin.read_line(&mut line)?;
        let ans = line.trim().to_ascii_lowercase();
        if !matches!(ans.as_str(), "s" | "si" | "sí" | "y" | "yes") {
            println!("Enjambre cancelado.");
            return Ok(0);
        }
    }

    launch_swarm(&plan, resolved.command.as_deref())
}

pub(crate) fn parse_swarm_args(args: &[String]) -> Result<SwarmPlan, String> {
    let mut preset = SwarmPreset::Dev;
    let mut agents: usize = 2;
    let mut cli = String::from("auto");
    let mut worktrees = true;
    let mut open_tokens = true;
    let mut assume_yes = false;
    let mut goal_parts: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--preset" => {
                let Some(val) = args.get(i + 1) else {
                    return Err("falta valor tras --preset (dev | audit | research)".into());
                };
                preset = SwarmPreset::parse(val)?;
                i += 2;
            }
            "--agents" | "-n" => {
                let Some(val) = args.get(i + 1) else {
                    return Err("falta número tras --agents (2..=4)".into());
                };
                let parsed: usize = val
                    .parse()
                    .map_err(|_| format!("valor inválido para --agents: '{val}'"))?;
                if !(2..=4).contains(&parsed) {
                    return Err(format!(
                        "--agents debe estar entre 2 y 4 (recibido: {parsed})"
                    ));
                }
                agents = parsed;
                i += 2;
            }
            "--cli" | "--agent" => {
                let Some(val) = args.get(i + 1) else {
                    return Err(
                        "falta valor tras --cli (auto|claude|agy|codex|opencode|ollama|shell)"
                            .into(),
                    );
                };
                cli = validate_swarm_cli(val)?;
                i += 2;
            }
            "--worktrees" => {
                worktrees = true;
                i += 1;
            }
            "--no-worktrees" => {
                worktrees = false;
                i += 1;
            }
            "--no-tokens" => {
                open_tokens = false;
                i += 1;
            }
            "--yes" | "-y" => {
                assume_yes = true;
                i += 1;
            }
            other if other.starts_with('-') => {
                return Err(format!("opción desconocida: {other}"));
            }
            text => {
                goal_parts.push(text.to_string());
                i += 1;
            }
        }
    }

    let goal = if goal_parts.is_empty() {
        "Coordinar sesión multi-agente en este proyecto".to_string()
    } else {
        goal_parts.join(" ")
    };

    Ok(SwarmPlan {
        goal,
        preset,
        agents,
        cli,
        worktrees,
        open_tokens,
        assume_yes,
    })
}

pub(crate) fn format_consumption_summary(plan: &SwarmPlan, resolved_cli: Option<&str>) -> String {
    let cli_label = resolved_cli.unwrap_or("shell listo (sin CLI de agente instalado)");
    let is_local_free = cli_label.contains("ollama") || cli_label.starts_with("lms");
    let cost_note = if is_local_free {
        "Modelo local ($0 API, pero mayor uso de RAM/GPU/CPU en paralelo)"
    } else {
        "API/cuota en paralelo: consumo aproximado 2×–4× superior al uso individual"
    };
    let roles = plan.preset.worker_roles(plan.agents);
    let role_names: Vec<&str> = std::iter::once("orquestador")
        .chain(roles.iter().map(|(name, _)| *name))
        .collect();

    format!(
        "[AVISO] CONSUMO ELEVADO - MODO ENJAMBRE (ORQUESTADOR)\n\
         ------------------------------------------------------------------\n\
         Objetivo:     {}\n\
         Preset:       {}\n\
         Agentes:      {} en paralelo ({})\n\
         Motor CLI:    {}\n\
         Worktrees:    {}\n\
         Impacto:      {}\n\
         Freno rapido: velm swarm stop\n\
         ------------------------------------------------------------------",
        plan.goal,
        plan.preset.as_str(),
        plan.agents,
        role_names.join(" + "),
        cli_label,
        if plan.worktrees {
            "aislados por worker (si es repo Git)"
        } else {
            "desactivado (carpeta compartida)"
        },
        cost_note
    )
}

fn print_consumption_warning(plan: &SwarmPlan, resolved_cli: Option<&str>) {
    println!("\n{}\n", format_consumption_summary(plan, resolved_cli));
}

fn launch_swarm(plan: &SwarmPlan, resolved_cli: Option<&str>) -> io::Result<i32> {
    let cwd = std::env::current_dir()?;
    let short_goal: String = plan.goal.chars().take(24).collect();
    let ws_label = format!("{SWARM_PREFIX}: {short_goal}");

    let created = match super::send_request(&Request {
        id: "cli:swarm:workspace-create".into(),
        method: Method::WorkspaceCreate(WorkspaceCreateParams {
            source_workspace_id: None,
            cwd: Some(cwd.to_string_lossy().into_owned()),
            focus: true,
            label: Some(ws_label.clone()),
            env: HashMap::new(),
        }),
    }) {
        Ok(resp) => resp,
        Err(err) => {
            if !super::server_not_running_was_reported(&err) {
                eprintln!(
                    "No se pudo conectar al servidor de velm ({err}). Abre primero `velm` y lanza el enjambre con Ctrl+O → [s] o Ctrl+K → enjambre."
                );
            }
            return Ok(1);
        }
    };

    if created.get("error").is_some() {
        eprintln!("No se pudo crear el workspace de enjambre (¿está velm abierto?): {created}");
        return Ok(1);
    }

    let workspace_id = created["result"]["workspace"]["workspace_id"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let orchestrator_pane_id = created["result"]["root_pane"]["pane_id"]
        .as_str()
        .unwrap_or_default()
        .to_string();

    if workspace_id.is_empty() || orchestrator_pane_id.is_empty() {
        eprintln!("Respuesta inesperada creando el workspace de enjambre: {created}");
        return Ok(1);
    }

    let _ = super::send_request(&Request {
        id: "cli:swarm:rename-orch".into(),
        method: Method::PaneRename(PaneRenameParams {
            pane_id: orchestrator_pane_id.clone(),
            label: Some("orquestador".into()),
        }),
    });

    let roles = plan.preset.worker_roles(plan.agents);
    let is_git = is_git_repo(&cwd);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut worker_panes: Vec<(String, String, PathBuf)> = Vec::new();
    let mut prev_right_pane: Option<String> = None;

    for (idx, (role_name, role_desc)) in roles.iter().enumerate() {
        let worker_cwd = if plan.worktrees && is_git {
            create_swarm_worktree(&cwd, role_name, stamp).unwrap_or_else(|| cwd.clone())
        } else {
            cwd.clone()
        };

        let (target_pane_id, direction, ratio) = match &prev_right_pane {
            None => (orchestrator_pane_id.clone(), SplitDirection::Right, 0.54),
            Some(prev) => (prev.clone(), SplitDirection::Down, 0.50),
        };

        let split_res = super::send_request(&Request {
            id: format!("cli:swarm:split-{idx}"),
            method: Method::PaneSplit(PaneSplitParams {
                workspace_id: Some(workspace_id.clone()),
                target_pane_id: Some(target_pane_id),
                direction,
                ratio: Some(ratio),
                cwd: Some(worker_cwd.to_string_lossy().into_owned()),
                focus: false,
                right_click: Default::default(),
                env: HashMap::new(),
            }),
        })?;

        if let Some(pane_id) = split_res["result"]["pane"]["pane_id"].as_str() {
            let pid = pane_id.to_string();
            let _ = super::send_request(&Request {
                id: format!("cli:swarm:rename-worker-{idx}"),
                method: Method::PaneRename(PaneRenameParams {
                    pane_id: pid.clone(),
                    label: Some((*role_name).to_string()),
                }),
            });

            #[cfg(windows)]
            std::thread::sleep(std::time::Duration::from_millis(220));

            let worker_cmd =
                build_worker_launch_command(role_name, role_desc, &plan.goal, resolved_cli);
            let _ = super::send_request(&Request {
                id: format!("cli:swarm:start-worker-{idx}"),
                method: Method::PaneSendInput(PaneSendInputParams {
                    pane_id: pid.clone(),
                    text: worker_cmd,
                    keys: vec!["Enter".to_string()],
                }),
            });

            prev_right_pane = Some(pid.clone());
            worker_panes.push(((*role_name).to_string(), pid, worker_cwd));
        }
    }

    #[cfg(windows)]
    std::thread::sleep(std::time::Duration::from_millis(180));

    let orch_cmd = build_orchestrator_launch_command(&plan.goal, &worker_panes, resolved_cli);
    let _ = super::send_request(&Request {
        id: "cli:swarm:start-orch".into(),
        method: Method::PaneSendInput(PaneSendInputParams {
            pane_id: orchestrator_pane_id.clone(),
            text: orch_cmd,
            keys: vec!["Enter".to_string()],
        }),
    });

    if plan.open_tokens && crate::integration::resolve_agent_executable(&["term-claude"]).is_some()
    {
        if let Ok(tab_res) = super::send_request(&Request {
            id: "cli:swarm:tokens-tab".into(),
            method: Method::TabCreate(TabCreateParams {
                workspace_id: Some(workspace_id.clone()),
                cwd: Some(cwd.to_string_lossy().into_owned()),
                focus: false,
                label: Some("tokens-swarm".to_string()),
                env: HashMap::new(),
            }),
        }) {
            if let Some(tab_pane_id) = tab_res["result"]["root_pane"]["pane_id"].as_str() {
                let _ = super::send_request(&Request {
                    id: "cli:swarm:tokens-run".into(),
                    method: Method::PaneSendInput(PaneSendInputParams {
                        pane_id: tab_pane_id.to_string(),
                        text: "term-claude".to_string(),
                        keys: vec!["Enter".to_string()],
                    }),
                });
            }
        }
    }

    println!("[ok] Enjambre lanzado en workspace '{ws_label}' ({workspace_id})");
    println!("  Orquestador: {orchestrator_pane_id}");
    for (role, pid, path) in &worker_panes {
        println!("  Worker [{role}]: {pid}  ({})", path.display());
    }
    println!("  Monitor de consumo: pestaña 'tokens-swarm' (o Ctrl+K -> tokens)");
    println!("  Detener todo el enjambre: velm swarm stop");
    Ok(0)
}

fn run_swarm_status() -> io::Result<i32> {
    let ws_res = super::send_request(&Request {
        id: "cli:swarm:status-ws".into(),
        method: Method::WorkspaceList(EmptyParams::default()),
    })?;
    if ws_res.get("error").is_some() {
        eprintln!("{ws_res}");
        return Ok(1);
    }

    let empty_vec = Vec::new();
    let workspaces = ws_res["result"]["workspaces"]
        .as_array()
        .unwrap_or(&empty_vec);
    let swarms: Vec<&serde_json::Value> = workspaces
        .iter()
        .filter(|ws| {
            ws["label"]
                .as_str()
                .is_some_and(|l| l.starts_with(SWARM_PREFIX) || l.contains("swarm"))
        })
        .collect();

    if swarms.is_empty() {
        println!("No hay ningún enjambre activo ahora mismo.");
        println!("Lanza uno con: velm swarm \"tu objetivo\"  (o Ctrl+K -> enjambre)");
        return Ok(0);
    }

    println!("Enjambres activos ({}):", swarms.len());
    for ws in swarms {
        let id = ws["workspace_id"].as_str().unwrap_or("?");
        let label = ws["label"].as_str().unwrap_or("swarm");
        println!("  - {label}  ({id})");
    }
    println!("Para detener todos los enjambres: velm swarm stop");
    Ok(0)
}

fn run_swarm_stop() -> io::Result<i32> {
    let ws_res = super::send_request(&Request {
        id: "cli:swarm:stop-list".into(),
        method: Method::WorkspaceList(EmptyParams::default()),
    })?;
    if ws_res.get("error").is_some() {
        eprintln!("{ws_res}");
        return Ok(1);
    }

    let empty_vec = Vec::new();
    let workspaces = ws_res["result"]["workspaces"]
        .as_array()
        .unwrap_or(&empty_vec);

    let mut closed = 0usize;
    for ws in workspaces {
        let label = ws["label"].as_str().unwrap_or_default();
        if label.starts_with(SWARM_PREFIX) || label.contains("swarm") {
            if let Some(ws_id) = ws["workspace_id"].as_str() {
                let res = super::send_request(&Request {
                    id: format!("cli:swarm:stop-{closed}"),
                    method: Method::WorkspaceClose(WorkspaceCloseParams {
                        workspace_id: ws_id.to_string(),
                        close_group: false,
                    }),
                })?;
                if res.get("error").is_none() {
                    closed += 1;
                    println!("[ok] Enjambre detenido: {label} ({ws_id})");
                }
            }
        }
    }

    if closed == 0 {
        println!("No había ningún enjambre activo para detener.");
    }
    Ok(0)
}

pub(crate) fn build_worker_launch_command(
    role_name: &str,
    role_desc: &str,
    goal: &str,
    resolved_cli: Option<&str>,
) -> String {
    // Use `;` instead of `&&` so the command runs cleanly in Windows PowerShell 5.1, pwsh 7, bash, and zsh.
    let banner = format!(
        "echo \"[velm swarm - worker: {}] {} | Objetivo: {}\"",
        sanitize_for_echo(role_name),
        sanitize_for_echo(role_desc),
        sanitize_for_echo(goal)
    );
    match resolved_cli {
        Some(cli) => format!("{banner} ; {cli}"),
        None => banner,
    }
}

pub(crate) fn build_orchestrator_launch_command(
    goal: &str,
    workers: &[(String, String, PathBuf)],
    resolved_cli: Option<&str>,
) -> String {
    let worker_summary = workers
        .iter()
        .map(|(role, pid, _)| format!("{}={}", sanitize_for_echo(role), sanitize_for_echo(pid)))
        .collect::<Vec<_>>()
        .join(", ");
    let banner = format!(
        "echo \"[velm swarm - ORQUESTADOR] Objetivo: {} | Workers: {worker_summary} | Usa: velm agent prompt <pane_id> <mensaje> | velm agent read <pane_id> | velm swarm stop\"",
        sanitize_for_echo(goal)
    );
    match resolved_cli {
        Some(cli) => format!("{banner} ; {cli}"),
        None => banner,
    }
}

pub(crate) fn sanitize_for_echo(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            // Skip ANSI CSI / OSC escape sequences completely.
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for nc in chars.by_ref() {
                        if ('@'..='~').contains(&nc) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    let mut prev_esc = false;
                    for nc in chars.by_ref() {
                        if nc == '\x07' || (prev_esc && nc == '\\') {
                            break;
                        }
                        prev_esc = nc == '\x1b';
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
            continue;
        }
        if c.is_control() {
            continue;
        }
        match c {
            '"' | '\'' | '`' | '$' | '\\' | ';' | '|' | '&' | '<' | '>' | '(' | ')' | '%' => {
                out.push(' ');
            }
            other => out.push(other),
        }
    }
    out
}

fn is_git_repo(dir: &Path) -> bool {
    Command::new("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn create_swarm_worktree(repo_dir: &Path, role: &str, stamp: u64) -> Option<PathBuf> {
    let base = std::env::temp_dir().join(format!("velm-swarm-{stamp}"));
    let _ = std::fs::create_dir_all(&base);
    let dest = base.join(role);
    let status = Command::new("git")
        .args(["worktree", "add", "--detach"])
        .arg(&dest)
        .arg("HEAD")
        .current_dir(repo_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?;
    status.success().then_some(dest)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ResolvedSwarmCli {
    command: Option<String>,
    note: Option<String>,
}

fn resolve_ollama_run_command() -> Option<String> {
    let exe = crate::integration::resolve_agent_executable(&["ollama"])?;
    let cfg = crate::client::local_ai_http::read_local_ai_file_config();
    let catalog = crate::client::local_ai_http::discover_local_ai_catalog();
    let ollama_models: Vec<String> = catalog
        .models
        .iter()
        .filter(|m| m.server_key == "ollama")
        .map(|m| m.model.clone())
        .collect();
    if ollama_models.is_empty() {
        return None;
    }
    let chosen =
        crate::client::local_ai_http::pick_best_model(&ollama_models, cfg.model.as_deref())
            .unwrap_or_else(|| ollama_models[0].clone());
    if !catalog
        .models
        .iter()
        .any(|m| m.server_key == "ollama" && m.running)
    {
        let _ = crate::client::inline_ai::try_spawn_background_ollama();
    }
    Some(crate::integration::shell_quote_command(
        &exe,
        &["run", &chosen],
    ))
}

fn resolve_any_available_cli() -> Option<(String, &'static str)> {
    for (cmds, label) in [
        (&["agy", "antigravity-cli"][..], "Antigravity (agy)"),
        (&["claude"][..], "Claude Code"),
        (&["opencode"][..], "OpenCode"),
        (&["codex"][..], "Codex CLI"),
    ] {
        if let Some(exe) = crate::integration::resolve_agent_executable(cmds) {
            return Some((crate::integration::shell_quote_command(&exe, &[]), label));
        }
    }
    if let Some(ollama_cmd) = resolve_ollama_run_command() {
        return Some((ollama_cmd, "Ollama local"));
    }
    None
}

fn resolve_agent_cli(requested: &str) -> ResolvedSwarmCli {
    let trimmed = requested.trim();
    if trimmed.eq_ignore_ascii_case("none") || trimmed.eq_ignore_ascii_case("shell") {
        return ResolvedSwarmCli {
            command: None,
            note: None,
        };
    }

    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
        if let Some((cmd, _)) = resolve_any_available_cli() {
            return ResolvedSwarmCli {
                command: Some(cmd),
                note: None,
            };
        }
        return ResolvedSwarmCli {
            command: None,
            note: Some(
                "No se encontró ningún CLI de agente (agy, claude, opencode, codex ni modelos en ollama). Se abrirán paneles listos para lanzar tu agente manualmente."
                    .to_string(),
            ),
        };
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower == "ollama" {
        if let Some(cmd) = resolve_ollama_run_command() {
            return ResolvedSwarmCli {
                command: Some(cmd),
                note: None,
            };
        }
        return ResolvedSwarmCli {
            command: None,
            note: Some(
                "Ollama no tiene modelos descargados o no está instalado (`ollama pull llama3.2`). Se abrirán paneles listos."
                    .to_string(),
            ),
        };
    }

    let lookup: Option<(&[&str], &str)> = match lower.as_str() {
        "agy" | "antigravity" | "antigravity-cli" => {
            Some((&["agy", "antigravity-cli"], "Antigravity (agy)"))
        }
        "claude" | "claude-code" => Some((&["claude"], "Claude Code")),
        "codex" => Some((&["codex"], "Codex CLI")),
        "opencode" => Some((&["opencode"], "OpenCode")),
        _ => None,
    };

    if let Some((cmds, label)) = lookup {
        if let Some(exe) = crate::integration::resolve_agent_executable(cmds) {
            return ResolvedSwarmCli {
                command: Some(crate::integration::shell_quote_command(&exe, &[])),
                note: None,
            };
        }
        if let Some((fallback_cmd, fallback_label)) = resolve_any_available_cli() {
            return ResolvedSwarmCli {
                command: Some(fallback_cmd),
                note: Some(format!(
                    "No se encontró el CLI `{trimmed}` ({label}) instalado en este equipo; usando {fallback_label} en su lugar."
                )),
            };
        }
        return ResolvedSwarmCli {
            command: None,
            note: Some(format!(
                "No se encontró el CLI `{trimmed}` ({label}) en este equipo. Se abrirán los paneles del enjambre listos para que ejecutes tu agente o `velm connect {trimmed}`."
            )),
        };
    }

    ResolvedSwarmCli {
        command: None,
        note: Some(format!(
            "CLI no permitido `{trimmed}`. Se abrirán paneles shell sin ejecutar comandos externos."
        )),
    }
}

fn print_help() {
    println!("Modo Orquestador / Enjambre multi-agente en velm");
    println!("[AVISO] ejecutar varios agentes en paralelo multiplica el consumo de tokens/API o RAM local.");
    println!();
    println!("Uso:");
    println!("  velm swarm \"<objetivo>\" [opciones]");
    println!("  velm swarm status                     Lista los enjambres activos");
    println!("  velm swarm stop                       Detiene todos los enjambres activos");
    println!();
    println!("Opciones:");
    println!("  --preset <dev|audit|research>         Equipo de roles (por defecto: dev)");
    println!(
        "  --agents, -n <2|3|4>                  Total de agentes en paralelo (por defecto: 2)"
    );
    println!(
        "  --cli <auto|agy|claude|codex|opencode|ollama|shell>  Agente CLI a usar (por defecto: auto)"
    );
    println!(
        "  --worktrees / --no-worktrees          Aislar workers en Git worktrees (por defecto: ON)"
    );
    println!("  --no-tokens                           No abrir pestaña de monitor de tokens");
    println!("  --yes, -y                             Omitir confirmación interactiva de consumo");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_swarm_args_defaults_and_overrides() {
        let plan = parse_swarm_args(&[
            "Refactor".into(),
            "auth".into(),
            "--preset".into(),
            "audit".into(),
            "--agents".into(),
            "3".into(),
            "--cli".into(),
            "ollama".into(),
            "--no-worktrees".into(),
            "--yes".into(),
        ])
        .expect("parse should succeed");
        assert_eq!(plan.goal, "Refactor auth");
        assert_eq!(plan.preset, SwarmPreset::Audit);
        assert_eq!(plan.agents, 3);
        assert_eq!(plan.cli, "ollama");
        assert!(!plan.worktrees);
        assert!(plan.assume_yes);
    }

    #[test]
    fn parse_swarm_args_rejects_out_of_range_agents() {
        let err = parse_swarm_args(&["--agents".into(), "9".into()]).unwrap_err();
        assert!(err.contains("entre 2 y 4"));
    }

    #[test]
    fn parse_swarm_args_rejects_arbitrary_cli_injection() {
        let err = parse_swarm_args(&["--cli".into(), "claude; calc.exe".into()]).unwrap_err();
        assert!(err.contains("CLI desconocido"));

        let resolved = resolve_agent_cli("sh -c id");
        assert!(resolved.command.is_none());
    }

    #[test]
    fn sanitize_for_echo_strips_metacharacters_and_ansi() {
        let dirty = "hola; $(whoami) | `id` & 'test' \"x\" %PATH% <a >b \x1b]52;c;ZGF0YQ==\x07\x1b[31mrojo\x1b[0m\n";
        let clean = sanitize_for_echo(dirty);
        assert!(!clean.contains(';'));
        assert!(!clean.contains('|'));
        assert!(!clean.contains('&'));
        assert!(!clean.contains('$'));
        assert!(!clean.contains('`'));
        assert!(!clean.contains('\''));
        assert!(!clean.contains('"'));
        assert!(!clean.contains('%'));
        assert!(!clean.contains('<'));
        assert!(!clean.contains('>'));
        assert!(!clean.contains('\x1b'));
        assert!(!clean.contains('\x07'));
        assert!(!clean.contains('\n'));
        assert!(clean.contains("rojo"));
    }

    #[test]
    fn launch_commands_use_powershell_51_compatible_separator() {
        let worker = build_worker_launch_command(
            "implementador",
            "Implementa cambios",
            "Añadir tests",
            Some("claude"),
        );
        assert!(worker.contains(" ; claude"));
        assert!(!worker.contains("&&"));

        let orch = build_orchestrator_launch_command(
            "Añadir tests",
            &[("implementador".into(), "pane_2".into(), PathBuf::from("."))],
            Some("ollama run qwen2.5-coder:7b"),
        );
        assert!(orch.contains(" ; ollama run qwen2.5-coder:7b"));
        assert!(!orch.contains("&&"));
    }

    #[test]
    fn consumption_summary_always_warns_clearly() {
        let plan = parse_swarm_args(&["Build feature".into(), "--agents".into(), "4".into()])
            .expect("valid plan");
        let summary = format_consumption_summary(&plan, Some("claude"));
        assert!(summary.contains("[AVISO]"));
        assert!(summary.contains("CONSUMO ELEVADO"));
        assert!(summary.contains("4 en paralelo"));
        assert!(summary.contains("2×–4×"));
        assert!(summary.contains("velm swarm stop"));

        let local_summary = format_consumption_summary(&plan, Some("ollama run llama3.2"));
        assert!(local_summary.contains("$0 API"));
    }
}
