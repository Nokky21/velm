use std::io::{self, BufRead, Write};
use std::path::Path;

use crate::config::{read_local_suite_settings_at, update_file_at, ConfigEdit, LocalSuiteSettings};

#[derive(Debug, Clone, PartialEq, Eq)]
struct SetupPlan {
    theme: Option<String>,
    suite: LocalSuiteSettings,
}

pub(super) fn run_setup_command(args: &[String]) -> io::Result<i32> {
    if args
        .iter()
        .any(|arg| matches!(arg.as_str(), "help" | "--help" | "-h"))
    {
        print_setup_help();
        return Ok(0);
    }

    let config_path = crate::config::config_path();
    let current = read_local_suite_settings_at(&config_path);

    let plan = if args.is_empty() {
        run_interactive_wizard(&current)?
    } else {
        match parse_setup_flags(args, &current) {
            Ok(plan) => plan,
            Err(message) => {
                eprintln!("velm setup: {message}");
                print_setup_help();
                return Ok(2);
            }
        }
    };

    if let Err(err) = apply_setup_plan(&config_path, &plan) {
        eprintln!("velm setup: {err}");
        return Ok(1);
    }

    crate::platform::begin_cli_output();
    println!();
    println!("[ok] Configuración guardada en {}", config_path.display());
    if let Some(theme) = &plan.theme {
        println!("  Tema              : {theme}");
    }
    println!(
        "  IA local          : {}",
        if plan.suite.ai_enabled {
            format!("ON ({})", plan.suite.ai_server)
        } else {
            "OFF".to_string()
        }
    );
    println!(
        "  Suite activa      : repos={} · claude/tokens={} · sql={}",
        on_off(plan.suite.repos_enabled),
        on_off(plan.suite.claude_enabled),
        on_off(plan.suite.sql_enabled),
    );
    println!(
        "  Auto-abrir suite  : {}",
        on_off(plan.suite.auto_open_suite)
    );
    println!(
        "  Agente al inicio  : {}",
        if plan.suite.local_agent.trim().is_empty() {
            "ninguno"
        } else {
            plan.suite.local_agent.trim()
        }
    );
    println!();
    println!("Ahora ejecuta `velm` para abrir tu terminal configurada (o `velm overview` para ver el resumen).");
    Ok(0)
}

fn on_off(value: bool) -> &'static str {
    if value {
        "ON"
    } else {
        "OFF"
    }
}

fn print_setup_help() {
    eprintln!("velm setup — Asistente rápido para IA local, suite term-* y arranque automático");
    eprintln!();
    eprintln!("Uso interactivo:");
    eprintln!("  velm setup");
    eprintln!();
    eprintln!("Uso rápido con flags:");
    eprintln!("  velm setup --preset full                 Activa IA local (auto), repos, claude y auto-abrir");
    eprintln!("  velm setup --theme <nombre>              catppuccin, tokyo-night, nord, dracula, vesper...");
    eprintln!(
        "  velm setup --local-ai <modo>             off | auto | lmstudio | ollama | llamacpp"
    );
    eprintln!("  velm setup --agent <comando>             none | agy | ollama | claude | codex | opencode | \"cmd\"");
    eprintln!("  velm setup --auto-start / --no-auto-start");
}

