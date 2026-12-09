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
        "minimal",
        "Terminal limpia + barra de widgets en vivo (recomendado)",
    ),
    (
        "dashboard",
        "Pantalla dividida · terminal izq + tokens y repos/GitHub der",
    ),
    ("tabs", "Pestañas separadas · terminal | repos | tokens"),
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
            crate::integration::resolve_agent_executable(spec.detect_cmds).is_some()
                || (spec.key == "antigravity"
                    && crate::integration::resolve_antigravity_ide_executable().is_some())
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PaletteCommandId {
    OpenModelPicker,
    OpenOrchestrator,
    OpenLocalAiPrompt,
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
        id: PaletteCommandId::OpenModelPicker,
        label: "✦ Elegir modelo local o agente (Ollama / LM Studio / Antigravity)",
        hint: "Alt+M",
        keywords:
            "modelo model elegir cambiar seleccionar ollama lmstudio llamacpp opencode claude antigravity agy codex",
    },
    PaletteItem {
        id: PaletteCommandId::OpenOrchestrator,
        label: "⬡ Orquestador visual · organigrama, actividad y tokens en vivo",
        hint: "Ctrl+O",
        keywords:
            "orquestador orchestrator organigrama agentes tokens consumo conversaciones vista",
    },
    PaletteItem {
        id: PaletteCommandId::OpenLocalAiPrompt,
        label: "● IA local · reescribir o completar comando en el prompt",
        hint: "Ctrl+G / Tab",
        keywords:
            "ia ai local ollama lmstudio autocompletar sugerencias comando inline ghost tab ctrl+g",
    },
    PaletteItem {
        id: PaletteCommandId::OpenAgentsHub,
        label: "🤖 Conectar / abrir agente IA (Claude Code, Antigravity, Ollama)",
        hint: "agentes",
        keywords: "agentes agents conectar connect claude antigravity agy ollama codex opencode",
    },
    PaletteItem {
        id: PaletteCommandId::OpenSwarm,
        label: "⚡ Lanzar modo enjambre multi-agente (aviso de consumo)",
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
        id: PaletteCommandId::OpenRepos,
        label: "⊞ Abrir repos locales y GitHub",
        hint: "term-repos",
        keywords: "repos git github gh clone proyectos worktree",
    },
    PaletteItem {
        id: PaletteCommandId::OpenTokens,
        label: "◈ Abrir monitor completo de tokens (term-claude)",
        hint: "term-claude",
        keywords: "tokens contexto context claude ollama costes consumo agentes",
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
        label: "? Abrir tutorial guiado de velm (cómo navegar y volver)",
        hint: "guía",
        keywords: "tutorial guia ayuda onboarding empezar primeros pasos help volver",
    },
    PaletteItem {
        id: PaletteCommandId::OpenSql,
        label: "⛁ Abrir explorador SQL seguro (solo lectura)",
        hint: "term-sql",
        keywords: "sql postgres sqlite base datos db query",
    },
    PaletteItem {
        id: PaletteCommandId::OpenLocalAi,
        label: "✦ Diagnóstico de IA local (term-ai doctor)",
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
    let candidates: &[(&[&str], &str)] = &[
        (&["agy", "antigravity-cli", "antigravity"], "Antigravity"),
        (&["claude"], "Claude"),
        (&["codex"], "Codex"),
        (&["opencode"], "OpenCode"),
        (&["ollama"], "Ollama"),
        (&["lms"], "LM Studio"),
        (&["gh"], "GitHub CLI"),
    ];
    let mut found = Vec::new();
    for (bins, label) in candidates {
        let exists = crate::integration::resolve_agent_executable(bins).is_some()
            || (*label == "Antigravity"
                && crate::integration::resolve_antigravity_ide_executable().is_some());
        if exists && !found.iter().any(|item| item == label) {
            found.push((*label).to_string());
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
                " cómo volver atrás siempre (nunca te pierdes):",
                "   Esc           cierra cualquier vista y vuelve a tu terminal",
                "   [← volver]    aparece arriba si abres una segunda pestaña",
                "",
                " widgets en vivo en la barra superior:",
                "   [⬡ orquestador] organigrama, conversaciones y tokens en vivo",
                "   [● IA: Ollama]  indica si tu IA local responde + sugerir comandos",
                "   [🤖 agentes]    conectar Claude Code, Antigravity u Ollama en 1 clic",
                "",
                " atajos clave:  Ctrl+K paleta · Ctrl+O orquestador · Ctrl+G IA local",
            ];
            for (idx, line) in tips.iter().enumerate() {
                let y = content_y + idx as u16;
                if y >= max_y {
                    break;
                }
                let style = if line.starts_with(" cómo")
                    || line.starts_with(" widgets")
                    || line.starts_with(" atajos")
                {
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
                " Al pulsar Enter: conecta hooks de velm y abre {} automáticamente.",
                spec.label
            )
        } else {
            let cmd = if cfg!(windows) {
                spec.install_win
            } else {
                spec.install_unix
            };
            format!(" Al pulsar Enter: conecta hooks y ofrece instalar ({cmd}).")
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

pub(crate) fn build_model_picker_rows(
    telemetry: &crate::client::live_telemetry::LiveTelemetrySnapshot,
) -> Vec<ModelPickerRowKind> {
    let mut rows = Vec::new();
    for entry in &telemetry.ai_models {
        rows.push(ModelPickerRowKind::LocalModel {
            model: entry.model.clone(),
            server_label: entry.server_label.clone(),
            server_key: entry.server_key.clone(),
            base_url: entry.base_url.clone(),
            running: entry.running,
        });
    }
    if !telemetry.ai_models.iter().any(|m| m.server_key == "ollama") {
        rows.push(ModelPickerRowKind::PullLlama32);
    }
    for (idx, spec) in HUB_AGENTS.iter().enumerate() {
        let detected_cli = crate::integration::resolve_agent_executable(spec.detect_cmds).is_some();
        let detected_ide = spec.key == "antigravity"
            && crate::integration::resolve_antigravity_ide_executable().is_some();
        rows.push(ModelPickerRowKind::Agent {
            hub_index: idx,
            detected_cli,
            detected_ide,
        });
    }
    rows.push(ModelPickerRowKind::Rescan);
    rows
}

pub(crate) fn filtered_model_picker_indices(
    rows: &[ModelPickerRowKind],
    query: &str,
) -> Vec<usize> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return (0..rows.len()).collect();
    }
    rows.iter()
        .enumerate()
        .filter(|(_, row)| match row {
            ModelPickerRowKind::LocalModel {
                model,
                server_label,
                server_key,
                ..
            } => {
                model.to_ascii_lowercase().contains(&q)
                    || server_label.to_ascii_lowercase().contains(&q)
                    || server_key.to_ascii_lowercase().contains(&q)
                    || "local modelo ia".contains(&q)
            }
            ModelPickerRowKind::Agent { hub_index, .. } => {
                HUB_AGENTS.get(*hub_index).is_some_and(|spec| {
                    spec.label.to_ascii_lowercase().contains(&q)
                        || spec.key.to_ascii_lowercase().contains(&q)
                        || spec.launch_cmd.to_ascii_lowercase().contains(&q)
                        || "agente cli".contains(&q)
                })
            }
            ModelPickerRowKind::PullLlama32 => {
                "ollama pull llama3.2 descargar instalar modelo".contains(&q)
            }
            ModelPickerRowKind::Rescan => "reescanear rescan actualizar refrescar".contains(&q),
        })
        .map(|(i, _)| i)
        .collect()
}

pub(super) fn render_model_picker_overlay(
    buffer: &mut Buffer,
    picker: &ClientModelPickerOverlay,
    telemetry: &crate::client::live_telemetry::LiveTelemetrySnapshot,
    palette: &Palette,
) -> Option<OverlayRender> {
    let popup = popup(buffer.area, 82, 24)?;
    let inner = panel(buffer, popup, palette.accent, palette.panel_bg)?;
    if inner.width < 34 || inner.height < 13 {
        return None;
    }

    put_text(
        buffer,
        inner.x,
        inner.y,
        inner.width,
        " ✦ velm · seleccionar modelo local o agente  (Alt+M)",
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

    let search_rect = Rect::new(inner.x, inner.y + 2, inner.width, 1);
    let search_text = if picker.query.is_empty() {
        " > escribe para filtrar modelos (llama, qwen, deepseek, antigravity, claude)…".to_string()
    } else {
        format!(" > {}▏", picker.query)
    };
    let search_style = if picker.query.is_empty() {
        Style::default().fg(palette.overlay0).bg(palette.surface0)
    } else {
        Style::default()
            .fg(palette.text)
            .bg(palette.surface0)
            .add_modifier(Modifier::BOLD)
    };
    buffer.set_style(search_rect, search_style);
    put_text(
        buffer,
        search_rect.x,
        search_rect.y,
        search_rect.width,
        &search_text,
        search_style,
    );

    let summary_line = if let Some(msg) = picker.status_message.as_deref() {
        format!(" {msg}")
    } else if !picker.probe_summary.is_empty() {
        format!(" Servidores: {}", picker.probe_summary.join(" · "))
    } else if !telemetry.ai_models.is_empty() {
        format!(
            " {} modelos encontrados en disco (Enter inicia Ollama y activa el modelo)",
            telemetry.ai_models.len()
        )
    } else {
        " Escaneado: Ollama :11434 · LM Studio :1234 · llama.cpp :8080 · Jan :1337".to_string()
    };
    put_text(
        buffer,
        inner.x,
        inner.y + 4,
        inner.width,
        &summary_line,
        Style::default().fg(palette.accent).bg(palette.panel_bg),
    );

    let filtered = filtered_model_picker_indices(&picker.rows, &picker.query);
    let list_y = inner.y + 5;
    let max_y = inner.bottom().saturating_sub(3);
    let visible_rows = max_y.saturating_sub(list_y) as usize;
    let clamped_selected = picker.selected.min(filtered.len().saturating_sub(1));
    let scroll = if visible_rows == 0 || clamped_selected < visible_rows {
        0
    } else {
        clamped_selected + 1 - visible_rows
    };

    let mut hit_rows = Vec::new();
    if filtered.is_empty() {
        put_text(
            buffer,
            inner.x,
            list_y,
            inner.width,
            " Sin coincidencias — borra el filtro o pulsa Re-escanear.",
            Style::default().fg(palette.overlay1).bg(palette.panel_bg),
        );
    } else {
        for (slot, &row_idx) in filtered.iter().skip(scroll).take(visible_rows).enumerate() {
            let y = list_y + slot as u16;
            let rect = Rect::new(inner.x, y, inner.width, 1);
            let is_selected = scroll + slot == clamped_selected;
            let (label, is_active) = match &picker.rows[row_idx] {
                ModelPickerRowKind::LocalModel {
                    model,
                    server_label,
                    running,
                    ..
                } => {
                    let active = telemetry.ai_online
                        && !telemetry.ai_model.is_empty()
                        && telemetry.ai_model.eq_ignore_ascii_case(model);
                    let state = if active {
                        "● activo"
                    } else if *running {
                        "✓ listo · Enter activar"
                    } else {
                        "○ en disco · Enter iniciar"
                    };
                    (
                        format!(
                            "✦ {:<24} [{:<9}] {state}",
                            truncate_label(model, 24),
                            server_label
                        ),
                        active,
                    )
                }
                ModelPickerRowKind::Agent {
                    hub_index,
                    detected_cli,
                    detected_ide,
                } => {
                    let spec = HUB_AGENTS.get(*hub_index);
                    let name = spec.map(|s| s.label).unwrap_or("Agente");
                    let state = if *detected_cli {
                        "✓ CLI listo · Enter abrir"
                    } else if *detected_ide {
                        "✓ App IDE · Enter conectar y abrir"
                    } else {
                        "○ conectar / instalar CLI"
                    };
                    (
                        format!("🤖 {:<23} [Agente   ] {state}", truncate_label(name, 23)),
                        false,
                    )
                }
                ModelPickerRowKind::PullLlama32 => (
                    "⬇ Descargar modelo rápido: `ollama pull llama3.2` (~2 GB, $0 API)".to_string(),
                    false,
                ),
                ModelPickerRowKind::Rescan => (
                    "⟳ Re-escanear modelos locales y agentes instalados ahora".to_string(),
                    false,
                ),
            };
            draw_selectable_row(buffer, rect, &label, is_selected, is_active, palette);
            hit_rows.push((rect, row_idx));
        }
    }

    let btn_y = inner.bottom().saturating_sub(2);
    let primary_label = " ↵ Usar / Abrir ";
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

    let rescan_label = " ⟳ Re-escanear ";
    let rescan_w = display_width(rescan_label);
    let clear = Rect::new(primary.x.saturating_sub(rescan_w + 2), btn_y, rescan_w, 1);
    button(
        buffer,
        clear,
        rescan_label,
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
        " ↑/↓ elegir · Enter usar modelo o abrir agente · escribe para filtrar · Esc volver",
        Style::default().fg(palette.overlay0).bg(palette.panel_bg),
    );

    Some(OverlayRender {
        area: popup,
        primary,
        clear,
        cancel,
        velm_overlay_rows: hit_rows,
        ..OverlayRender::default()
    })
}

fn truncate_label(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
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

#[derive(Clone, Debug)]
pub(crate) struct OrchestratorNode {
    pub(crate) pane_id: Option<String>,
    pub(crate) workspace_id: String,
    pub(crate) title: String,
    pub(crate) agent_kind: String,
    pub(crate) workspace_label: String,
    pub(crate) branch: Option<String>,
    pub(crate) status: crate::api::schema::AgentStatus,
    pub(crate) summary: String,
    pub(crate) badges: Vec<String>,
    pub(crate) is_agent: bool,
}

pub(crate) fn build_orchestrator_nodes(snapshot: &ClientShellSnapshot) -> Vec<OrchestratorNode> {
    let mut nodes = Vec::new();
    for agent in &snapshot.agents {
        let ws = snapshot
            .workspaces
            .iter()
            .find(|w| w.workspace_id == agent.workspace_id);
        let workspace_label = ws
            .map(|w| w.label.clone())
            .unwrap_or_else(|| "sesión".to_string());
        let branch = ws.and_then(|w| w.branch.clone());
        let agent_kind = agent
            .display_agent
            .clone()
            .or_else(|| agent.agent.clone())
            .unwrap_or_else(|| "agente".to_string());
        let title = agent
            .name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| agent.title.clone().filter(|s| !s.trim().is_empty()))
            .or_else(|| {
                agent
                    .terminal_title_stripped
                    .clone()
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_else(|| format!("{agent_kind} · {workspace_label}"));
        let summary = agent
            .terminal_title_stripped
            .clone()
            .or_else(|| agent.title.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| match agent.agent_status {
                crate::api::schema::AgentStatus::Working => {
                    "Ejecutando pasos activos en su panel...".to_string()
                }
                crate::api::schema::AgentStatus::Blocked => {
                    "Esperando tu confirmación o entrada en este panel.".to_string()
                }
                crate::api::schema::AgentStatus::Done => {
                    "Última tarea terminada; listo para la siguiente orden.".to_string()
                }
                _ => "Conectado y en espera de instrucciones.".to_string(),
            });
        let mut badges = Vec::new();
        for (k, v) in &agent.state_labels {
            if !v.trim().is_empty() {
                badges.push(format!("{k}: {v}"));
            }
        }
        for (k, v) in &agent.tokens {
            if !v.trim().is_empty() {
                badges.push(format!("{k} {v}"));
            }
        }
        nodes.push(OrchestratorNode {
            pane_id: Some(agent.pane_id.clone()),
            workspace_id: agent.workspace_id.clone(),
            title,
            agent_kind,
            workspace_label,
            branch,
            status: agent.agent_status,
            summary,
            badges,
            is_agent: true,
        });
    }

    if nodes.is_empty() {
        for ws in &snapshot.workspaces {
            let pane_id = snapshot
                .panes
                .iter()
                .find(|p| p.workspace_id == ws.workspace_id && p.focused)
                .or_else(|| {
                    snapshot
                        .panes
                        .iter()
                        .find(|p| p.workspace_id == ws.workspace_id)
                })
                .map(|p| p.pane_id.clone());
            nodes.push(OrchestratorNode {
                pane_id,
                workspace_id: ws.workspace_id.clone(),
                title: ws.label.clone(),
                agent_kind: "terminal".to_string(),
                workspace_label: ws.label.clone(),
                branch: ws.branch.clone(),
                status: ws.agent_status,
                summary:
                    "Sin agentes IA activos en este workspace. Pulsa `🤖 Conectar` o `⚡ Enjambre`."
                        .to_string(),
                badges: ws.tokens.iter().map(|(k, v)| format!("{k} {v}")).collect(),
                is_agent: false,
            });
        }
    }
    nodes
}

fn status_badge(
    status: crate::api::schema::AgentStatus,
    palette: &Palette,
) -> (&'static str, ratatui::style::Color) {
    match status {
        crate::api::schema::AgentStatus::Working => ("● trabajando", palette.green),
        crate::api::schema::AgentStatus::Blocked => ("◐ pide permiso", palette.yellow),
        crate::api::schema::AgentStatus::Done => ("✓ terminado", palette.accent),
        _ => ("○ en espera", palette.overlay1),
    }
}

fn status_dot(
    status: crate::api::schema::AgentStatus,
    palette: &Palette,
) -> (&'static str, ratatui::style::Color) {
    match status {
        crate::api::schema::AgentStatus::Working => ("●", palette.green),
        crate::api::schema::AgentStatus::Blocked => ("◐", palette.yellow),
        crate::api::schema::AgentStatus::Done => ("✓", palette.accent),
        _ => ("○", palette.overlay0),
    }
}

pub(super) fn render_orchestrator_overlay(
    buffer: &mut Buffer,
    orch: &ClientOrchestratorOverlay,
    snapshot: &ClientShellSnapshot,
    live_telemetry: &crate::client::live_telemetry::LiveTelemetrySnapshot,
    palette: &Palette,
) -> Option<OverlayRender> {
    let desired_w = buffer.area.width.saturating_sub(4).clamp(52, 110);
    let desired_h = buffer.area.height.saturating_sub(2).clamp(16, 26);
    let popup = popup(buffer.area, desired_w, desired_h)?;
    let inner = panel(buffer, popup, palette.accent, palette.panel_bg)?;
    if inner.width < 44 || inner.height < 12 {
        return None;
    }

    // Header bar with explicit Esc / Back cue so users never feel lost
    put_text(
        buffer,
        inner.x,
        inner.y,
        inner.width,
        " ⬡ velm · orquestador visual (organigrama + actividad + tokens)",
        Style::default()
            .fg(palette.text)
            .bg(palette.panel_bg)
            .add_modifier(Modifier::BOLD),
    );
    let esc_pill = " ← Esc · Volver ";
    let esc_w = display_width(esc_pill);
    if inner.width > esc_w + 26 {
        let esc_rect = Rect::new(inner.right().saturating_sub(esc_w), inner.y, esc_w, 1);
        button(
            buffer,
            esc_rect,
            esc_pill,
            Style::default()
                .fg(palette.text)
                .bg(palette.surface0)
                .add_modifier(Modifier::BOLD),
        );
    }
    put_text(
        buffer,
        inner.x,
        inner.y + 1,
        inner.width,
        &"─".repeat(inner.width as usize),
        Style::default().fg(palette.surface0).bg(palette.panel_bg),
    );

    let nodes = build_orchestrator_nodes(snapshot);
    let selected_idx = if nodes.is_empty() {
        0
    } else {
        orch.selected.min(nodes.len().saturating_sub(1))
    };

    let body_top = inner.y + 2;
    let body_bottom = inner.bottom().saturating_sub(3);
    let body_h = body_bottom.saturating_sub(body_top);
    let left_w = ((u32::from(inner.width) * 42) / 100).max(20) as u16;
    let divider_x = inner.x + left_w;
    let right_x = divider_x + 1;
    let right_w = inner.right().saturating_sub(right_x);

    // Draw vertical divider
    for y in body_top..body_bottom {
        put_text(
            buffer,
            divider_x,
            y,
            1,
            "│",
            Style::default().fg(palette.surface0).bg(palette.panel_bg),
        );
    }

    // LEFT PANE: Org chart (organigrama)
    let agent_count = snapshot.agents.len();
    let ws_count = snapshot.workspaces.len();
    put_text(
        buffer,
        inner.x,
        body_top,
        left_w,
        " ORGANIGRAMA EN VIVO",
        Style::default()
            .fg(palette.accent)
            .bg(palette.panel_bg)
            .add_modifier(Modifier::BOLD),
    );
    put_text(
        buffer,
        inner.x,
        body_top + 1,
        left_w,
        &format!(" ◉ Sesión ({agent_count} agentes · {ws_count} ws)"),
        Style::default()
            .fg(palette.text)
            .bg(palette.panel_bg)
            .add_modifier(Modifier::BOLD),
    );

    let mut rows = Vec::new();
    let tree_start_y = body_top + 2;
    let visible_nodes = body_bottom.saturating_sub(tree_start_y) as usize;
    let scroll = selected_idx.saturating_sub(visible_nodes.saturating_sub(1));

    for (vis_idx, (node_idx, node)) in nodes
        .iter()
        .enumerate()
        .skip(scroll)
        .take(visible_nodes)
        .enumerate()
    {
        let y = tree_start_y + vis_idx as u16;
        let rect = Rect::new(inner.x, y, left_w, 1);
        let is_sel = node_idx == selected_idx;
        let branch_glyph = if node_idx + 1 == nodes.len() {
            "└─"
        } else {
            "├─"
        };
        let (dot, dot_color) = status_dot(node.status, palette);
        let row_style = if is_sel {
            Style::default()
                .fg(contrast(palette))
                .bg(palette.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(palette.text).bg(palette.panel_bg)
        };
        buffer.set_style(rect, row_style);
        let line = format!(" {branch_glyph} {dot} {}", node.title);
        put_text(buffer, rect.x, rect.y, rect.width, &line, row_style);
        if !is_sel && rect.width > 5 {
            put_text(
                buffer,
                rect.x + 4,
                rect.y,
                2,
                dot,
                Style::default().fg(dot_color).bg(palette.panel_bg),
            );
        }
        rows.push((rect, node_idx));
    }

    // RIGHT PANE TOP: Conversation / activity of selected node
    if right_w >= 18 && body_h >= 6 {
        put_text(
            buffer,
            right_x,
            body_top,
            right_w,
            " CONVERSACIÓN Y ACTIVIDAD",
            Style::default()
                .fg(palette.accent)
                .bg(palette.panel_bg)
                .add_modifier(Modifier::BOLD),
        );

        let meter_top = body_bottom.saturating_sub(6).max(body_top + 5);
        if let Some(node) = nodes.get(selected_idx) {
            let (badge_txt, badge_color) = status_badge(node.status, palette);
            put_text(
                buffer,
                right_x,
                body_top + 1,
                right_w,
                &format!(" {}  [{}]", node.title, node.agent_kind),
                Style::default()
                    .fg(palette.text)
                    .bg(palette.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );
            put_text(
                buffer,
                right_x,
                body_top + 2,
                right_w,
                &format!(
                    " estado: {badge_txt}   ws: {}{}",
                    node.workspace_label,
                    node.branch
                        .as_deref()
                        .map(|b| format!(" ({b})"))
                        .unwrap_or_default()
                ),
                Style::default().fg(badge_color).bg(palette.panel_bg),
            );
            if body_top + 4 < meter_top {
                put_text(
                    buffer,
                    right_x,
                    body_top + 4,
                    right_w,
                    &format!(" > {}", node.summary),
                    Style::default().fg(palette.text).bg(palette.panel_bg),
                );
            }
            if !node.badges.is_empty() && body_top + 5 < meter_top {
                put_text(
                    buffer,
                    right_x,
                    body_top + 5,
                    right_w,
                    &format!("   {}", node.badges.join(" · ")),
                    Style::default().fg(palette.overlay1).bg(palette.panel_bg),
                );
            }
        } else {
            put_text(
                buffer,
                right_x,
                body_top + 2,
                right_w,
                " No hay agentes conectados todavía.",
                Style::default().fg(palette.overlay1).bg(palette.panel_bg),
            );
        }

        // RIGHT PANE BOTTOM: Live token consumption + local AI status + warning
        if meter_top < body_bottom {
            put_text(
                buffer,
                right_x,
                meter_top,
                right_w,
                &"─".repeat(right_w as usize),
                Style::default().fg(palette.surface0).bg(palette.panel_bg),
            );
        }
        if meter_top + 1 < body_bottom {
            put_text(
                buffer,
                right_x,
                meter_top + 1,
                right_w,
                " CONSUMO EN VIVO Y MOTORES",
                Style::default()
                    .fg(palette.accent)
                    .bg(palette.panel_bg)
                    .add_modifier(Modifier::BOLD),
            );
        }
        if meter_top + 2 < body_bottom {
            let meter_line = match (live_telemetry.context_pct, live_telemetry.total_cost_usd) {
                (Some(pct), Some(cost)) => {
                    let filled = (usize::from(pct) / 10).min(10);
                    let bar = format!("{}{}", "█".repeat(filled), "░".repeat(10 - filled));
                    format!(
                        " ◈ ctx [{bar}] {pct}%  ·  ~${cost:.2} ({} ses.)",
                        live_telemetry.active_sessions
                    )
                }
                (Some(pct), None) => {
                    let filled = (usize::from(pct) / 10).min(10);
                    let bar = format!("{}{}", "█".repeat(filled), "░".repeat(10 - filled));
                    format!(" ◈ ctx [{bar}] {pct}%")
                }
                _ => " ◈ tokens: sin sesiones Claude recientes en ~/.claude".to_string(),
            };
            put_text(
                buffer,
                right_x,
                meter_top + 2,
                right_w,
                &meter_line,
                Style::default().fg(palette.text).bg(palette.panel_bg),
            );
        }
        if meter_top + 3 < body_bottom {
            let (ai_line, ai_color) = if live_telemetry.ai_online {
                (
                    format!(
                        " ● IA local: {} conectada (127.0.0.1 · $0 API)",
                        live_telemetry.ai_label
                    ),
                    palette.green,
                )
            } else {
                (
                    " ○ IA local: desconectada (ejecuta `ollama serve`)".to_string(),
                    palette.overlay1,
                )
            };
            put_text(
                buffer,
                right_x,
                meter_top + 3,
                right_w,
                &ai_line,
                Style::default().fg(ai_color).bg(palette.panel_bg),
            );
        }
        if meter_top + 4 < body_bottom {
            let (warn_line, warn_color) = if agent_count >= 2 {
                (
                    format!(
                        " ⚠ {agent_count} agentes en paralelo (~{agent_count}× consumo tokens/API)"
                    ),
                    palette.yellow,
                )
            } else {
                (
                    "   Consejo: pulsa `s` para lanzar un enjambre o `a` para conectar un agente."
                        .to_string(),
                    palette.overlay0,
                )
            };
            put_text(
                buffer,
                right_x,
                meter_top + 4,
                right_w,
                &warn_line,
                Style::default().fg(warn_color).bg(palette.panel_bg),
            );
        }
    }

    // Bottom buttons
    let btn_y = inner.bottom().saturating_sub(2);
    let primary_label = if nodes.iter().any(|n| n.is_agent) {
        " → Ir al panel "
    } else {
        " 🤖 Conectar agente "
    };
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

    let swarm_label = " ⚡ Enjambre ";
    let swarm_w = display_width(swarm_label);
    let clear = Rect::new(primary.x.saturating_sub(swarm_w + 2), btn_y, swarm_w, 1);
    button(
        buffer,
        clear,
        swarm_label,
        Style::default().fg(palette.yellow).bg(palette.surface0),
    );

    let cancel_label = " ← Esc Volver ";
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
        " ↑/↓ elegir nodo · Enter ir al panel · s enjambre · a conectar agente · Esc volver a tu terminal",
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
