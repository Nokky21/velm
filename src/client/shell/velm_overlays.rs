use super::*;

pub(crate) const TUTORIAL_THEMES: [&str; 6] = [
    "vesper",
    "tokyo-night",
    "catppuccin-mocha",
    "nord",
    "gruvbox-dark",
    "rose-pine",
];

pub(crate) const TUTORIAL_LAYOUTS: [(&str, &str); 3] = [
    (
        "dashboard",
        "Pantalla dividida · shell izq + tokens y repos/GitHub der (recomendado)",
    ),
    ("tabs", "Pestañas separadas · shell | repos | tokens"),
    ("minimal", "Solo shell limpio · sin paneles automáticos"),
];

pub(crate) const TUTORIAL_AGENTS: [(&str, &str); 6] = [
    ("", "Ninguno (solo abrir manualmente)"),
    ("agy", "Antigravity (agy) · abrir al iniciar"),
    (
        "ollama run llama3.2",
        "Ollama local (llama3.2) · abrir al iniciar",
    ),
    ("claude", "Claude Code · abrir al iniciar"),
    ("codex", "Codex CLI · abrir al iniciar"),
    ("opencode", "OpenCode · abrir al iniciar"),
];

pub(crate) const SWARM_PRESETS: [(&str, &str); 3] = [
    (
        "dev",
        "Desarrollo · orquestador + implementador + tests/docs",
    ),
    (
        "audit",
        "Auditoría · orquestador + arquitectura + seguridad + ci",
    ),
    (
        "research",
        "Investigación · orquestador + exploradores + síntesis",
    ),
];

pub(crate) const SWARM_CLIS: [(&str, &str); 6] = [
    ("auto", "Auto-detectar CLI (agy / claude / codex / ollama)"),
    ("agy", "Antigravity (agy)"),
    ("claude", "Claude Code (claude)"),
    ("codex", "Codex CLI (codex)"),
    ("opencode", "OpenCode (opencode)"),
    ("ollama", "Ollama local (100% offline · 0 cuota API)"),
];

pub(crate) struct HubAgentSpec {
    pub(crate) key: &'static str,
    pub(crate) label: &'static str,
    pub(crate) launch_cmd: &'static str,
    pub(crate) detect_cmds: &'static [&'static str],
    pub(crate) integration: Option<crate::api::schema::IntegrationTarget>,
    pub(crate) install_win: &'static str,
    pub(crate) install_unix: &'static str,
}

pub(crate) const HUB_AGENTS: &[HubAgentSpec] = &[
    HubAgentSpec {
        key: "claude",
        label: "Claude Code",
        launch_cmd: "claude",
        detect_cmds: &["claude"],
        integration: Some(crate::api::schema::IntegrationTarget::Claude),
        install_win: "npm install -g @anthropic-ai/claude-code",
        install_unix: "npm install -g @anthropic-ai/claude-code",
    },
    HubAgentSpec {
        key: "antigravity",
        label: "Antigravity (agy)",
        launch_cmd: "agy",
        detect_cmds: &["agy", "antigravity", "antigravity-cli"],
        integration: Some(crate::api::schema::IntegrationTarget::AntigravityCli),
        install_win: "velm connect antigravity",
        install_unix: "velm connect antigravity",
    },
    HubAgentSpec {
        key: "ollama",
        label: "Ollama local ($0 API)",
        launch_cmd: "ollama run llama3.2",
        detect_cmds: &["ollama"],
        integration: None,
        install_win: "winget install Ollama.Ollama",
        install_unix: "curl -fsSL https://ollama.com/install.sh | sh",
    },
    HubAgentSpec {
        key: "codex",
        label: "Codex CLI",
        launch_cmd: "codex",
        detect_cmds: &["codex"],
        integration: Some(crate::api::schema::IntegrationTarget::Codex),
        install_win: "npm install -g @openai/codex",
        install_unix: "npm install -g @openai/codex",
    },
    HubAgentSpec {
        key: "opencode",
        label: "OpenCode",
        launch_cmd: "opencode",
        detect_cmds: &["opencode"],
        integration: Some(crate::api::schema::IntegrationTarget::Opencode),
        install_win: "npm install -g opencode-ai",
        install_unix: "curl -fsSL https://opencode.ai/install | bash",
    },
];

