use std::io::{self, BufRead, Write};

use crate::api::schema::IntegrationTarget;

struct ConnectAgent {
    key: &'static str,
    name: &'static str,
    startup_cmd: &'static str,
    target: Option<IntegrationTarget>,
    detect_cmds: &'static [&'static str],
    install_hint_win: &'static str,
    install_hint_unix: &'static str,
}

const CONNECT_AGENTS: &[ConnectAgent] = &[
    ConnectAgent {
        key: "claude",
        name: "Claude Code",
        startup_cmd: "claude",
        target: Some(IntegrationTarget::Claude),
        detect_cmds: &["claude"],
        install_hint_win: "npm install -g @anthropic-ai/claude-code   (o: irm https://claude.ai/install.ps1 | iex)",
        install_hint_unix: "npm install -g @anthropic-ai/claude-code   (o: curl -fsSL https://claude.ai/install.sh | bash)",
    },
    ConnectAgent {
        key: "antigravity",
        name: "Antigravity (agy)",
        startup_cmd: "agy",
        target: Some(IntegrationTarget::AntigravityCli),
        detect_cmds: &["agy", "antigravity", "antigravity-cli"],
        install_hint_win: "Abre Antigravity -> Command Palette -> 'Install agy command in PATH'",
        install_hint_unix: "Abre Antigravity -> Command Palette -> 'Install agy command in PATH'",
    },
    ConnectAgent {
        key: "ollama",
        name: "Ollama local ($0 API)",
        startup_cmd: "ollama run llama3.2",
        target: None,
        detect_cmds: &["ollama"],
        install_hint_win: "winget install Ollama.Ollama   &&   ollama pull llama3.2",
        install_hint_unix: "curl -fsSL https://ollama.com/install.sh | sh   &&   ollama pull llama3.2",
    },
    ConnectAgent {
        key: "codex",
        name: "Codex CLI",
        startup_cmd: "codex",
        target: Some(IntegrationTarget::Codex),
        detect_cmds: &["codex"],
        install_hint_win: "npm install -g @openai/codex",
        install_hint_unix: "npm install -g @openai/codex",
    },
    ConnectAgent {
        key: "opencode",
        name: "OpenCode",
        startup_cmd: "opencode",
        target: Some(IntegrationTarget::Opencode),
        detect_cmds: &["opencode"],
        install_hint_win: "npm install -g opencode-ai",
        install_hint_unix: "curl -fsSL https://opencode.ai/install | bash",
    },
];

pub(super) fn run_connect_command(args: &[String]) -> io::Result<i32> {
    if matches!(
        args.first().map(String::as_str),
        Some("-h" | "--help" | "help")
    ) {
        print_help();
        return Ok(0);
    }

    let mut set_startup = false;
    let mut chosen: Option<&str> = None;

    for arg in args {
        match arg.as_str() {
            "--startup" | "--autostart" => set_startup = true,
            other if other.starts_with('-') => {
                eprintln!("opción desconocida: {other}");
                print_help();
                return Ok(2);
            }
            name => chosen = Some(name),
        }
    }

    let agent = match chosen {
        Some(raw) => match find_agent(raw) {
            Some(agent) => agent,
            None => {
                eprintln!(
                    "agente desconocido '{raw}'. Usa: claude, antigravity, ollama, codex o opencode."
                );
                return Ok(2);
            }
        },
        None => match prompt_agent_choice()? {
            Some((agent, want_startup)) => {
                set_startup = set_startup || want_startup;
                agent
            }
            None => return Ok(0),
        },
    };

    connect_agent(agent, set_startup)
}

fn find_agent(raw: &str) -> Option<&'static ConnectAgent> {
    let q = raw.trim().to_ascii_lowercase();
    match q.as_str() {
        "claude" | "claude-code" | "claudecode" => Some(&CONNECT_AGENTS[0]),
        "antigravity" | "agy" | "antigravity-cli" => Some(&CONNECT_AGENTS[1]),
        "ollama" | "local" | "llm" => Some(&CONNECT_AGENTS[2]),
        "codex" => Some(&CONNECT_AGENTS[3]),
        "opencode" => Some(&CONNECT_AGENTS[4]),
        _ => None,
    }
}

fn agent_detected(agent: &ConnectAgent) -> bool {
    if agent
        .detect_cmds
        .iter()
        .any(|cmd| crate::integration::command_available(cmd))
    {
        return true;
    }
    if let Some(target) = agent.target {
        return crate::integration::integration_target_available(target);
    }
    false
}

