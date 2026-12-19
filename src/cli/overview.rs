use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(super) struct OverviewReport {
    pub version: String,
    pub os: &'static str,
    pub arch: &'static str,
    pub privacy: &'static str,
    pub config_path: String,
    pub config_exists: bool,
    pub server_running: bool,
    pub server_version: Option<String>,
    pub tools: Vec<ToolEntry>,
    pub commands: Vec<CommandEntry>,
    pub shortcuts: Vec<ShortcutEntry>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(super) struct ToolEntry {
    pub name: &'static str,
    pub role: &'static str,
    pub installed: bool,
    pub path: Option<String>,
    pub enabled_in_config: Option<bool>,
    pub hint: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(super) struct CommandEntry {
    pub command: &'static str,
    pub summary: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(super) struct ShortcutEntry {
    pub keys: &'static str,
    pub action: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OverviewOutput {
    Pretty,
    Plain,
    Json,
    Help,
}

pub(super) fn run_overview_command(args: &[String]) -> std::io::Result<i32> {
    let Some(mode) = parse_overview_args(args) else {
        print_overview_help();
        return Ok(2);
    };

    if mode == OverviewOutput::Help {
        print_overview_help();
        return Ok(0);
    }

    let report = collect_overview();

    match mode {
        OverviewOutput::Json => {
            crate::platform::begin_cli_output();
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        OverviewOutput::Plain => {
            crate::platform::begin_cli_output();
            print!("{}", render_overview(&report, false));
        }
        OverviewOutput::Pretty => {
            let use_color =
                std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
            crate::platform::begin_cli_output();
            print!("{}", render_overview(&report, use_color));
        }
        OverviewOutput::Help => {}
    }

    Ok(0)
}

fn parse_overview_args(args: &[String]) -> Option<OverviewOutput> {
    match args {
        [] => Some(OverviewOutput::Pretty),
        [flag] if flag == "--json" => Some(OverviewOutput::Json),
        [flag] if flag == "--plain" || flag == "--no-color" => Some(OverviewOutput::Plain),
        [flag] if matches!(flag.as_str(), "help" | "--help" | "-h") => Some(OverviewOutput::Help),
        _ => None,
    }
}

fn print_overview_help() {
    eprintln!("velm overview (alias: velm all, velm guide)");
    eprintln!("  Muestra todo lo que incluye velm, qué herramientas tienes instaladas,");
    eprintln!("  comandos útiles y atajos esenciales.");
    eprintln!();
    eprintln!("Uso:");
    eprintln!("  velm overview           Vista visual en color");
    eprintln!("  velm overview --plain   Vista sin códigos ANSI");
    eprintln!("  velm overview --json    Salida estructurada en JSON");
}

fn collect_overview() -> OverviewReport {
    let config_path = crate::config::config_path();
    let config_exists = config_path.is_file();
    let config_toml = if config_exists {
        std::fs::read_to_string(&config_path)
            .ok()
            .and_then(|raw| raw.parse::<toml::Value>().ok())
    } else {
        None
    };

    let (server_running, server_version) = probe_local_server();

    let tools = vec![
        inspect_tool(
            "velm",
            "Multiplexor principal (workspaces, paneles, OSC 133)",
            None,
            "velm",
            true,
        ),
        inspect_tool(
            "term-ai",
            "Sugiere y explica comandos con tu LLM local (127.0.0.1)",
            term_tool_enabled(config_toml.as_ref(), "ai"),
            "term-ai suggest \"listar puertos\"",
            false,
        ),
        inspect_tool(
            "term-repos",
            "Radar visual de repositorios Git y worktrees",
            term_tool_enabled(config_toml.as_ref(), "repos"),
            "term-repos",
            false,
        ),
        inspect_tool(
            "term-sql",
            "Explorador SQL solo lectura por defecto (prod bloqueado)",
            term_tool_enabled(config_toml.as_ref(), "sql"),
            "term-sql",
            false,
        ),
        inspect_tool(
            "term-claude",
            "Monitor local de sesiones, tokens y costes de Claude",
            term_tool_enabled(config_toml.as_ref(), "claude"),
            "term-claude",
            false,
        ),
    ];

    OverviewReport {
        version: crate::build_info::version().to_string(),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        privacy: "0 telemetría · 100% local",
        config_path: config_path.display().to_string(),
        config_exists,
        server_running,
        server_version,
        tools,
        commands: default_commands(),
        shortcuts: default_shortcuts(),
    }
}

fn probe_local_server() -> (bool, Option<String>) {
    let Ok(client) = super::target::api_client() else {
        return (false, None);
    };
    match super::target::server_status(&client) {
        Ok(status) => (true, status.version),
        Err(_) => (false, None),
    }
}

fn term_tool_enabled(config: Option<&toml::Value>, section: &str) -> Option<bool> {
    let enabled = config
        .and_then(|root| root.get("term"))
        .and_then(|term| term.get(section))
        .and_then(|table| table.get("enabled"))
        .and_then(toml::Value::as_bool)
        .unwrap_or(false);
    Some(enabled)
}

fn inspect_tool(
    name: &'static str,
    role: &'static str,
    enabled_in_config: Option<bool>,
    hint: &'static str,
    fallback_current_exe: bool,
) -> ToolEntry {
    let found = find_binary_in_path(name).or_else(|| {
        if fallback_current_exe {
            std::env::current_exe().ok()
        } else {
            None
        }
    });

    ToolEntry {
        name,
        role,
        installed: found.is_some(),
        path: found.map(|p| p.display().to_string()),
        enabled_in_config,
        hint,
    }
}

fn find_binary_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    find_binary_in_paths(name, std::env::split_paths(&path_var))
}

fn find_binary_in_paths<I>(name: &str, dirs: I) -> Option<PathBuf>
where
    I: IntoIterator<Item = PathBuf>,
{
    let candidate_name = platform_binary_name(name);
    for dir in dirs {
        let full = dir.join(&candidate_name);
        if is_runnable_file(&full) {
            return Some(full);
        }
    }
    None
}

#[cfg(windows)]
fn platform_binary_name(name: &str) -> String {
    if name.ends_with(".exe") {
        name.to_string()
    } else {
        format!("{name}.exe")
    }
}

#[cfg(not(windows))]
fn platform_binary_name(name: &str) -> String {
    name.to_string()
}

fn is_runnable_file(path: &Path) -> bool {
    path.is_file()
}

fn default_commands() -> Vec<CommandEntry> {
    vec![
        CommandEntry {
            command: "velm",
            summary: "Abre la terminal visual con workspaces y paneles",
        },
        CommandEntry {
            command: "velm overview",
            summary: "Muestra este mapa completo (alias: velm all, velm guide)",
        },
        CommandEntry {
            command: "velm connect",
            summary: "Conecta Claude Code, Antigravity, Ollama o Codex en 1 paso",
        },
        CommandEntry {
            command: "velm setup",
            summary: "Asistente en 20s para IA local, paneles y agente al iniciar",
        },
        CommandEntry {
            command: "velm swarm \"<meta>\"",
            summary: "Modo orquestador / enjambre multi-agente (avisa del mayor consumo)",
        },
        CommandEntry {
            command: "velm swarm stop",
            summary: "Detiene todos los workspaces de enjambre activos al instante",
        },
        CommandEntry {
            command: "velm update",
            summary: "Actualiza velm a la última release con verificación SHA-256",
        },
        CommandEntry {
            command: "velm status",
            summary: "Comprueba si el servidor local está activo",
        },
        CommandEntry {
            command: "velm workspace list",
            summary: "Lista los workspaces abiertos en la sesión actual",
        },
        CommandEntry {
            command: "velm pane list",
            summary: "Lista todos los paneles activos y sus comandos",
        },
        CommandEntry {
            command: "velm config check",
            summary: "Valida ~/.config/velm/config.toml sin abrir la TUI",
        },
        CommandEntry {
            command: "velm --default-config",
            summary: "Imprime un config.toml base listo para guardar",
        },
        CommandEntry {
            command: "velm completion zsh",
            summary: "Activa autocompletado (zsh, bash, fish o powershell)",
        },
    ]
}

fn default_shortcuts() -> Vec<ShortcutEntry> {
    vec![
        ShortcutEntry {
            keys: "Ctrl+K",
            action: "Paleta de comandos rápida (temas, swarm, repos, GitHub, tokens, guía)",
        },
        ShortcutEntry {
            keys: "Ctrl+B c",
            action: "Nueva pestaña en el workspace actual",
        },
        ShortcutEntry {
            keys: "Ctrl+B % / \"",
            action: "Dividir panel en vertical u horizontal",
        },
        ShortcutEntry {
            keys: "Ctrl+B d",
            action: "Salir dejando las sesiones vivas en segundo plano",
        },
        ShortcutEntry {
            keys: "Ctrl+B y",
            action: "Copiar la salida del último comando (OSC 133)",
        },
        ShortcutEntry {
            keys: "Ctrl+B Alt+E",
            action: "Explicar el último error con tu LLM local",
        },
        ShortcutEntry {
            keys: "Ctrl+G",
            action: "Convertir texto a comando en zsh o PowerShell (term-ai)",
        },
        ShortcutEntry {
            keys: "Ctrl+B Alt+R/S/L",
            action: "Abrir term-repos, term-sql o term-claude",
        },
    ]
}

pub(super) fn render_overview(report: &OverviewReport, use_color: bool) -> String {
    let (accent, bold, green, dim, yellow, reset) = if use_color {
        (
            "\x1b[38;5;43m",
            "\x1b[1m",
            "\x1b[32m",
            "\x1b[90m",
            "\x1b[33m",
            "\x1b[0m",
        )
    } else {
        ("", "", "", "", "", "")
    };

    let mut out = String::new();

    out.push_str(&format!(
        "{accent}╭──────────────────────────────────────────────────────────────────╮{reset}\n"
    ));
    out.push_str(&format!(
        "{accent}│{reset}  {bold}velm{reset} {dim}v{}{reset}  {dim}·{reset}  {}/{}  {dim}·{reset}  {green}{}{reset}\n",
        report.version, report.os, report.arch, report.privacy
    ));
    out.push_str(&format!(
        "{accent}│{reset}  {dim}Mapa rápido de herramientas, estado, comandos y atajos{reset}\n"
    ));
    out.push_str(&format!(
        "{accent}╰──────────────────────────────────────────────────────────────────╯{reset}\n\n"
    ));

    // 1. Estado local
    out.push_str(&format!("{bold}{accent}▸ Estado local{reset}\n"));
    let server_label = if report.server_running {
        let ver = report
            .server_version
            .as_deref()
            .map(|v| format!(" (v{v})"))
            .unwrap_or_default();
        format!("{green}● activo{ver}{reset}")
    } else {
        format!("{dim}○ detenido — arranca ejecutando: velm{reset}")
    };
    let config_label = if report.config_exists {
        format!("{green}[ok] {}{reset}", report.config_path)
    } else {
        format!(
            "{yellow}○ usando defaults{reset} {dim}({}){reset}",
            report.config_path
        )
    };
    out.push_str(&format!("  Servidor   {server_label}\n"));
    out.push_str(&format!("  Config     {config_label}\n\n"));

    // 2. Herramientas
    out.push_str(&format!(
        "{bold}{accent}▸ Qué incluye velm (suite local){reset}\n"
    ));
    for tool in &report.tools {
        let badge = if tool.installed {
            format!("{green}[ok] instalado{reset}")
        } else {
            format!("{dim}○ opcional {reset}")
        };
        let cfg_badge = match tool.enabled_in_config {
            None => format!("{accent}[core]   {reset}"),
            Some(true) => format!("{green}[activo] {reset}"),
            Some(false) => format!("{dim}[apagado]{reset}"),
        };
        out.push_str(&format!(
            "  {bold}{:<12}{reset} {badge}  {cfg_badge}  {}\n",
            tool.name, tool.role
        ));
    }
    out.push('\n');

    // 3. Comandos
    out.push_str(&format!("{bold}{accent}▸ Comandos más útiles{reset}\n"));
    for item in &report.commands {
        out.push_str(&format!(
            "  {bold}{:<22}{reset} {dim}│{reset} {}\n",
            item.command, item.summary
        ));
    }
    out.push('\n');

    // 4. Atajos
    out.push_str(&format!(
        "{bold}{accent}▸ Atajos esenciales dentro de velm{reset}\n"
    ));
    for sc in &report.shortcuts {
        out.push_str(&format!(
            "  {accent}{:<18}{reset} {dim}│{reset} {}\n",
            sc.keys, sc.action
        ));
    }
    out.push('\n');

    out.push_str(&format!(
        "{dim}Guía visual y descargas: https://nokky21.github.io/velm/{reset}\n"
    ));

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_report() -> OverviewReport {
        OverviewReport {
            version: "0.9.5".to_string(),
            os: "linux",
            arch: "x86_64",
            privacy: "0 telemetría · 100% local",
            config_path: "/tmp/velm/config.toml".to_string(),
            config_exists: true,
            server_running: false,
            server_version: None,
            tools: vec![
                ToolEntry {
                    name: "velm",
                    role: "Multiplexor principal",
                    installed: true,
                    path: Some("/usr/local/bin/velm".to_string()),
                    enabled_in_config: None,
                    hint: "velm",
                },
                ToolEntry {
                    name: "term-ai",
                    role: "Asistente local",
                    installed: false,
                    path: None,
                    enabled_in_config: Some(false),
                    hint: "term-ai suggest \"hola\"",
                },
            ],
            commands: default_commands(),
            shortcuts: default_shortcuts(),
        }
    }

    #[test]
    fn parse_args_handles_flags_and_rejects_unknown() {
        assert_eq!(parse_overview_args(&[]), Some(OverviewOutput::Pretty));
        assert_eq!(
            parse_overview_args(&["--json".into()]),
            Some(OverviewOutput::Json)
        );
        assert_eq!(
            parse_overview_args(&["--plain".into()]),
            Some(OverviewOutput::Plain)
        );
        assert_eq!(
            parse_overview_args(&["--help".into()]),
            Some(OverviewOutput::Help)
        );
        assert_eq!(parse_overview_args(&["--bogus".into()]), None);
    }

    #[test]
    fn render_plain_contains_all_sections_without_ansi() {
        let rendered = render_overview(&sample_report(), false);
        assert!(!rendered.contains('\x1b'));
        assert!(rendered.contains("velm v0.9.5"));
        assert!(rendered.contains("Estado local"));
        assert!(rendered.contains("Qué incluye velm"));
        assert!(rendered.contains("term-ai"));
        assert!(rendered.contains("velm overview"));
        assert!(rendered.contains("Ctrl+B y"));
        assert!(rendered.contains("https://nokky21.github.io/velm/"));
    }

    #[test]
    fn render_color_emits_ansi_escape_codes() {
        let rendered = render_overview(&sample_report(), true);
        assert!(rendered.contains("\x1b[38;5;43m"));
        assert!(rendered.contains("\x1b[0m"));
    }

    #[test]
    fn term_tool_enabled_reads_nested_toml_flag() {
        let parsed: toml::Value = r#"
[term.ai]
enabled = true
"#
        .parse()
        .expect("valid toml");
        assert_eq!(term_tool_enabled(Some(&parsed), "ai"), Some(true));
        assert_eq!(term_tool_enabled(Some(&parsed), "sql"), Some(false));
        assert_eq!(term_tool_enabled(None, "ai"), Some(false));
    }

    #[test]
    fn find_binary_in_paths_discovers_file() {
        let dir = std::env::temp_dir().join(format!("velm-overview-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let bin = dir.join(platform_binary_name("term-ai"));
        std::fs::write(&bin, b"stub").expect("write stub");

        let found = find_binary_in_paths("term-ai", vec![dir.clone()]);
        assert_eq!(found, Some(bin.clone()));

        let _ = std::fs::remove_file(&bin);
        let _ = std::fs::remove_dir(&dir);
    }
}