pub(crate) fn detect_hub_agent_states() -> Vec<bool> {
    HUB_AGENTS
        .iter()
        .map(|spec| {
            spec.detect_cmds
                .iter()
                .any(|cmd| crate::integration::command_available(cmd))
                || spec
                    .integration
                    .is_some_and(crate::integration::integration_target_available)
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PaletteCommandId {
    OpenAgentsHub,
    OpenRepos,
    OpenTokens,
    OpenSwarm,
    StopSwarm,
    OpenSql,
    OpenLocalAi,
    OpenDashboardNow,
    OpenThemeSettings,
    OpenLocalAiSettings,
    OpenIntegrations,
    OpenTutorial,
    SplitRight,
    SplitDown,
    OpenOverview,
}

pub(crate) struct PaletteItem {
    pub(crate) id: PaletteCommandId,
    pub(crate) label: &'static str,
    pub(crate) hint: &'static str,
    pub(crate) keywords: &'static str,
}

pub(crate) const PALETTE_ITEMS: &[PaletteItem] = &[
    PaletteItem {
        id: PaletteCommandId::OpenAgentsHub,
        label: "🤖 Conectar / abrir agente IA (Claude Code, Antigravity, Ollama)",
        hint: "agentes",
        keywords: "agentes agents conectar connect claude antigravity agy ollama codex opencode",
    },
    PaletteItem {
        id: PaletteCommandId::OpenRepos,
        label: "⊞ Abrir repos locales y GitHub",
        hint: "term-repos",
        keywords: "repos git github gh clone proyectos worktree",
    },
    PaletteItem {
        id: PaletteCommandId::OpenTokens,
        label: "◈ Abrir monitor de tokens, contexto y agentes",
        hint: "term-claude",
        keywords: "tokens contexto context claude ollama costes consumo agentes",
    },
    PaletteItem {
        id: PaletteCommandId::OpenSwarm,
        label: "⚡ Modo enjambre / orquestador (multi-agente · mayor consumo)",
        hint: "swarm",
        keywords:
            "swarm enjambre orquestador orchestrator multi agente paralelo antigravity consumo",
    },
    PaletteItem {
        id: PaletteCommandId::StopSwarm,
        label: "■ Detener enjambre activo (velm swarm stop)",
        hint: "swarm stop",
        keywords: "swarm stop detener cerrar enjambre orquestador",
    },
    PaletteItem {
        id: PaletteCommandId::OpenDashboardNow,
        label: "◫ Abrir dashboard dividido ahora (tokens + repos)",
        hint: "split",
        keywords: "dashboard dividido panel split inicio defecto",
    },
    PaletteItem {
        id: PaletteCommandId::OpenThemeSettings,
        label: "◐ Cambiar tema visual y colores",
        hint: "ajustes",
        keywords: "tema theme color colores apariencia vesper tokyo catppuccin nord",
    },
    PaletteItem {
        id: PaletteCommandId::OpenLocalAiSettings,
        label: "⚙ Configurar IA local, agente y vista inicial",
        hint: "ajustes",
        keywords: "ia local ollama lmstudio antigravity agy inicio startup config",
    },
    PaletteItem {
        id: PaletteCommandId::OpenTutorial,
        label: "? Abrir tutorial guiado de velm (4 pasos)",
        hint: "guía",
        keywords: "tutorial guia ayuda onboarding empezar primeros pasos help",
    },
    PaletteItem {
        id: PaletteCommandId::OpenSql,
        label: "⛁ Abrir explorador SQL seguro (solo lectura)",
        hint: "term-sql",
        keywords: "sql postgres sqlite base datos db query",
    },
    PaletteItem {
        id: PaletteCommandId::OpenLocalAi,
        label: "✦ Diagnóstico de IA local (Ollama / LM Studio)",
        hint: "term-ai",
        keywords: "ai doctor llm local ollama lmstudio diagnostico",
    },
    PaletteItem {
        id: PaletteCommandId::OpenIntegrations,
        label: "⬡ Integraciones de agentes detectados",
        hint: "ajustes",
        keywords: "integraciones integrations claude codex hermes antigravity",
    },
    PaletteItem {
        id: PaletteCommandId::SplitRight,
        label: "▯ Dividir panel a la derecha",
        hint: "Ctrl+B %",
        keywords: "split dividir derecha vertical panel",
    },
    PaletteItem {
        id: PaletteCommandId::SplitDown,
        label: "▭ Dividir panel hacia abajo",
        hint: "Ctrl+B \"",
        keywords: "split dividir abajo horizontal panel",
    },
    PaletteItem {
        id: PaletteCommandId::OpenOverview,
        label: "◎ Ver mapa completo y comandos (velm overview)",
        hint: "overview",
        keywords: "overview all guide mapa comandos atajos resumen",
    },
];

pub(crate) fn filtered_palette_indices(query: &str) -> Vec<usize> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return (0..PALETTE_ITEMS.len()).collect();
    }
    PALETTE_ITEMS
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            item.label.to_ascii_lowercase().contains(&q)
                || item.hint.to_ascii_lowercase().contains(&q)
                || item.keywords.to_ascii_lowercase().contains(&q)
        })
        .map(|(i, _)| i)
        .collect()
}