fn prompt_agent_choice() -> io::Result<Option<(&'static ConnectAgent, bool)>> {
    println!("╭──────────────────────────────────────────────────────────────╮");
    println!("│  velm connect · Conectar un agente de IA en 1 paso           │");
    println!("╰──────────────────────────────────────────────────────────────╯");
    println!();
    for (idx, agent) in CONNECT_AGENTS.iter().enumerate() {
        let status = if agent_detected(agent) {
            "✓ detectado"
        } else {
            "○ no detectado todavía"
        };
        println!("  [{}] {:<24} {}", idx + 1, agent.name, status);
    }
    println!();

    let mut stdout = io::stdout();
    let mut stdin = io::stdin().lock();
    write!(stdout, "Elige un número [1-5] (Enter para cancelar): ")?;
    stdout.flush()?;
    let mut line = String::new();
    stdin.read_line(&mut line)?;
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let Some(idx) = trimmed
        .parse::<usize>()
        .ok()
        .and_then(|n| n.checked_sub(1))
        .filter(|&i| i < CONNECT_AGENTS.len())
    else {
        eprintln!("Opción inválida: {trimmed}");
        return Ok(None);
    };

    write!(
        stdout,
        "¿Quieres que {} se abra automáticamente al iniciar velm? [s/N]: ",
        CONNECT_AGENTS[idx].name
    )?;
    stdout.flush()?;
    let mut start_line = String::new();
    stdin.read_line(&mut start_line)?;
    let want_startup = matches!(
        start_line.trim().to_ascii_lowercase().as_str(),
        "s" | "si" | "sí" | "y" | "yes"
    );

    Ok(Some((&CONNECT_AGENTS[idx], want_startup)))
}

fn connect_agent(agent: &ConnectAgent, set_startup: bool) -> io::Result<i32> {
    println!();
    println!("Conectando {}…", agent.name);

    if let Some(target) = agent.target {
        match crate::integration::install_target(target) {
            Ok(messages) => {
                for msg in messages {
                    println!("  ✓ {msg}");
                }
            }
            Err(err) => {
                eprintln!("  ✗ No se pudo instalar el hook de {}: {err}", agent.name);
            }
        }
    } else if agent.key == "ollama" {
        if let Err(err) = crate::config::write_edit(crate::config::ConfigEdit::TermAi {
            enabled: true,
            server: "ollama",
        }) {
            eprintln!("  ✗ No se pudo guardar [term.ai] ollama: {err}");
        } else {
            println!("  ✓ Configurado term-ai en modo Ollama local (127.0.0.1:11434)");
        }
    }

    if set_startup {
        let suite = crate::config::read_local_suite_settings();
        if let Err(err) = crate::config::write_edit(crate::config::ConfigEdit::TermStartup {
            auto_open_suite: suite.auto_open_suite,
            startup_layout: &suite.startup_layout,
            local_agent: agent.startup_cmd,
        }) {
            eprintln!("  ✗ No se pudo guardar el arranque automático: {err}");
        } else {
            println!(
                "  ✓ Guardado como agente de inicio automático (`{}`)",
                agent.startup_cmd
            );
        }
    }

    let detected = agent_detected(agent);
    println!();
    if detected {
        println!(
            "Listo: {} está detectado en tu equipo. Abre `velm` y haz clic en [🤖 agentes] o ejecuta `{}`.",
            agent.name, agent.startup_cmd
        );
    } else {
        let hint = if cfg!(windows) {
            agent.install_hint_win
        } else {
            agent.install_hint_unix
        };
        println!(
            "✓ Hooks preparados, pero el comando `{}` aún no aparece en tu PATH.",
            agent.startup_cmd
        );
        println!("  Para instalarlo o activarlo ejecuta:");
        println!("    {hint}");
    }

    Ok(0)
}

fn print_help() {
    println!("velm connect — Conecta Claude Code, Antigravity, Ollama, Codex u OpenCode en 1 paso");
    println!();
    println!("Uso:");
    println!("  velm connect                         Menú interactivo simple");
    println!(
        "  velm connect claude [--startup]      Conecta Claude Code (hooks + inicio opcional)"
    );
    println!("  velm connect antigravity [--startup] Conecta Antigravity (agy)");
    println!("  velm connect ollama [--startup]      Configura Ollama local ($0 API)");
    println!("  velm connect codex [--startup]       Conecta Codex CLI");
    println!("  velm connect opencode [--startup]    Conecta OpenCode");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_agent_matches_common_aliases() {
        assert_eq!(find_agent("claude").unwrap().key, "claude");
        assert_eq!(find_agent("claude-code").unwrap().key, "claude");
        assert_eq!(find_agent("agy").unwrap().key, "antigravity");
        assert_eq!(find_agent("antigravity").unwrap().key, "antigravity");
        assert_eq!(find_agent("ollama").unwrap().key, "ollama");
        assert!(find_agent("desconocido").is_none());
    }
}