fn run_interactive_wizard(current: &LocalSuiteSettings) -> io::Result<SetupPlan> {
    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let mut stdout = io::stdout();

    crate::platform::begin_cli_output();
    writeln!(
        stdout,
        "╭──────────────────────────────────────────────────────────────╮"
    )?;
    writeln!(
        stdout,
        "│  velm setup · Configura IA local, paneles y arranque en 20s │"
    )?;
    writeln!(
        stdout,
        "╰──────────────────────────────────────────────────────────────╯"
    )?;
    writeln!(stdout)?;

    let theme_choice = prompt_line(
        &mut reader,
        &mut stdout,
        "1) Tema visual [1=catppuccin, 2=tokyo-night, 3=nord, 4=dracula, 5=vesper] (Enter=catppuccin): ",
    )?;
    let theme = match theme_choice.trim() {
        "2" | "tokyo-night" => Some("tokyo-night".to_string()),
        "3" | "nord" => Some("nord".to_string()),
        "4" | "dracula" => Some("dracula".to_string()),
        "5" | "vesper" => Some("vesper".to_string()),
        "" | "1" | "catppuccin" => Some("catppuccin".to_string()),
        other => Some(other.to_string()),
    };

    let ai_choice = prompt_line(
        &mut reader,
        &mut stdout,
        "2) Modelo IA local [1=auto, 2=lmstudio :1234, 3=ollama :11434, 4=llamacpp :8080, 0=off] (Enter=1): ",
    )?;
    let (ai_enabled, ai_server) = match ai_choice.trim() {
        "0" | "off" => (false, "auto".to_string()),
        "2" | "lmstudio" => (true, "lmstudio".to_string()),
        "3" | "ollama" => (true, "ollama".to_string()),
        "4" | "llamacpp" => (true, "llamacpp".to_string()),
        _ => (true, "auto".to_string()),
    };

    let repos_ans = prompt_line(
        &mut reader,
        &mut stdout,
        "3) ¿Activar radar Git (term-repos)? [S/n]: ",
    )?;
    let repos_enabled = !matches!(repos_ans.trim().to_ascii_lowercase().as_str(), "n" | "no");

    let claude_ans = prompt_line(
        &mut reader,
        &mut stdout,
        "4) ¿Activar monitor de tokens y contexto (term-claude)? [S/n]: ",
    )?;
    let claude_enabled = !matches!(claude_ans.trim().to_ascii_lowercase().as_str(), "n" | "no");

    let sql_ans = prompt_line(
        &mut reader,
        &mut stdout,
        "5) ¿Activar SQL solo lectura (term-sql)? [s/N]: ",
    )?;
    let sql_enabled = matches!(
        sql_ans.trim().to_ascii_lowercase().as_str(),
        "s" | "si" | "sí" | "y" | "yes"
    );

    let auto_ans = prompt_line(
        &mut reader,
        &mut stdout,
        "6) ¿Abrir automáticamente repos y tokens al iniciar velm? [S/n]: ",
    )?;
    let auto_open_suite = !matches!(auto_ans.trim().to_ascii_lowercase().as_str(), "n" | "no");

    let agent_ans = prompt_line(
        &mut reader,
        &mut stdout,
        "7) Agente que quieres corriendo siempre al abrir velm\n   [0=ninguno, 1=antigravity (agy), 2=ollama run llama3.2, 3=claude, 4=codex, 5=opencode, o escribe tu comando] (Enter=actual): ",
    )?;
    let local_agent = match agent_ans.trim() {
        "" => current.local_agent.clone(),
        "0" | "none" | "ninguno" => String::new(),
        "1" | "agy" | "antigravity" => "agy".to_string(),
        "2" | "ollama" => "ollama run llama3.2".to_string(),
        "3" | "claude" => "claude".to_string(),
        "4" | "codex" => "codex".to_string(),
        "5" | "opencode" => "opencode".to_string(),
        custom => custom.to_string(),
    };

    Ok(SetupPlan {
        theme,
        suite: LocalSuiteSettings {
            ai_enabled,
            ai_server,
            ai_model: String::new(),
            repos_enabled,
            claude_enabled,
            sql_enabled,
            auto_open_suite,
            startup_layout: if auto_open_suite {
                "dashboard".to_string()
            } else {
                "minimal".to_string()
            },
            local_agent,
        },
    })
}

fn prompt_line(
    reader: &mut impl BufRead,
    out: &mut impl Write,
    prompt: &str,
) -> io::Result<String> {
    write!(out, "{prompt}")?;
    out.flush()?;
    let mut line = String::new();
    let _ = reader.read_line(&mut line)?;
    Ok(line)
}