pub(crate) fn detect_local_cli_tools() -> Vec<String> {
    let candidates = [
        ("agy", "Antigravity"),
        ("antigravity", "Antigravity"),
        ("claude", "Claude"),
        ("codex", "Codex"),
        ("opencode", "OpenCode"),
        ("ollama", "Ollama"),
        ("lms", "LM Studio"),
        ("gh", "GitHub CLI"),
    ];
    let Some(path_var) = std::env::var_os("PATH") else {
        return Vec::new();
    };
    let dirs: Vec<std::path::PathBuf> = std::env::split_paths(&path_var).collect();
    let mut found = Vec::new();
    for (bin, label) in candidates {
        let exists = dirs.iter().any(|dir| {
            if dir.join(bin).is_file() {
                return true;
            }
            #[cfg(windows)]
            {
                for ext in [".exe", ".cmd", ".bat"] {
                    if dir.join(format!("{bin}{ext}")).is_file() {
                        return true;
                    }
                }
            }
            false
        });
        if exists && !found.iter().any(|item| item == label) {
            found.push(label.to_string());
        }
    }
    found
}

pub(super) fn render_tutorial_overlay(
    buffer: &mut Buffer,
    tutorial: &ClientTutorialOverlay,
    current_theme: &str,
    palette: &Palette,
) -> Option<OverlayRender> {
    let popup = popup(buffer.area, 78, 22)?;
    let inner = panel(buffer, popup, palette.accent, palette.panel_bg)?;
    if inner.width < 28 || inner.height < 12 {
        return None;
    }

    let step = tutorial.step.min(3);
    let step_titles = [
        "1/4 · elige tu tema visual (cambia en vivo)",
        "2/4 · vista inicial al abrir velm",
        "3/4 · agentes e ia local al iniciar",
        "4/4 · mapa rápido de botones y atajos",
    ];

    put_text(
        buffer,
        inner.x,
        inner.y,
        inner.width,
        &format!(" velm · tutorial interactivo  [{}]", step_titles[step]),
        Style::default()
            .fg(palette.text)
            .bg(palette.panel_bg)
            .add_modifier(Modifier::BOLD),
    );
    put_text(
        buffer,
        inner.x,
        inner.y + 1,
        inner.width,
        &"─".repeat(inner.width as usize),
        Style::default().fg(palette.surface0).bg(palette.panel_bg),
    );

    let mut rows = Vec::new();
    let content_y = inner.y + 3;
    let max_y = inner.bottom().saturating_sub(3);

    match step {
        0 => {
            put_text(
                buffer,
                inner.x,
                content_y,
                inner.width,
                " usa ↑/↓ o haz clic en un tema para verlo en vivo y guardarlo:",
                Style::default().fg(palette.overlay1).bg(palette.panel_bg),
            );
            for (idx, name) in TUTORIAL_THEMES.iter().enumerate() {
                let y = content_y + 2 + idx as u16;
                if y >= max_y {
                    break;
                }
                let rect = Rect::new(inner.x, y, inner.width, 1);
                let selected = idx == tutorial.selected;
                let active = current_theme.eq_ignore_ascii_case(name);
                draw_selectable_row(buffer, rect, name, selected, active, palette);
                rows.push((rect, idx));
            }
        }
        1 => {
            put_text(
                buffer,
                inner.x,
                content_y,
                inner.width,
                " elige qué paneles abrir automáticamente cuando arranques velm:",
                Style::default().fg(palette.overlay1).bg(palette.panel_bg),
            );
            for (idx, (key, label)) in TUTORIAL_LAYOUTS.iter().enumerate() {
                let y = content_y + 2 + idx as u16;
                if y >= max_y {
                    break;
                }
                let rect = Rect::new(inner.x, y, inner.width, 1);
                let selected = idx == tutorial.selected;
                let active = tutorial.local_suite.startup_layout == *key;
                draw_selectable_row(buffer, rect, label, selected, active, palette);
                rows.push((rect, idx));
            }
            if content_y + 6 < max_y {
                put_text(
                    buffer,
                    inner.x,
                    content_y + 6,
                    inner.width,
                    " en `repos`, pulsa Tab para ver también tus repos de GitHub (con `gh`).",
                    Style::default().fg(palette.overlay0).bg(palette.panel_bg),
                );
            }
        }
        2 => {
            let detected = if tutorial.detected_tools.is_empty() {
                "ninguno detectado en PATH todavía".to_string()
            } else {
                tutorial.detected_tools.join(" · ")
            };
            put_text(
                buffer,
                inner.x,
                content_y,
                inner.width,
                &format!(" detectados en tu equipo: {detected}"),
                Style::default().fg(palette.accent).bg(palette.panel_bg),
            );
            put_text(
                buffer,
                inner.x,
                content_y + 1,
                inner.width,
                " elige si quieres arrancar un agente local automáticamente:",
                Style::default().fg(palette.overlay1).bg(palette.panel_bg),
            );
            for (idx, (cmd, label)) in TUTORIAL_AGENTS.iter().enumerate() {
                let y = content_y + 3 + idx as u16;
                if y >= max_y {
                    break;
                }
                let rect = Rect::new(inner.x, y, inner.width, 1);
                let selected = idx == tutorial.selected;
                let active = tutorial.local_suite.local_agent.trim() == *cmd;
                draw_selectable_row(buffer, rect, label, selected, active, palette);
                rows.push((rect, idx));
            }
        }
        _ => {
            let tips = [
                " barra superior (siempre visible con ratón):",
                "   [⊞ repos] repos locales y GitHub   [◈ tokens] contexto y costes",
                "   [⚙ ajustes] temas e ia local       [⌘ cmds] paleta rápida (Ctrl+K)",
                "   [? guía] vuelve a abrir este tutorial cuando quieras",
                "",
                " atajos clave:",
                "   Ctrl+K       paleta de comandos    Ctrl+B % / \"  dividir panel",
                "   Ctrl+B c     nueva pestaña         Ctrl+B d      salir sin cerrar",
                "   velm overview                      mapa completo en terminal",
            ];
            for (idx, line) in tips.iter().enumerate() {
                let y = content_y + idx as u16;
                if y >= max_y {
                    break;
                }
                let style = if line.starts_with(" barra") || line.starts_with(" atajos") {
                    Style::default()
                        .fg(palette.accent)
                        .bg(palette.panel_bg)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(palette.text).bg(palette.panel_bg)
                };
                put_text(buffer, inner.x, y, inner.width, line, style);
            }
        }
    }

    let btn_y = inner.bottom().saturating_sub(2);
    let primary_label = if step < 3 {
        " siguiente → "
    } else {
        " empezar ✓ "
    };
    let primary_w = display_width(primary_label);
    let primary_style = Style::default()
        .fg(contrast(palette))
        .bg(palette.accent)
        .add_modifier(Modifier::BOLD);
    let cancel_style = Style::default().fg(palette.text).bg(palette.surface0);
    let primary = Rect::new(
        inner.right().saturating_sub(primary_w + 1),
        btn_y,
        primary_w,
        1,
    );
    button(buffer, primary, primary_label, primary_style);

    let cancel_label = if step > 0 { " ← atrás " } else { " saltar " };
    let cancel_w = display_width(cancel_label);
    let cancel = Rect::new(primary.x.saturating_sub(cancel_w + 2), btn_y, cancel_w, 1);
    button(buffer, cancel, cancel_label, cancel_style);

    put_text(
        buffer,
        inner.x,
        inner.bottom().saturating_sub(1),
        inner.width,
        " ↑/↓ elegir · Enter aplicar/siguiente · ←/→ paso · Esc cerrar",
        Style::default().fg(palette.overlay0).bg(palette.panel_bg),
    );

    Some(OverlayRender {
        area: popup,
        primary,
        cancel,
        velm_overlay_rows: rows,
        ..OverlayRender::default()
    })
}

