use std::io::{self, BufRead, IsTerminal, Write};
use std::process::Command;

use crate::api::schema::IntegrationTarget;

struct ConnectAgent {
    key: &'static str,
    name: &'static str,
    startup_cmd: &'static str,
    target: Option<IntegrationTarget>,
    detect_cmds: &'static [&'static str],
    npm_package: Option<&'static str>,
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
        npm_package: Some("@anthropic-ai/claude-code"),
        install_hint_win: "irm https://claude.ai/install.ps1 | iex   (o: npm install -g @anthropic-ai/claude-code)",
        install_hint_unix: "curl -fsSL https://claude.ai/install.sh | bash   (o: npm install -g @anthropic-ai/claude-code)",
    },
    ConnectAgent {
        key: "antigravity",
        name: "Antigravity (agy)",
        startup_cmd: "agy",
        target: Some(IntegrationTarget::AntigravityCli),
        detect_cmds: &["agy", "antigravity-cli", "antigravity"],
        npm_package: None,
        install_hint_win: "Instala Antigravity (https://antigravity.google/download) y luego Ctrl+Shift+P -> 'Install agy command in PATH'",
        install_hint_unix: "Instala Antigravity (https://antigravity.google/download) y luego Ctrl+Shift+P -> 'Install agy command in PATH'",
    },
    ConnectAgent {
        key: "ollama",
        name: "Ollama local ($0 API)",
        startup_cmd: "ollama run llama3.2",
        target: None,
        detect_cmds: &["ollama"],
        npm_package: None,
        install_hint_win: "winget install -e --id Ollama.Ollama   &&   ollama pull llama3.2",
        install_hint_unix: "curl -fsSL https://ollama.com/install.sh | sh   &&   ollama pull llama3.2",
    },
    ConnectAgent {
        key: "codex",
        name: "Codex CLI",
        startup_cmd: "codex",
        target: Some(IntegrationTarget::Codex),
        detect_cmds: &["codex"],
        npm_package: Some("@openai/codex"),
        install_hint_win: "npm install -g @openai/codex",
        install_hint_unix: "npm install -g @openai/codex",
    },
    ConnectAgent {
        key: "opencode",
        name: "OpenCode",
        startup_cmd: "opencode",
        target: Some(IntegrationTarget::Opencode),
        detect_cmds: &["opencode"],
        npm_package: Some("opencode-ai"),
        install_hint_win: "npm install -g opencode-ai",
        install_hint_unix: "curl -fsSL https://opencode.ai/install | bash",
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
struct ConnectOptions {
    chosen: Option<String>,
    set_startup: bool,
    launch: bool,
}

fn parse_connect_args(args: &[String]) -> Result<ConnectOptions, String> {
    let mut set_startup = false;
    let mut launch = false;
    let mut chosen: Option<String> = None;

    for arg in args {
        match arg.as_str() {
            "--startup" | "--autostart" => set_startup = true,
            "--launch" => launch = true,
            other if other.starts_with('-') => {
                return Err(format!("opción desconocida: {other}"));
            }
            name => chosen = Some(name.to_string()),
        }
    }

    Ok(ConnectOptions {
        chosen,
        set_startup,
        launch,
    })
}

pub(super) fn run_connect_command(args: &[String]) -> io::Result<i32> {
    if matches!(
        args.first().map(String::as_str),
        Some("-h" | "--help" | "help")
    ) {
        print_help();
        return Ok(0);
    }

    let opts = match parse_connect_args(args) {
        Ok(opts) => opts,
        Err(msg) => {
            eprintln!("{msg}");
            print_help();
            return Ok(2);
        }
    };

    let mut set_startup = opts.set_startup;
    let agent = match opts.chosen.as_deref() {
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

    connect_agent(agent, set_startup, opts.launch)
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
    if crate::integration::resolve_agent_executable(agent.detect_cmds).is_some() {
        return true;
    }
    if agent.key == "antigravity"
        && crate::integration::resolve_antigravity_ide_executable().is_some()
    {
        return true;
    }
    false
}

fn prompt_yes_no_default_yes(prompt: &str) -> io::Result<bool> {
    if !io::stdin().is_terminal() {
        return Ok(false);
    }
    let mut stdout = io::stdout();
    let mut stdin = io::stdin().lock();
    write!(stdout, "{prompt}")?;
    stdout.flush()?;
    let mut line = String::new();
    stdin.read_line(&mut line)?;
    let normalized = line.trim().to_ascii_lowercase();
    Ok(normalized.is_empty() || matches!(normalized.as_str(), "s" | "si" | "sí" | "y" | "yes"))
}

fn prompt_agent_choice() -> io::Result<Option<(&'static ConnectAgent, bool)>> {
    println!("velm connect · Conectar un agente de IA en 1 paso");
    println!();
    for (idx, agent) in CONNECT_AGENTS.iter().enumerate() {
        let status = if agent_detected(agent) {
            "✓ detectado"
        } else {
            "○ pendiente de instalar CLI"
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

fn connect_agent(agent: &ConnectAgent, set_startup: bool, launch: bool) -> io::Result<i32> {
    println!();
    println!("Conectando {}…", agent.name);

    if let Some(target) = agent.target {
        match crate::integration::connect_or_install_target(target) {
            Ok(messages) => {
                for msg in messages {
                    println!("  ✓ {msg}");
                }
            }
            Err(err) => {
                eprintln!("  ! Aviso al registrar hooks de {}: {err}", agent.name);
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

    if !launch {
        println!();
        if agent_detected(agent) {
            println!(
                "Listo: {} ya esta conectado y detectado. Abre `velm` -> Alt+M o ejecuta `velm connect {} --launch`.",
                agent.name, agent.key
            );
        } else {
            let hint = if cfg!(windows) {
                agent.install_hint_win
            } else {
                agent.install_hint_unix
            };
            println!(
                "✓ Hooks ya preparados y conectados. Solo falta instalar el CLI `{}` en tu equipo:",
                agent.startup_cmd
            );
            println!("    {hint}");
        }
        return Ok(0);
    }

    println!();
    match agent.key {
        "antigravity" => launch_antigravity(agent),
        "ollama" => launch_ollama(agent),
        _ => launch_cli_agent(agent),
    }
}

#[cfg(windows)]
fn build_executable_command(exe: &std::path::Path, args: &[&str]) -> Command {
    let ext = exe
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    match ext.as_deref() {
        Some("ps1") => {
            let mut cmd = Command::new("powershell");
            cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                .arg(exe)
                .args(args);
            cmd
        }
        Some("cmd" | "bat") => {
            let mut cmd = Command::new("cmd.exe");
            cmd.arg("/C").arg(exe).args(args);
            cmd
        }
        _ => {
            let mut cmd = Command::new(exe);
            cmd.args(args);
            cmd
        }
    }
}

#[cfg(not(windows))]
fn build_executable_command(exe: &std::path::Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    cmd
}

fn run_executable_status(
    exe: &std::path::Path,
    args: &[&str],
) -> io::Result<std::process::ExitStatus> {
    build_executable_command(exe, args).status()
}

fn spawn_executable(exe: &std::path::Path, args: &[&str]) -> io::Result<std::process::Child> {
    build_executable_command(exe, args).spawn()
}

fn launch_antigravity(agent: &ConnectAgent) -> io::Result<i32> {
    if let Some(cli_exe) =
        crate::integration::resolve_agent_executable(&["agy", "antigravity-cli", "antigravity"])
    {
        let is_gui_exe = cli_exe
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("Antigravity.exe"));
        if !is_gui_exe {
            println!("✓ Abriendo {} ({})…", agent.name, cli_exe.display());
            let status = run_executable_status(&cli_exe, &[])?;
            return Ok(status.code().unwrap_or(0));
        }
    }

    if let Some(ide_exe) = crate::integration::resolve_antigravity_ide_executable() {
        println!(
            "✓ Hooks de Antigravity conectados. Detectado Antigravity IDE en {}",
            ide_exe.display()
        );
        println!("  Abriendo esta carpeta en Antigravity…");
        println!("  Consejo: para usar también `agy` dentro de la terminal, pulsa Ctrl+Shift+P en Antigravity -> \"Install 'agy' command in PATH\".");
        let _child = spawn_executable(&ide_exe, &["."])?;
        return Ok(0);
    }

    let hint = if cfg!(windows) {
        agent.install_hint_win
    } else {
        agent.install_hint_unix
    };
    println!("✓ Hooks de Antigravity configurados en ~/.gemini/config/hooks.json.");
    println!("  No se encontró `agy` ni la app Antigravity en las rutas estándar de tu equipo.");
    println!("  Si la tienes instalada en otra carpeta, añade su carpeta `bin` al PATH o ejecuta:");
    println!("    {hint}");
    Ok(0)
}

fn parse_first_ollama_model(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .skip(1)
        .filter_map(|line| line.split_whitespace().next())
        .map(str::trim)
        .find(|name| !name.is_empty() && *name != "NAME")
        .map(ToOwned::to_owned)
}

fn launch_ollama(agent: &ConnectAgent) -> io::Result<i32> {
    let mut ollama_exe = crate::integration::resolve_agent_executable(&["ollama"]);
    if ollama_exe.is_none() && cfg!(windows) {
        if let Some(winget) = crate::integration::resolve_agent_executable(&["winget"]) {
            if prompt_yes_no_default_yes(
                "Ollama no está instalado todavía. ¿Quieres instalarlo ahora con winget? [S/n]: ",
            )? {
                let status =
                    run_executable_status(&winget, &["install", "-e", "--id", "Ollama.Ollama"])?;
                if status.success() {
                    ollama_exe = crate::integration::resolve_agent_executable(&["ollama"]);
                }
            }
        }
    }

    let Some(ollama_exe) = ollama_exe else {
        let hint = if cfg!(windows) {
            agent.install_hint_win
        } else {
            agent.install_hint_unix
        };
        println!("✓ Configurado [term.ai] para Ollama local, pero `ollama` aún no está instalado.");
        println!("  Instálalo con:\n    {hint}");
        return Ok(0);
    };

    let mut list_out = Command::new(&ollama_exe).arg("list").output()?;
    if !list_out.status.success() {
        println!("Iniciando servidor local `ollama serve` en segundo plano…");
        let _ = crate::client::inline_ai::try_spawn_background_ollama();
        std::thread::sleep(std::time::Duration::from_millis(1400));
        list_out = Command::new(&ollama_exe).arg("list").output()?;
    }

    if list_out.status.success() {
        let stdout = String::from_utf8_lossy(&list_out.stdout);
        let configured = crate::client::local_ai_http::read_local_ai_file_config().model;
        let models: Vec<String> = stdout
            .lines()
            .skip(1)
            .filter_map(|line| line.split_whitespace().next())
            .map(str::trim)
            .filter(|name| !name.is_empty() && *name != "NAME")
            .map(ToOwned::to_owned)
            .collect();
        let chosen = crate::client::local_ai_http::pick_best_model(&models, configured.as_deref())
            .or_else(|| parse_first_ollama_model(&stdout));
        if let Some(model) = chosen {
            println!("✓ Ollama activo (100% offline · $0 API). Abriendo modelo `{model}`…");
            let status = run_executable_status(&ollama_exe, &["run", &model])?;
            return Ok(status.code().unwrap_or(0));
        }
        println!("✓ Servidor Ollama activo, pero aún no tienes modelos descargados.");
        if prompt_yes_no_default_yes("¿Descargar y abrir `llama3.2` ahora (~2 GB)? [S/n]: ")? {
            let status = run_executable_status(&ollama_exe, &["run", "llama3.2"])?;
            return Ok(status.code().unwrap_or(0));
        }
        println!("  Cuando quieras descarga un modelo con: ollama pull llama3.2");
        return Ok(0);
    }

    println!("  Ejecuta `ollama serve` y luego `ollama run llama3.2`.");
    Ok(0)
}

fn launch_cli_agent(agent: &ConnectAgent) -> io::Result<i32> {
    let mut exe = crate::integration::resolve_agent_executable(agent.detect_cmds);
    if exe.is_none() {
        if let (Some(pkg), Some(npm)) = (
            agent.npm_package,
            crate::integration::resolve_agent_executable(&["npm"]),
        ) {
            println!("✓ Hooks de {} conectados.", agent.name);
            if prompt_yes_no_default_yes(&format!(
                "El binario `{}` aún no está instalado. ¿Instalarlo ahora con `npm install -g {pkg}`? [S/n]: ",
                agent.startup_cmd
            ))? {
                let status = run_executable_status(&npm, &["install", "-g", pkg])?;
                if status.success() {
                    exe = crate::integration::resolve_agent_executable(agent.detect_cmds);
                }
            }
        }
    }

    if let Some(cli_exe) = exe {
        println!("✓ Abriendo {} ({})…", agent.name, cli_exe.display());
        let status = run_executable_status(&cli_exe, &[])?;
        return Ok(status.code().unwrap_or(0));
    }

    let hint = if cfg!(windows) {
        agent.install_hint_win
    } else {
        agent.install_hint_unix
    };
    println!(
        "✓ Hooks de {} ya conectados, pero el comando `{}` aún no aparece instalado.",
        agent.name, agent.startup_cmd
    );
    println!("  Para instalarlo ejecuta aquí mismo:\n    {hint}");
    Ok(0)
}

pub(super) fn run_model_command(args: &[String]) -> io::Result<i32> {
    if matches!(
        args.first().map(String::as_str),
        Some("-h" | "--help" | "help")
    ) {
        println!(
            "velm model - Ver y elegir el modelo local activo (Ollama / LM Studio / llama.cpp / Jan)"
        );
        println!();
        println!("Uso:");
        println!("  velm model                 Lista modelos detectados y permite elegir uno");
        println!("  velm model <nombre>        Fija el modelo activo en config.toml");
        println!("  velm model --url <url>     Guarda URL loopback personalizada (ej: http://127.0.0.1:1234/v1)");
        println!("  velm model --debug         Muestra diagnostico por puerto y rutas escaneadas");
        println!();
        println!("Dentro de velm tambien puedes pulsar Alt+M o hacer clic en el pill de modelo.");
        return Ok(0);
    }

    let mut debug_mode = false;
    let mut explicit_url: Option<String> = None;
    let mut requested_model: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--debug" | "-d" => {
                debug_mode = true;
                i += 1;
            }
            "--url" => {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("[error] falta URL tras --url (ej: http://127.0.0.1:11434/v1)");
                    return Ok(2);
                };
                explicit_url = Some(val.trim().to_string());
                i += 2;
            }
            other if other.starts_with('-') => {
                eprintln!("[error] opcion desconocida para velm model: {other}");
                return Ok(2);
            }
            val => {
                requested_model = Some(val.trim().to_string());
                i += 1;
            }
        }
    }

    if let Some(raw_url) = explicit_url.as_deref() {
        let (_, _, normalized) =
            match crate::client::local_ai_http::resolve_loopback_http_url(raw_url) {
                Ok(parsed) => parsed,
                Err(err) => {
                    eprintln!("[error] URL invalida (solo http:// loopback permitido): {err}");
                    return Ok(2);
                }
            };
        let cfg = crate::client::local_ai_http::read_local_ai_file_config();
        let server = if normalized.contains(":11434") {
            "ollama"
        } else if normalized.contains(":1234") {
            "lmstudio"
        } else if normalized.contains(":8080") || normalized.contains(":8081") {
            "llamacpp"
        } else {
            "openai-compatible"
        };
        let model = requested_model
            .as_deref()
            .or(cfg.model.as_deref())
            .unwrap_or("");
        if let Err(err) = crate::config::write_edit(crate::config::ConfigEdit::TermAiModel {
            enabled: true,
            server,
            url: &normalized,
            model,
        }) {
            eprintln!("[error] no se pudo guardar la URL: {err}");
            return Ok(1);
        }
        println!("[ok] URL loopback guardada: {normalized} ({server})");
        return Ok(0);
    }

    let catalog = crate::client::local_ai_http::discover_local_ai_catalog();
    if let Some(requested) = requested_model.as_deref().filter(|s| !s.is_empty()) {
        let matched = catalog
            .models
            .iter()
            .find(|m| m.model.eq_ignore_ascii_case(requested))
            .or_else(|| {
                let q = requested.to_ascii_lowercase();
                catalog
                    .models
                    .iter()
                    .find(|m| m.model.to_ascii_lowercase().contains(&q))
            });
        let (server, url, model_name, need_start_ollama, need_start_lmstudio) = match matched {
            Some(entry) => (
                entry.server_key.as_str(),
                entry.base_url.as_str(),
                entry.model.as_str(),
                !entry.running && entry.server_key == "ollama",
                !entry.running && entry.server_key == "lmstudio",
            ),
            None => ("auto", "", requested, false, false),
        };
        if let Err(err) = crate::config::write_edit(crate::config::ConfigEdit::TermAiModel {
            enabled: true,
            server,
            url,
            model: model_name,
        }) {
            eprintln!("[error] no se pudo guardar el modelo seleccionado: {err}");
            return Ok(1);
        }
        if need_start_ollama {
            let _ = crate::client::inline_ai::try_spawn_background_ollama();
        } else if need_start_lmstudio {
            let _ = crate::client::inline_ai::try_spawn_background_lmstudio();
        }
        println!("[ok] Modelo local activo guardado: {model_name} ({server})");
        return Ok(0);
    }

    println!("velm model - Modelos locales detectados (100% loopback)");
    println!();
    if let Some(ram) = catalog.system_ram_gb {
        println!("  Equipo: {ram} GB RAM");
    }
    if !catalog.probed_summary.is_empty() {
        println!(
            "  Servidores activos: {}",
            catalog.probed_summary.join(" · ")
        );
    }
    let recommended_installed = catalog.recommended_model.as_deref().unwrap_or("");
    let recs = crate::client::local_ai_http::recommended_download_models(catalog.system_ram_gb);
    if catalog.models.is_empty() {
        println!("  No se detecto ningun modelo local en Ollama (:11434), LM Studio (:1234), llama.cpp (:8080/:8081) ni Jan (:1337).");
        if let Some(primary) = recs.first() {
            println!(
                "  Recomendado para tu equipo: ollama pull {}  ({} - {})",
                primary.ollama_tag, primary.size_label, primary.purpose
            );
        }
    } else {
        let active_model = catalog
            .active
            .as_ref()
            .map(|ep| ep.model.as_str())
            .unwrap_or("");
        for (idx, entry) in catalog.models.iter().enumerate() {
            let is_active =
                !active_model.is_empty() && entry.model.eq_ignore_ascii_case(active_model);
            let is_rec = !recommended_installed.is_empty()
                && entry.model.eq_ignore_ascii_case(recommended_installed);
            let mark = match (is_active, is_rec, entry.running) {
                (true, true, _) => "[activo · rec]",
                (true, false, _) => "[activo]",
                (false, true, true) => "[listo · rec]",
                (false, true, false) => "[en disco · rec]",
                (false, false, true) => "[listo]",
                (false, false, false) => "[en disco]",
            };
            println!(
                "  [{}] {:<28} {:<11} {}",
                idx + 1,
                entry.model,
                entry.server_label,
                mark
            );
        }
        if let Some(primary) = recs.first() {
            let tag_base = primary
                .ollama_tag
                .split(':')
                .next()
                .unwrap_or(primary.ollama_tag)
                .to_ascii_lowercase();
            let have_primary = catalog.models.iter().any(|m| {
                let lower = m.model.to_ascii_lowercase();
                lower == primary.ollama_tag.to_ascii_lowercase()
                    || lower.starts_with(&format!("{tag_base}:"))
            });
            if !have_primary {
                println!();
                println!(
                    "  Sugerencia para autocompletado: ollama pull {} ({} - {})",
                    primary.ollama_tag, primary.size_label, primary.purpose
                );
            }
        }
    }
    if debug_mode {
        println!();
        println!("  Diagnostico de puertos y fuentes:");
        for line in &catalog.probe_diagnostics {
            println!("    - {line}");
        }
    }
    println!();

    if catalog.models.is_empty() || !io::stdin().is_terminal() {
        return Ok(0);
    }

    let mut stdout = io::stdout();
    let mut stdin = io::stdin().lock();
    write!(
        stdout,
        "Elige un numero [1-{}] para activar (Enter para salir): ",
        catalog.models.len()
    )?;
    stdout.flush()?;
    let mut line = String::new();
    stdin.read_line(&mut line)?;
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Ok(0);
    }
    let Some(entry) = trimmed
        .parse::<usize>()
        .ok()
        .and_then(|n| n.checked_sub(1))
        .and_then(|i| catalog.models.get(i))
    else {
        eprintln!("Opcion invalida: {trimmed}");
        return Ok(0);
    };

    if let Err(err) = crate::config::write_edit(crate::config::ConfigEdit::TermAiModel {
        enabled: true,
        server: &entry.server_key,
        url: &entry.base_url,
        model: &entry.model,
    }) {
        eprintln!("[error] no se pudo guardar el modelo: {err}");
        return Ok(1);
    }
    if !entry.running && entry.server_key == "ollama" {
        let _ = crate::client::inline_ai::try_spawn_background_ollama();
        println!("[info] Iniciando Ollama en segundo plano...");
    } else if !entry.running && entry.server_key == "lmstudio" {
        let _ = crate::client::inline_ai::try_spawn_background_lmstudio();
        println!("[info] Iniciando servidor LM Studio en segundo plano...");
    }
    println!(
        "[ok] Modelo activo cambiado a `{}` ({}).",
        entry.model, entry.server_label
    );
    Ok(0)
}

fn print_help() {
    println!("velm connect - Conecta Claude Code, Antigravity, Ollama, Codex u OpenCode en 1 paso");
    println!();
    println!("Uso:");
    println!("  velm connect                         Menu interactivo simple");
    println!(
        "  velm connect claude [--startup]      Conecta Claude Code (hooks + inicio opcional)"
    );
    println!("  velm connect antigravity [--startup] Conecta Antigravity (agy / IDE)");
    println!("  velm connect ollama [--startup]      Configura Ollama local ($0 API)");
    println!("  velm connect codex [--startup]       Conecta Codex CLI");
    println!("  velm connect opencode [--startup]    Conecta OpenCode");
    println!("  velm model [nombre] [--url] [--debug] Lista o elige tu modelo local activo");
    println!();
    println!("Opciones:");
    println!("  --launch                             Conecta hooks y abre el agente ahora mismo");
    println!(
        "  --startup                            Guarda el agente para abrirlo al iniciar velm"
    );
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

    #[test]
    fn parse_connect_args_supports_launch_and_startup() {
        let parsed = parse_connect_args(&[
            "claude".to_string(),
            "--launch".to_string(),
            "--startup".to_string(),
        ])
        .unwrap();
        assert_eq!(
            parsed,
            ConnectOptions {
                chosen: Some("claude".to_string()),
                set_startup: true,
                launch: true,
            }
        );
        assert!(parse_connect_args(&["--unknown".to_string()]).is_err());
    }

    #[test]
    fn parse_first_ollama_model_skips_header_and_picks_first_tag() {
        let raw = "NAME              ID              SIZE      MODIFIED\nllama3.2:latest   a80c4f17acd5    2.0 GB    2 days ago\nqwen2.5-coder:7b  123456789abc    4.7 GB    1 week ago\n";
        assert_eq!(
            parse_first_ollama_model(raw),
            Some("llama3.2:latest".to_string())
        );
        assert_eq!(parse_first_ollama_model("NAME\tID\tSIZE\tMODIFIED\n"), None);
    }
}