fn parse_setup_flags(args: &[String], current: &LocalSuiteSettings) -> Result<SetupPlan, String> {
    let mut theme = None;
    let mut suite = current.clone();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--preset" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| "falta valor para --preset (usa 'full')".to_string())?;
                match value.as_str() {
                    "full" => {
                        theme = Some("catppuccin".to_string());
                        suite.ai_enabled = true;
                        suite.ai_server = "auto".to_string();
                        suite.repos_enabled = true;
                        suite.claude_enabled = true;
                        suite.auto_open_suite = true;
                    }
                    other => return Err(format!("preset desconocido: {other}")),
                }
                i += 2;
            }
            "--theme" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| "falta valor para --theme".to_string())?;
                theme = Some(value.clone());
                i += 2;
            }
            "--local-ai" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| "falta valor para --local-ai".to_string())?;
                match value.as_str() {
                    "off" => suite.ai_enabled = false,
                    "auto" | "lmstudio" | "ollama" | "llamacpp" => {
                        suite.ai_enabled = true;
                        suite.ai_server = value.clone();
                    }
                    other => {
                        return Err(format!(
                            "valor inválido para --local-ai: {other} (usa off|auto|lmstudio|ollama|llamacpp)"
                        ))
                    }
                }
                i += 2;
            }
            "--agent" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| "falta valor para --agent".to_string())?;
                suite.local_agent = match value.as_str() {
                    "none" | "ninguno" | "off" => String::new(),
                    "antigravity" => "agy".to_string(),
                    "ollama" => "ollama run llama3.2".to_string(),
                    other => other.to_string(),
                };
                i += 2;
            }
            "--auto-start" => {
                suite.auto_open_suite = true;
                i += 1;
            }
            "--no-auto-start" => {
                suite.auto_open_suite = false;
                i += 1;
            }
            other => return Err(format!("opción desconocida: {other}")),
        }
    }
    Ok(SetupPlan { theme, suite })
}

fn apply_setup_plan(path: &Path, plan: &SetupPlan) -> Result<(), String> {
    update_file_at(path, "velm setup configuration", |content| {
        let mut updated = content.to_string();
        if let Some(theme) = &plan.theme {
            updated = ConfigEdit::Theme(theme).apply(&updated);
        }
        updated = ConfigEdit::TermAi {
            enabled: plan.suite.ai_enabled,
            server: &plan.suite.ai_server,
        }
        .apply(&updated);
        updated = ConfigEdit::TermTool {
            section: "term.repos",
            enabled: plan.suite.repos_enabled,
        }
        .apply(&updated);
        updated = ConfigEdit::TermTool {
            section: "term.claude",
            enabled: plan.suite.claude_enabled,
        }
        .apply(&updated);
        updated = ConfigEdit::TermTool {
            section: "term.sql",
            enabled: plan.suite.sql_enabled,
        }
        .apply(&updated);
        updated = ConfigEdit::TermStartup {
            auto_open_suite: plan.suite.auto_open_suite,
            startup_layout: &plan.suite.startup_layout,
            local_agent: &plan.suite.local_agent,
        }
        .apply(&updated);
        updated
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_preset_full_and_agent_writes_valid_toml() {
        let plan = parse_setup_flags(
            &[
                "--preset".into(),
                "full".into(),
                "--local-ai".into(),
                "ollama".into(),
                "--agent".into(),
                "antigravity".into(),
            ],
            &LocalSuiteSettings::default(),
        )
        .expect("valid flags");

        assert_eq!(plan.theme.as_deref(), Some("catppuccin"));
        assert!(plan.suite.ai_enabled);
        assert_eq!(plan.suite.ai_server, "ollama");
        assert!(plan.suite.repos_enabled);
        assert!(plan.suite.claude_enabled);
        assert!(plan.suite.auto_open_suite);
        assert_eq!(plan.suite.local_agent, "agy");

        let dir = std::env::temp_dir().join(format!("velm-setup-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("config.toml");

        apply_setup_plan(&path, &plan).expect("apply setup plan");
        let raw = std::fs::read_to_string(&path).expect("read written toml");
        assert!(raw.parse::<toml::Value>().is_ok(), "invalid toml:\n{raw}");

        let reloaded = read_local_suite_settings_at(&path);
        assert_eq!(reloaded, plan.suite);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