pub(super) fn render_command_palette_overlay(
    buffer: &mut Buffer,
    cp: &ClientCommandPaletteOverlay,
    palette: &Palette,
) -> Option<OverlayRender> {
    let popup = popup(buffer.area, 72, 20)?;
    let inner = panel(buffer, popup, palette.accent, palette.panel_bg)?;
    if inner.width < 24 || inner.height < 10 {
        return None;
    }

    put_text(
        buffer,
        inner.x,
        inner.y,
        inner.width,
        " ⌘ paleta de comandos  (escribe para filtrar)",
        Style::default()
            .fg(palette.text)
            .bg(palette.panel_bg)
            .add_modifier(Modifier::BOLD),
    );

    let search_rect = Rect::new(inner.x, inner.y + 1, inner.width, 1);
    buffer.set_style(
        search_rect,
        Style::default().fg(palette.text).bg(palette.surface0),
    );
    let prompt = if cp.query.is_empty() {
        " > buscar acción (repos, tokens, tema, github, tutorial, split)…".to_string()
    } else {
        format!(" > {}_", cp.query)
    };
    put_text(
        buffer,
        search_rect.x,
        search_rect.y,
        search_rect.width,
        &prompt,
        Style::default()
            .fg(if cp.query.is_empty() {
                palette.overlay0
            } else {
                palette.text
            })
            .bg(palette.surface0),
    );

    let matches = filtered_palette_indices(&cp.query);
    let list_y = inner.y + 3;
    let visible_rows = inner.height.saturating_sub(5) as usize;
    let selected = cp.selected.min(matches.len().saturating_sub(1));
    let scroll = selected.saturating_sub(visible_rows.saturating_sub(1));
    let mut rows = Vec::new();

    if matches.is_empty() {
        put_text(
            buffer,
            inner.x,
            list_y,
            inner.width,
            " sin coincidencias",
            Style::default().fg(palette.overlay0).bg(palette.panel_bg),
        );
    } else {
        for (vis_idx, &item_idx) in matches.iter().skip(scroll).take(visible_rows).enumerate() {
            let item = &PALETTE_ITEMS[item_idx];
            let y = list_y + vis_idx as u16;
            let rect = Rect::new(inner.x, y, inner.width, 1);
            let is_sel = scroll + vis_idx == selected;
            let style = if is_sel {
                Style::default()
                    .fg(contrast(palette))
                    .bg(palette.accent)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(palette.text).bg(palette.panel_bg)
            };
            buffer.set_style(rect, style);
            let marker = if is_sel { "▸" } else { " " };
            put_text(
                buffer,
                rect.x,
                rect.y,
                rect.width,
                &format!(" {marker} {}", item.label),
                style,
            );
            let hint_w = display_width(item.hint);
            if rect.width > hint_w + 4 {
                let hint_style = if is_sel {
                    style
                } else {
                    Style::default().fg(palette.overlay0).bg(palette.panel_bg)
                };
                put_text(
                    buffer,
                    rect.right().saturating_sub(hint_w + 1),
                    rect.y,
                    hint_w,
                    item.hint,
                    hint_style,
                );
            }
            rows.push((rect, item_idx));
        }
    }

    put_text(
        buffer,
        inner.x,
        inner.bottom().saturating_sub(1),
        inner.width,
        " ↑/↓ mover · Enter ejecutar · clic elegir · Esc cerrar",
        Style::default().fg(palette.overlay0).bg(palette.panel_bg),
    );

    Some(OverlayRender {
        area: popup,
        velm_overlay_rows: rows,
        ..OverlayRender::default()
    })
}

pub(super) fn render_swarm_overlay(
    buffer: &mut Buffer,
    swarm: &ClientSwarmOverlay,
    palette: &Palette,
) -> Option<OverlayRender> {
    let popup = popup(buffer.area, 82, 23)?;
    let inner = panel(buffer, popup, palette.yellow, palette.panel_bg)?;
    if inner.width < 32 || inner.height < 14 {
        return None;
    }

    put_text(
        buffer,
        inner.x,
        inner.y,
        inner.width,
        " ⚡ velm · modo orquestador / enjambre (multi-agente en paralelo)",
        Style::default()
            .fg(palette.text)
            .bg(palette.panel_bg)
            .add_modifier(Modifier::BOLD),
    );
    put_text(
        buffer,
        inner.x,
        inner.y + 1,
        inner.width,
        &"─".repeat(inner.width as usize),
        Style::default().fg(palette.surface0).bg(palette.panel_bg),
    );

    let workers = swarm.agents.saturating_sub(1);
    let warn_rect = Rect::new(inner.x, inner.y + 2, inner.width, 3);
    let warn_bg = palette.surface0;
    buffer.set_style(warn_rect, Style::default().fg(palette.yellow).bg(warn_bg));
    put_text(
        buffer,
        inner.x,
        inner.y + 2,
        inner.width,
        &format!(
            " ⚠ AVISO DE CONSUMO ELEVADO: {} agentes activos (~{}× tokens / cuota API / RAM)",
            swarm.agents, swarm.agents
        ),
        Style::default()
            .fg(palette.yellow)
            .bg(warn_bg)
            .add_modifier(Modifier::BOLD),
    );
    put_text(
        buffer,
        inner.x,
        inner.y + 3,
        inner.width,
        "   Cada panel ejecuta un agente independiente. Usa Ollama local para coste $0 API.",
        Style::default().fg(palette.text).bg(warn_bg),
    );
    put_text(
        buffer,
        inner.x,
        inner.y + 4,
        inner.width,
        "   Puedes detener todo el enjambre al instante con `velm swarm stop` o Ctrl+K.",
        Style::default().fg(palette.overlay1).bg(warn_bg),
    );

    let (preset_key, preset_desc) = SWARM_PRESETS
        .get(swarm.preset_idx)
        .copied()
        .unwrap_or(SWARM_PRESETS[0]);
    let (cli_key, cli_desc) = SWARM_CLIS
        .get(swarm.cli_idx)
        .copied()
        .unwrap_or(SWARM_CLIS[0]);

    let detected_line = if swarm.detected_tools.is_empty() {
        " CLIs detectados: ninguno en PATH (se abrirán shells listos)".to_string()
    } else {
        format!(" CLIs detectados: {}", swarm.detected_tools.join(" · "))
    };
    put_text(
        buffer,
        inner.x,
        inner.y + 6,
        inner.width,
        &detected_line,
        Style::default().fg(palette.accent).bg(palette.panel_bg),
    );

    let option_labels = [
        format!(
            "Agentes en paralelo   : {}  (1 orquestador + {} worker{})",
            swarm.agents,
            workers,
            if workers == 1 { "" } else { "s" }
        ),
        format!("Preset de roles       : {preset_desc}"),
        format!("CLI / modelo agente   : {cli_desc}"),
        format!(
            "Git worktrees aislados: {}  (evita conflictos entre ramas)",
            if swarm.worktrees {
                "activado"
            } else {
                "desactivado"
            }
        ),
        format!(
            "Monitor de tokens vivo: {}  (pestaña term-claude)",
            if swarm.open_tokens {
                "activado"
            } else {
                "desactivado"
            }
        ),
    ];

    let mut rows = Vec::new();
    let list_y = inner.y + 8;
    let max_y = inner.bottom().saturating_sub(4);
    for (idx, label) in option_labels.iter().enumerate() {
        let y = list_y + idx as u16;
        if y >= max_y {
            break;
        }
        let rect = Rect::new(inner.x, y, inner.width, 1);
        let selected = idx == swarm.selected;
        draw_selectable_row(buffer, rect, label, selected, false, palette);
        rows.push((rect, idx));
    }

    let wt_flag = if swarm.worktrees {
        "--worktrees"
    } else {
        "--no-worktrees"
    };
    let tokens_flag = if swarm.open_tokens {
        ""
    } else {
        " --no-tokens"
    };
    let preview = format!(
        " $ velm swarm --preset {preset_key} --agents {} --cli {cli_key} {wt_flag}{tokens_flag}",
        swarm.agents
    );
    let preview_y = inner.bottom().saturating_sub(4);
    if preview_y >= list_y + option_labels.len() as u16 {
        put_text(
            buffer,
            inner.x,
            preview_y,
            inner.width,
            &preview,
            Style::default().fg(palette.overlay1).bg(palette.panel_bg),
        );
    }

    let btn_y = inner.bottom().saturating_sub(2);
    let primary_label = " ⚠ Entiendo el consumo · Lanzar ";
    let primary_w = display_width(primary_label);
    let primary_focused = swarm.selected >= 5;
    let primary_style = if primary_focused {
        Style::default()
            .fg(contrast(palette))
            .bg(palette.yellow)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(contrast(palette))
            .bg(palette.accent)
            .add_modifier(Modifier::BOLD)
    };
    let cancel_style = Style::default().fg(palette.text).bg(palette.surface0);
    let primary = Rect::new(
        inner.right().saturating_sub(primary_w + 1),
        btn_y,
        primary_w,
        1,
    );
    button(buffer, primary, primary_label, primary_style);

    let cancel_label = " Cancelar ";
    let cancel_w = display_width(cancel_label);
    let cancel = Rect::new(primary.x.saturating_sub(cancel_w + 2), btn_y, cancel_w, 1);
    button(buffer, cancel, cancel_label, cancel_style);

    put_text(
        buffer,
        inner.x,
        inner.bottom().saturating_sub(1),
        inner.width,
        " ↑/↓ mover · Enter/Espacio cambiar · baja al botón o Ctrl+Enter para lanzar · Esc salir",
        Style::default().fg(palette.overlay0).bg(palette.panel_bg),
    );

    Some(OverlayRender {
        area: popup,
        primary,
        cancel,
        velm_overlay_rows: rows,
        ..OverlayRender::default()
    })
}

pub(super) fn render_agents_hub_overlay(
    buffer: &mut Buffer,
    hub: &ClientAgentsHubOverlay,
    palette: &Palette,
) -> Option<OverlayRender> {
    let popup = popup(buffer.area, 78, 20)?;
    let inner = panel(buffer, popup, palette.accent, palette.panel_bg)?;
    if inner.width < 32 || inner.height < 12 {
        return None;
    }

    put_text(
        buffer,
        inner.x,
        inner.y,
        inner.width,
        " 🤖 velm · conectar o abrir tu agente de IA en 1 clic",
        Style::default()
            .fg(palette.text)
            .bg(palette.panel_bg)
            .add_modifier(Modifier::BOLD),
    );
    put_text(
        buffer,
        inner.x,
        inner.y + 1,
        inner.width,
        &"─".repeat(inner.width as usize),
        Style::default().fg(palette.surface0).bg(palette.panel_bg),
    );
    put_text(
        buffer,
        inner.x,
        inner.y + 2,
        inner.width,
        " Elige Claude Code, Antigravity, Ollama, Codex u OpenCode:",
        Style::default().fg(palette.overlay1).bg(palette.panel_bg),
    );

    let mut rows = Vec::new();
    let list_y = inner.y + 4;
    let max_y = inner.bottom().saturating_sub(5);
    for (idx, spec) in HUB_AGENTS.iter().enumerate() {
        let y = list_y + idx as u16;
        if y >= max_y {
            break;
        }
        let rect = Rect::new(inner.x, y, inner.width, 1);
        let detected = hub.detected.get(idx).copied().unwrap_or(false);
        let is_startup = hub.local_suite.local_agent.trim() == spec.launch_cmd;
        let state_txt = if detected {
            "✓ listo · Enter abrir y conectar"
        } else {
            "○ no en PATH · Enter conectar/instalar"
        };
        let startup_txt = if is_startup { " [al inicio ✓]" } else { "" };
        let label = format!("{:<22} {state_txt}{startup_txt}", spec.label);
        draw_selectable_row(buffer, rect, &label, idx == hub.selected, false, palette);
        rows.push((rect, idx));
    }

    if let Some(spec) = HUB_AGENTS.get(hub.selected) {
        let detected = hub.detected.get(hub.selected).copied().unwrap_or(false);
        let hint_y = inner.bottom().saturating_sub(5);
        let hint_text = if let Some(msg) = hub.status_message.as_deref() {
            format!(" {msg}")
        } else if detected {
            format!(
                " Al pulsar Enter: conecta hooks de velm y abre `{}` en una pestaña.",
                spec.launch_cmd
            )
        } else {
            let cmd = if cfg!(windows) {
                spec.install_win
            } else {
                spec.install_unix
            };
            format!(" Al pulsar Enter: conecta hooks y prepara `{cmd}`.")
        };
        if hint_y >= list_y + HUB_AGENTS.len() as u16 {
            put_text(
                buffer,
                inner.x,
                hint_y,
                inner.width,
                &hint_text,
                Style::default().fg(palette.accent).bg(palette.panel_bg),
            );
        }
    }

    let btn_y = inner.bottom().saturating_sub(2);
    let primary_label = " ↵ Abrir y conectar ";
    let primary_w = display_width(primary_label);
    let primary = Rect::new(
        inner.right().saturating_sub(primary_w + 1),
        btn_y,
        primary_w,
        1,
    );
    button(
        buffer,
        primary,
        primary_label,
        Style::default()
            .fg(contrast(palette))
            .bg(palette.accent)
            .add_modifier(Modifier::BOLD),
    );

    let startup_label = " a Poner al inicio ";
    let startup_w = display_width(startup_label);
    let clear = Rect::new(primary.x.saturating_sub(startup_w + 2), btn_y, startup_w, 1);
    button(
        buffer,
        clear,
        startup_label,
        Style::default().fg(palette.text).bg(palette.surface0),
    );

    let cancel_label = " Cerrar ";
    let cancel_w = display_width(cancel_label);
    let cancel = Rect::new(clear.x.saturating_sub(cancel_w + 2), btn_y, cancel_w, 1);
    button(
        buffer,
        cancel,
        cancel_label,
        Style::default().fg(palette.text).bg(palette.surface0),
    );

    put_text(
        buffer,
        inner.x,
        inner.bottom().saturating_sub(1),
        inner.width,
        " ↑/↓ elegir · Enter abrir y conectar · a auto-inicio · Esc cerrar",
        Style::default().fg(palette.overlay0).bg(palette.panel_bg),
    );

    Some(OverlayRender {
        area: popup,
        primary,
        clear,
        cancel,
        velm_overlay_rows: rows,
        ..OverlayRender::default()
    })
}

fn draw_selectable_row(
    buffer: &mut Buffer,
    rect: Rect,
    label: &str,
    selected: bool,
    active: bool,
    palette: &Palette,
) {
    let style = if selected {
        Style::default()
            .fg(contrast(palette))
            .bg(palette.accent)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(palette.text).bg(palette.panel_bg)
    };
    buffer.set_style(rect, style);
    let marker = if selected { "▸" } else { " " };
    let check = if active { " ✓" } else { "" };
    put_text(
        buffer,
        rect.x,
        rect.y,
        rect.width,
        &format!(" {marker} {label}{check}"),
        style,
    );
}
