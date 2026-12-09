use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyModifiers};

use crate::client::live_telemetry::{short_model_name, LiveTelemetrySnapshot};
use crate::client::local_ai_http::{
    probe_local_ai, request_inline_completion, resolve_loopback_http_url, LocalAiEndpoint,
    LocalAiProbeOutcome,
};
use crate::protocol::{ClientShellSnapshot, FrameData, PaneSurfaceFrame};

pub(crate) const DEBOUNCE_DELAY: Duration = Duration::from_millis(240);
pub(crate) const BANNER_SHORT_TTL: Duration = Duration::from_secs(4);
pub(crate) const BANNER_LONG_TTL: Duration = Duration::from_secs(6);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InlineAiPillTone {
    Online,
    Accent,
    Warning,
    Muted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum InlineGhostKind {
    Suffix {
        suffix: String,
    },
    ReplaceLine {
        command: String,
        erase_chars: usize,
        commented_danger: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InlineGhostSuggestion {
    pub pane_id: String,
    pub cursor_x: u16,
    pub cursor_y: u16,
    pub typed_input: String,
    pub kind: InlineGhostKind,
    pub source_label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InlineAiBanner {
    pub text: String,
    pub tone: InlineAiPillTone,
    pub expires_at: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingAiRequest {
    pub generation: u64,
    pub pane_id: String,
    pub cursor_x: u16,
    pub cursor_y: u16,
    pub typed_input: String,
    pub cwd: Option<String>,
    pub shell_dialect: String,
    pub force_transform: bool,
    pub auto_apply: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PromptAnchor {
    pub pane_id: String,
    pub row: u16,
    pub prefix: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FocusedPromptContext {
    pub pane_id: String,
    pub cursor_x: u16,
    pub cursor_y: u16,
    pub prompt_prefix: String,
    pub typed_input: String,
    pub rest_blank: bool,
    pub cwd: Option<String>,
    pub shell_dialect: String,
}

#[derive(Clone, Debug)]
pub(crate) struct InlineAiState {
    pub enabled: bool,
    pub active_ghost: Option<InlineGhostSuggestion>,
    pub in_flight: Option<PendingAiRequest>,
    pub pending_debounce: Option<(Instant, PendingAiRequest)>,
    pub ready_dispatch: Option<PendingAiRequest>,
    pub prompt_anchor: Option<PromptAnchor>,
    pub line_dirty_by_typing: bool,
    pub dismissed_input: Option<(String, String)>,
    pub warned_no_model_once: bool,
    pub next_generation: u64,
    pub status_banner: Option<InlineAiBanner>,
}

impl Default for InlineAiState {
    fn default() -> Self {
        Self {
            enabled: true,
            active_ghost: None,
            in_flight: None,
            pending_debounce: None,
            ready_dispatch: None,
            prompt_anchor: None,
            line_dirty_by_typing: false,
            dismissed_input: None,
            warned_no_model_once: false,
            next_generation: 1,
            status_banner: None,
        }
    }
}

impl InlineAiState {
    pub(crate) fn clear_ephemeral(&mut self) {
        self.active_ghost = None;
        self.in_flight = None;
        self.pending_debounce = None;
        self.ready_dispatch = None;
        self.prompt_anchor = None;
        self.line_dirty_by_typing = false;
        self.dismissed_input = None;
        self.status_banner = None;
        self.next_generation = self.next_generation.saturating_add(1);
    }

    pub(crate) fn cancel_requests(&mut self) {
        self.in_flight = None;
        self.pending_debounce = None;
        self.ready_dispatch = None;
        self.next_generation = self.next_generation.saturating_add(1);
    }

    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        self.pending_debounce
            .as_ref()
            .map(|(t, _)| *t)
            .into_iter()
            .chain(self.status_banner.as_ref().map(|b| b.expires_at))
            .min()
    }

    pub(crate) fn has_visible_chrome(&self) -> bool {
        self.active_ghost.is_some() || self.in_flight.is_some() || self.status_banner.is_some()
    }

    pub(crate) fn set_banner(
        &mut self,
        text: impl Into<String>,
        tone: InlineAiPillTone,
        ttl: Duration,
    ) {
        self.status_banner = Some(InlineAiBanner {
            text: text.into(),
            tone,
            expires_at: Instant::now() + ttl,
        });
    }

    pub(crate) fn allocate_generation(&mut self) -> u64 {
        let gen = self.next_generation;
        self.next_generation = self.next_generation.saturating_add(1);
        gen
    }

    pub(crate) fn note_text_committed(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if text.contains('\r') || text.contains('\n') {
            self.line_dirty_by_typing = false;
            self.active_ghost = None;
            self.cancel_requests();
        } else {
            self.line_dirty_by_typing = true;
        }
    }

    pub(crate) fn note_key_forwarded(&mut self, key: &crate::input::TerminalKey) {
        let is_ctrl_reset = key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(
                key.code,
                KeyCode::Char('c' | 'C' | 'd' | 'D' | 'u' | 'U' | 'l' | 'L')
            );
        if is_ctrl_reset
            || matches!(
                key.code,
                KeyCode::Enter | KeyCode::Up | KeyCode::Down | KeyCode::Tab
            )
        {
            self.line_dirty_by_typing = false;
            self.active_ghost = None;
            self.dismissed_input = None;
            self.cancel_requests();
            return;
        }
        if matches!(
            key.code,
            KeyCode::Backspace | KeyCode::Delete | KeyCode::Home | KeyCode::End | KeyCode::Left
        ) {
            self.active_ghost = None;
            if matches!(key.code, KeyCode::Backspace | KeyCode::Delete) {
                self.line_dirty_by_typing = true;
            }
            return;
        }
        if let KeyCode::Char(_) = key.code {
            if !key.modifiers.contains(KeyModifiers::CONTROL)
                && !key.modifiers.contains(KeyModifiers::ALT)
                && !key.modifiers.contains(KeyModifiers::SUPER)
            {
                self.line_dirty_by_typing = true;
            }
        }
    }

    pub(crate) fn top_bar_pill(
        &self,
        telemetry: &LiveTelemetrySnapshot,
    ) -> (String, InlineAiPillTone) {
        if !self.enabled {
            return (" ⏸ IA: pausa ▾ ".to_string(), InlineAiPillTone::Muted);
        }
        if self.in_flight.is_some() {
            return (" ⟳ IA pensando… ".to_string(), InlineAiPillTone::Accent);
        }
        if self.active_ghost.is_some() {
            return (" ✦ IA [Tab] ".to_string(), InlineAiPillTone::Online);
        }
        if telemetry.ai_online {
            let (pill, _) = telemetry.top_bar_ai_pill();
            return (pill, InlineAiPillTone::Online);
        }
        if telemetry.ai_server_up_no_model {
            return (
                " ⚠ IA: sin modelo ▾ ".to_string(),
                InlineAiPillTone::Warning,
            );
        }
        let (pill, _) = telemetry.top_bar_ai_pill();
        (pill, InlineAiPillTone::Muted)
    }

    pub(crate) fn sidebar_line(
        &self,
        telemetry: &LiveTelemetrySnapshot,
    ) -> (String, InlineAiPillTone) {
        if !self.enabled {
            return (" ⏸ IA: en pausa".to_string(), InlineAiPillTone::Muted);
        }
        if self.in_flight.is_some() {
            return (" ⟳ IA pensando…".to_string(), InlineAiPillTone::Accent);
        }
        if self.active_ghost.is_some() {
            return (" ✦ sugerencia [Tab]".to_string(), InlineAiPillTone::Online);
        }
        if telemetry.ai_online {
            let model = if telemetry.ai_model.is_empty() {
                telemetry.ai_label.clone()
            } else {
                short_model_name(&telemetry.ai_model)
            };
            let line = if model.is_empty() {
                " ● modelo: activo ▾".to_string()
            } else {
                format!(" ● {model} ▾")
            };
            return (line, InlineAiPillTone::Online);
        }
        if telemetry.ai_server_up_no_model {
            return (" ⚠ IA: sin modelo".to_string(), InlineAiPillTone::Warning);
        }
        if !telemetry.ai_models.is_empty() {
            return (
                format!(" ○ {} modelos ▾", telemetry.ai_models.len()),
                InlineAiPillTone::Accent,
            );
        }
        (" ○ elegir modelo ▾".to_string(), InlineAiPillTone::Muted)
    }

    pub(crate) fn bottom_status_text(
        &self,
        telemetry: &LiveTelemetrySnapshot,
    ) -> Option<(String, InlineAiPillTone)> {
        if let Some(req) = self.in_flight.as_ref() {
            let source = telemetry.ai_source_badge();
            return Some((
                format!(
                    " ⟳ IA local ({source}) generando comando para «{}»…  Esc cancelar",
                    truncate_preview(&req.typed_input, 28)
                ),
                InlineAiPillTone::Accent,
            ));
        }
        if let Some(ghost) = self.active_ghost.as_ref() {
            let text = match &ghost.kind {
                InlineGhostKind::Suffix { .. } => format!(
                    " ✦ {} · Tab/→ aceptar · Ctrl+G reescribir · Esc ocultar",
                    ghost.source_label
                ),
                InlineGhostKind::ReplaceLine {
                    commented_danger: true,
                    ..
                } => format!(
                    " ⚠ {} (comando peligroso comentado) · Tab insertar · Esc descartar",
                    ghost.source_label
                ),
                InlineGhostKind::ReplaceLine { .. } => format!(
                    " ✦ {} · Tab/Ctrl+G reemplazar línea · Esc descartar",
                    ghost.source_label
                ),
            };
            let tone = if matches!(
                ghost.kind,
                InlineGhostKind::ReplaceLine {
                    commented_danger: true,
                    ..
                }
            ) {
                InlineAiPillTone::Warning
            } else {
                InlineAiPillTone::Online
            };
            return Some((text, tone));
        }
        if let Some(banner) = self.status_banner.as_ref() {
            return Some((banner.text.clone(), banner.tone));
        }
        None
    }

    pub(crate) fn sync_from_surface(
        &mut self,
        snapshot: Option<&ClientShellSnapshot>,
        surface: Option<&PaneSurfaceFrame>,
        focused_pane_id: Option<&str>,
        telemetry: &LiveTelemetrySnapshot,
        now: Instant,
    ) -> bool {
        let Some(ctx) = extract_focused_prompt_context(
            snapshot,
            surface,
            focused_pane_id,
            self.prompt_anchor.as_ref(),
        ) else {
            let changed = self.active_ghost.is_some()
                || self.in_flight.is_some()
                || self.pending_debounce.is_some()
                || self.ready_dispatch.is_some();
            self.active_ghost = None;
            self.cancel_requests();
            return changed;
        };

        self.prompt_anchor = Some(PromptAnchor {
            pane_id: ctx.pane_id.clone(),
            row: ctx.cursor_y,
            prefix: ctx.prompt_prefix.clone(),
        });

        if is_secret_prompt(&ctx.prompt_prefix) || !ctx.rest_blank {
            let changed = self.active_ghost.is_some()
                || self.in_flight.is_some()
                || self.pending_debounce.is_some();
            self.active_ghost = None;
            self.cancel_requests();
            return changed;
        }

        // Preserve or advance existing suffix ghost when typing matches its prefix.
        let mut keep_or_advanced = false;
        let mut clear_ghost = false;
        if let Some(ghost) = self.active_ghost.as_mut() {
            if ghost.pane_id == ctx.pane_id && ghost.cursor_y == ctx.cursor_y {
                if ctx.typed_input == ghost.typed_input && ctx.cursor_x == ghost.cursor_x {
                    keep_or_advanced = true;
                } else if let InlineGhostKind::Suffix { suffix } = &mut ghost.kind {
                    if ctx.typed_input.starts_with(&ghost.typed_input) {
                        let added = &ctx.typed_input[ghost.typed_input.len()..];
                        if !added.is_empty() && suffix.starts_with(added) {
                            *suffix = suffix[added.len()..].to_string();
                            ghost.typed_input = ctx.typed_input.clone();
                            ghost.cursor_x = ctx.cursor_x;
                            if suffix.is_empty() {
                                clear_ghost = true;
                                self.line_dirty_by_typing = false;
                            } else {
                                keep_or_advanced = true;
                            }
                        } else {
                            clear_ghost = true;
                        }
                    } else {
                        clear_ghost = true;
                    }
                } else {
                    clear_ghost = true;
                }
            } else {
                clear_ghost = true;
            }
        }
        if clear_ghost {
            self.active_ghost = None;
        }
        if keep_or_advanced {
            return true;
        }

        if let Some(dismissed) = self.dismissed_input.as_ref() {
            if dismissed.0 == ctx.pane_id && dismissed.1 == ctx.typed_input {
                return clear_ghost;
            }
            self.dismissed_input = None;
        }

        if let Some(flight) = self.in_flight.as_ref() {
            if flight.pane_id == ctx.pane_id
                && flight.typed_input == ctx.typed_input
                && flight.cursor_y == ctx.cursor_y
            {
                return clear_ghost;
            }
        }

        if !self.enabled || !self.line_dirty_by_typing || ctx.typed_input.trim().chars().count() < 2
        {
            self.pending_debounce = None;
            return clear_ghost;
        }

        if !telemetry.ai_online {
            if telemetry.ai_server_up_no_model && !self.warned_no_model_once {
                self.warned_no_model_once = true;
                self.set_banner(
                    " ⚠ IA local encendida sin modelos — pulsa Ctrl+G para sugerir `ollama pull llama3.2` ",
                    InlineAiPillTone::Warning,
                    BANNER_LONG_TTL,
                );
                return true;
            }
            self.pending_debounce = None;
            return clear_ghost;
        }

        let already_debounced = self.pending_debounce.as_ref().is_some_and(|(_, req)| {
            req.pane_id == ctx.pane_id
                && req.typed_input == ctx.typed_input
                && req.cursor_y == ctx.cursor_y
                && !req.force_transform
        });
        if !already_debounced {
            let gen = self.allocate_generation();
            let req = PendingAiRequest {
                generation: gen,
                pane_id: ctx.pane_id,
                cursor_x: ctx.cursor_x,
                cursor_y: ctx.cursor_y,
                typed_input: ctx.typed_input,
                cwd: ctx.cwd,
                shell_dialect: ctx.shell_dialect,
                force_transform: false,
                auto_apply: false,
            };
            self.pending_debounce = Some((now + DEBOUNCE_DELAY, req));
        }
        clear_ghost
    }
}

pub(crate) fn truncate_preview(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    let count = trimmed.chars().count();
    if count <= max_chars {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{prefix}…")
}

pub(crate) fn extract_focused_prompt_context(
    snapshot: Option<&ClientShellSnapshot>,
    surface: Option<&PaneSurfaceFrame>,
    focused_pane_id: Option<&str>,
    anchor: Option<&PromptAnchor>,
) -> Option<FocusedPromptContext> {
    let snapshot = snapshot?;
    let surface = surface?;
    let pane = surface.panes.iter().find(|p| p.focused).or_else(|| {
        focused_pane_id.and_then(|id| surface.panes.iter().find(|p| p.pane_id == id))
    })?;

    if pane.alternate_screen_active || pane.scroll.is_some_and(|s| s.offset_from_bottom > 0) {
        return None;
    }
    if snapshot.agents.iter().any(|a| a.pane_id == pane.pane_id) {
        return None;
    }

    let cursor = surface.frame.cursor.as_ref().filter(|c| c.visible)?;
    let inner = pane.inner_rect;
    if inner.width < 8
        || inner.height == 0
        || cursor.x < inner.x
        || cursor.x > inner.x.saturating_add(inner.width)
        || cursor.y < inner.y
        || cursor.y >= inner.y.saturating_add(inner.height)
    {
        return None;
    }

    let left_text = row_cells_text(&surface.frame, inner.x, cursor.x, cursor.y);
    let rest_blank = row_tail_is_blank(
        &surface.frame,
        cursor.x,
        inner.x.saturating_add(inner.width),
        cursor.y,
    );

    let split_idx = if let Some(anch) = anchor.filter(|a| {
        a.pane_id == pane.pane_id && a.row == cursor.y && left_text.starts_with(&a.prefix)
    }) {
        Some(anch.prefix.len())
    } else {
        extract_shell_input_from_row(&left_text).map(|(idx, _)| idx)
    }?;

    let prompt_prefix = left_text[..split_idx].to_string();
    let typed_input = left_text[split_idx..].to_string();
    let snap_pane = snapshot.panes.iter().find(|p| p.pane_id == pane.pane_id);
    let cwd = snap_pane.and_then(|p| p.foreground_cwd.clone().or_else(|| p.cwd.clone()));
    let pane_label = snap_pane.and_then(|p| p.label.as_deref());
    let shell_dialect = detect_shell_dialect(&prompt_prefix, pane_label);

    Some(FocusedPromptContext {
        pane_id: pane.pane_id.clone(),
        cursor_x: cursor.x,
        cursor_y: cursor.y,
        prompt_prefix,
        typed_input,
        rest_blank,
        cwd,
        shell_dialect,
    })
}

pub(crate) fn row_cells_text(frame: &FrameData, start_x: u16, end_x: u16, y: u16) -> String {
    if y >= frame.height || start_x >= end_x {
        return String::new();
    }
    let clamped_end = end_x.min(frame.width);
    let mut out = String::new();
    for x in start_x..clamped_end {
        let idx = usize::from(y) * usize::from(frame.width) + usize::from(x);
        if let Some(cell) = frame.cells.get(idx) {
            if cell.skip {
                continue;
            }
            if cell.symbol.is_empty() {
                out.push(' ');
            } else {
                out.push_str(&cell.symbol);
            }
        }
    }
    out
}

pub(crate) fn row_tail_is_blank(frame: &FrameData, start_x: u16, end_x: u16, y: u16) -> bool {
    if y >= frame.height || start_x >= end_x {
        return true;
    }
    let clamped_end = end_x.min(frame.width);
    for x in start_x..clamped_end {
        let idx = usize::from(y) * usize::from(frame.width) + usize::from(x);
        if let Some(cell) = frame.cells.get(idx) {
            if !cell.skip && !cell.symbol.is_empty() && cell.symbol != " " {
                return false;
            }
        }
    }
    true
}

pub(crate) fn is_secret_prompt(prefix: &str) -> bool {
    let lower = prefix.to_ascii_lowercase();
    lower.contains("password")
        || lower.contains("passphrase")
        || lower.contains("contraseña")
        || lower.contains("secret:")
        || lower.contains("token:")
        || lower.contains("pin:")
        || lower.contains("[sudo]")
}

pub(crate) fn detect_shell_dialect(prompt_prefix: &str, pane_label: Option<&str>) -> String {
    let trimmed = prompt_prefix.trim_start();
    let label_lower = pane_label.unwrap_or("").to_ascii_lowercase();
    if trimmed.starts_with("PS ")
        || trimmed.starts_with("PS>")
        || trimmed.contains(") PS ")
        || label_lower.contains("pwsh")
        || label_lower.contains("powershell")
    {
        return "Windows PowerShell".to_string();
    }
    let bytes = trimmed.as_bytes();
    if (bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/'))
        || label_lower.contains("cmd")
    {
        return "Windows cmd.exe".to_string();
    }
    if label_lower.contains("zsh") {
        return "macOS zsh".to_string();
    }
    if label_lower.contains("bash") {
        return "Linux bash".to_string();
    }
    if cfg!(windows) {
        "Windows PowerShell".to_string()
    } else if cfg!(target_os = "macos") {
        "macOS zsh".to_string()
    } else {
        "Linux bash".to_string()
    }
}

pub(crate) fn extract_shell_input_from_row(left_of_cursor: &str) -> Option<(usize, String)> {
    // 1. PowerShell: `PS C:\Users\...> <cmd>` or `(venv) PS C:\...> <cmd>` or `PS>`
    if let Some(ps_idx) = left_of_cursor.find("PS ") {
        let before = &left_of_cursor[..ps_idx];
        let valid_before = before.is_empty()
            || ((before.ends_with(' ') || before.ends_with(')') || before.ends_with(']'))
                && !before.contains('='));
        if valid_before {
            if let Some(gt_rel) = left_of_cursor[ps_idx + 3..].find('>') {
                let mut end = ps_idx + 3 + gt_rel + 1;
                if left_of_cursor.as_bytes().get(end) == Some(&b' ') {
                    end += 1;
                }
                return Some((end, left_of_cursor[end..].to_string()));
            }
        }
    }
    if let Some(rest) = left_of_cursor.strip_prefix("PS>") {
        let end = if rest.starts_with(' ') { 4 } else { 3 };
        return Some((end, left_of_cursor[end..].to_string()));
    }

    // 2. Windows cmd.exe: `C:\Users\dev>cmd`
    let trimmed_start_bytes = left_of_cursor.len() - left_of_cursor.trim_start().len();
    let trimmed = &left_of_cursor[trimmed_start_bytes..];
    let b = trimmed.as_bytes();
    if b.len() >= 4 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
    {
        if let Some(gt_rel) = trimmed.find('>') {
            let mut end = trimmed_start_bytes + gt_rel + 1;
            if left_of_cursor.as_bytes().get(end) == Some(&b' ') {
                end += 1;
            }
            return Some((end, left_of_cursor[end..].to_string()));
        }
    }

    // 3. Modern prompts (Starship, Oh My Posh, zsh themes): ❯, ➜, λ, »
    for glyph in ["❯", "➜", "λ", "»"] {
        if let Some(idx) = left_of_cursor.find(glyph) {
            let after_idx = idx + glyph.len();
            let rest = &left_of_cursor[after_idx..];
            if rest.is_empty() || rest.starts_with(' ') {
                let end = if rest.starts_with(' ') {
                    after_idx + 1
                } else {
                    after_idx
                };
                return Some((end, left_of_cursor[end..].to_string()));
            }
        }
    }

    // 4. POSIX prompts: `$ `, `% `, `# ` or bare trailing `$`/`%`/`#`
    for sep in ["$ ", "% ", "# "] {
        if let Some(idx) = left_of_cursor.find(sep) {
            let before = &left_of_cursor[..idx];
            if idx == 0 || looks_like_prompt_prefix_head(before) {
                let end = idx + sep.len();
                return Some((end, left_of_cursor[end..].to_string()));
            }
        }
    }
    if matches!(left_of_cursor.trim_end(), "$" | "%" | "#") {
        let end = left_of_cursor.len();
        return Some((end, String::new()));
    }

    // 5. Bare `> ` at start
    if left_of_cursor == ">" {
        return Some((1, String::new()));
    }
    if let Some(rest) = left_of_cursor.strip_prefix("> ") {
        return Some((2, rest.to_string()));
    }

    None
}

fn looks_like_prompt_prefix_head(before: &str) -> bool {
    let trimmed = before.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.contains('@')
        || trimmed.ends_with(')')
        || trimmed.ends_with(']')
        || trimmed.ends_with('~')
        || trimmed.contains(':')
        || trimmed.starts_with("~/")
        || trimmed.starts_with('/')
    {
        return !trimmed.starts_with("echo ") && !trimmed.starts_with("git ");
    }
    false
}

pub(crate) fn is_dangerous_shell_command(cmd: &str) -> bool {
    let lower = cmd.to_ascii_lowercase();
    let compact: String = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    compact.contains("rm -rf /")
        || compact.contains("rm -rf ~")
        || compact.contains("rm -rf *")
        || compact.contains("rm -fr /")
        || (compact.contains("remove-item")
            && compact.contains("-recurse")
            && compact.contains("-force"))
        || compact.contains("format-volume")
        || compact.contains("format c:")
        || compact.contains("mkfs.")
        || compact.contains("mkfs ")
        || compact.contains("dd if=")
        || compact.contains("> /dev/sd")
        || compact.contains(":(){")
        || compact.contains("drop database")
        || compact.contains("drop table")
        || compact.contains("truncate table")
        || compact.starts_with("shutdown")
        || compact.starts_with("reboot")
}

pub(crate) fn looks_like_natural_language(typed: &str) -> bool {
    let trimmed = typed.trim_start();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.starts_with('#') || trimmed.starts_with('?') {
        return true;
    }
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    if words.len() < 2 {
        return false;
    }
    let first = words[0].to_ascii_lowercase();
    if words.iter().any(|w| !w.is_ascii()) {
        return true;
    }
    const INTENT_WORDS: &[&str] = &[
        "listar",
        "lista",
        "buscar",
        "busca",
        "mostrar",
        "muestra",
        "ver",
        "encontrar",
        "borrar",
        "borra",
        "eliminar",
        "elimina",
        "crear",
        "crea",
        "matar",
        "mata",
        "cerrar",
        "cierra",
        "comprobar",
        "comprueba",
        "abrir",
        "abre",
        "puertos",
        "archivos",
        "procesos",
        "como",
        "qué",
        "que",
        "cual",
        "cuales",
        "list",
        "find",
        "show",
        "search",
        "check",
        "how",
        "what",
        "which",
        "kill",
    ];
    if INTENT_WORDS.contains(&first.as_str()) {
        return true;
    }
    words.len() >= 4
        && !trimmed.contains('-')
        && !trimmed.contains('/')
        && !trimmed.contains('\\')
        && !trimmed.contains('|')
}

pub(crate) fn classify_suggestion(
    typed_input: &str,
    raw_cmd: &str,
    force_transform: bool,
) -> Option<InlineGhostKind> {
    let cmd = raw_cmd.trim();
    if cmd.is_empty() || cmd == typed_input.trim() {
        return None;
    }

    if is_dangerous_shell_command(cmd) {
        if !force_transform {
            return None;
        }
        return Some(InlineGhostKind::ReplaceLine {
            command: format!("# {cmd}"),
            erase_chars: typed_input.chars().count(),
            commented_danger: true,
        });
    }

    if cmd.starts_with(typed_input) && cmd.len() > typed_input.len() {
        return Some(InlineGhostKind::Suffix {
            suffix: cmd[typed_input.len()..].to_string(),
        });
    }

    let trimmed_start = typed_input.trim_start();
    if !trimmed_start.is_empty()
        && cmd.starts_with(trimmed_start)
        && cmd.len() > trimmed_start.len()
    {
        return Some(InlineGhostKind::Suffix {
            suffix: cmd[trimmed_start.len()..].to_string(),
        });
    }

    if force_transform
        || looks_like_natural_language(typed_input)
        || (trimmed_start.chars().count() >= 3
            && cmd
                .to_ascii_lowercase()
                .starts_with(&trimmed_start.to_ascii_lowercase()))
    {
        return Some(InlineGhostKind::ReplaceLine {
            command: cmd.to_string(),
            erase_chars: typed_input.chars().count(),
            commented_danger: false,
        });
    }

    None
}

#[derive(Clone, Debug)]
pub(crate) struct AiWorkItem {
    pub request: PendingAiRequest,
    pub endpoint_hint: Option<LocalAiEndpoint>,
}

#[derive(Clone, Debug)]
pub(crate) struct AiWorkResult {
    pub generation: u64,
    pub pane_id: String,
    pub typed_input: String,
    pub force_transform: bool,
    pub auto_apply: bool,
    pub suggestion: Result<Option<(InlineGhostKind, String)>, String>,
}

pub(crate) struct InlineAiWorker {
    tx: mpsc::Sender<AiWorkItem>,
    rx: Mutex<mpsc::Receiver<AiWorkResult>>,
    latest_generation: Arc<AtomicU64>,
}

impl InlineAiWorker {
    pub(in crate::client) fn spawn(
        wakeup_tx: tokio::sync::mpsc::Sender<crate::client::ClientLoopEvent>,
    ) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<AiWorkItem>();
        let (res_tx, res_rx) = mpsc::channel::<AiWorkResult>();
        let latest_generation = Arc::new(AtomicU64::new(0));
        let worker_latest = Arc::clone(&latest_generation);

        let _ = std::thread::Builder::new()
            .name("velm-inline-ai".into())
            .spawn(move || {
                while let Ok(item) = req_rx.recv() {
                    if item.request.generation < worker_latest.load(Ordering::Acquire) {
                        continue;
                    }
                    let req = item.request;
                    let resolved = match item.endpoint_hint {
                        Some(ep) => Ok(ep),
                        None => match probe_local_ai() {
                            LocalAiProbeOutcome::Ready(ep) => Ok(ep),
                            LocalAiProbeOutcome::ServerWithoutModels { label, .. } => Err(format!(
                                "{label} no tiene modelos instalados (ejecuta `ollama pull llama3.2`)"
                            )),
                            LocalAiProbeOutcome::Offline => {
                                Err("IA local sin conectar en 127.0.0.1".to_string())
                            }
                        },
                    };

                    let suggestion = match resolved {
                        Ok(ep) => {
                            let badge = format!(
                                "{} · {}",
                                ep.label,
                                short_model_name(&ep.model)
                            );
                            match request_inline_completion(
                                &ep,
                                &req.shell_dialect,
                                req.cwd.as_deref(),
                                &req.typed_input,
                                req.force_transform,
                            ) {
                                Ok(Some(cmd)) => {
                                    Ok(classify_suggestion(&req.typed_input, &cmd, req.force_transform)
                                        .map(|kind| (kind, badge)))
                                }
                                Ok(None) => Ok(None),
                                Err(err) => Err(err),
                            }
                        }
                        Err(err) => Err(err),
                    };

                    if req.generation < worker_latest.load(Ordering::Acquire) {
                        continue;
                    }

                    let _ = res_tx.send(AiWorkResult {
                        generation: req.generation,
                        pane_id: req.pane_id,
                        typed_input: req.typed_input,
                        force_transform: req.force_transform,
                        auto_apply: req.auto_apply,
                        suggestion,
                    });
                    let _ = wakeup_tx.try_send(crate::client::ClientLoopEvent::Timer);
                }
            });

        Self {
            tx: req_tx,
            rx: Mutex::new(res_rx),
            latest_generation,
        }
    }

    pub(crate) fn submit(&self, request: PendingAiRequest, telemetry: &LiveTelemetrySnapshot) {
        self.latest_generation
            .store(request.generation, Ordering::Release);
        let endpoint_hint = if telemetry.ai_online
            && !telemetry.ai_base_url.is_empty()
            && !telemetry.ai_model.is_empty()
        {
            resolve_loopback_http_url(&telemetry.ai_base_url)
                .ok()
                .map(|(addr, _, normalized)| LocalAiEndpoint {
                    label: if telemetry.ai_label.is_empty() {
                        "IA local".to_string()
                    } else {
                        telemetry.ai_label.clone()
                    },
                    base_url: normalized,
                    addr,
                    model: telemetry.ai_model.clone(),
                })
        } else {
            None
        };
        let _ = self.tx.send(AiWorkItem {
            request,
            endpoint_hint,
        });
    }

    pub(crate) fn try_recv(&self) -> Option<AiWorkResult> {
        self.rx.try_lock().ok().and_then(|rx| rx.try_recv().ok())
    }
}

pub(crate) fn try_spawn_background_ollama() -> bool {
    let Some(exe) = crate::integration::resolve_agent_executable(&["ollama"]) else {
        return false;
    };
    let mut cmd = Command::new(exe);
    cmd.arg("serve")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{CellData, ClientShellPane, CursorState, PaneSurfacePane, SurfaceRect};

    #[test]
    fn extracts_powershell_cmd_posix_and_starship_prompts() {
        assert_eq!(
            extract_shell_input_from_row(r"PS C:\Users\VersusPC> git st"),
            Some((22, "git st".to_string()))
        );
        assert_eq!(
            extract_shell_input_from_row(r"PS C:\work> echo hi > out.txt"),
            Some((12, "echo hi > out.txt".to_string()))
        );
        assert_eq!(
            extract_shell_input_from_row(r"C:\dev>dir"),
            Some((7, "dir".to_string()))
        );
        assert_eq!(
            extract_shell_input_from_row("~/velm ❯ listar puertos"),
            Some((11, "listar puertos".to_string()))
        );
        assert_eq!(
            extract_shell_input_from_row("user@host:~/repo$ ls -la"),
            Some((18, "ls -la".to_string()))
        );
        assert_eq!(
            extract_shell_input_from_row("plain output without prompt"),
            None
        );
    }

    #[test]
    fn classifies_suffix_natural_language_and_danger() {
        assert_eq!(
            classify_suggestion("git st", "git status --short", false),
            Some(InlineGhostKind::Suffix {
                suffix: "atus --short".to_string(),
            })
        );
        assert_eq!(
            classify_suggestion(
                "listar puertos abiertos",
                "Get-NetTCPConnection -State Listen",
                false
            ),
            Some(InlineGhostKind::ReplaceLine {
                command: "Get-NetTCPConnection -State Listen".to_string(),
                erase_chars: 23,
                commented_danger: false,
            })
        );
        assert_eq!(classify_suggestion("limpiar", "rm -rf /", false), None);
        assert_eq!(
            classify_suggestion("limpiar", "rm -rf /", true),
            Some(InlineGhostKind::ReplaceLine {
                command: "# rm -rf /".to_string(),
                erase_chars: 7,
                commented_danger: true,
            })
        );
    }

    #[test]
    fn password_prompt_suppresses_inline_ai_and_suffix_advances_on_typing() {
        fn make_surface(line: &str, cursor_x: u16) -> (ClientShellSnapshot, PaneSurfaceFrame) {
            let width = 60u16;
            let height = 5u16;
            let mut cells = vec![
                CellData {
                    symbol: " ".to_string(),
                    fg: 0,
                    bg: 0,
                    modifier: 0,
                    skip: false,
                    hyperlink: None,
                };
                usize::from(width) * usize::from(height)
            ];
            for (idx, ch) in line.chars().enumerate() {
                if idx < usize::from(width) {
                    cells[idx].symbol = ch.to_string();
                }
            }
            let snap = ClientShellSnapshot {
                panes: vec![ClientShellPane {
                    pane_id: "pane-1".into(),
                    workspace_id: "ws-1".into(),
                    tab_id: "tab-1".into(),
                    label: Some("powershell".into()),
                    cwd: Some("C:\\repo".into()),
                    foreground_cwd: Some("C:\\repo".into()),
                    focused: true,
                    right_click_passthrough: false,
                }],
                boot_id: "b".into(),
                revision: 0,
                config_diagnostic: None,
                product_announcement: None,
                update_available: None,
                update_install_command: String::new(),
                server_keybindings_toml: None,
                latest_release_notes_available: false,
                integration_updates_available: false,
                worktree_directory: String::new(),
                release_notes: None,
                focused_workspace_id: Some("ws-1".into()),
                focused_tab_id: Some("tab-1".into()),
                focused_pane_id: Some("pane-1".into()),
                tab_bar_right: vec![],
                tab_bar_right_separator: String::new(),
                agent_view_label: None,
                agent_order: vec![],
                workspaces: vec![],
                tabs: vec![],
                agents: vec![],
                commands: vec![],
            };
            let surface = PaneSurfaceFrame {
                boot_id: "b".into(),
                projection_revision: 0,
                surface_revision: 1,
                frame: FrameData {
                    cells,
                    width,
                    height,
                    cursor: Some(CursorState {
                        x: cursor_x,
                        y: 0,
                        visible: true,
                        shape: 0,
                    }),
                    hyperlinks: vec![],
                    graphics: vec![],
                },
                panes: vec![PaneSurfacePane {
                    pane_id: "pane-1".into(),
                    content_revision: 1,
                    rect: SurfaceRect {
                        x: 0,
                        y: 0,
                        width,
                        height,
                    },
                    inner_rect: SurfaceRect {
                        x: 0,
                        y: 0,
                        width,
                        height,
                    },
                    scrollbar_rect: None,
                    scroll: None,
                    focused: true,
                    mouse_reporting: false,
                    sgr_pixel_mouse: false,
                    alternate_screen_active: false,
                    pixel_width: 0,
                    pixel_height: 0,
                }],
                splits: vec![],
                popup: None,
                graphics: Default::default(),
            };
            (snap, surface)
        }

        let mut ai = InlineAiState::default();
        let telemetry = LiveTelemetrySnapshot {
            probed: true,
            ai_online: true,
            ai_label: "Ollama".into(),
            ai_model: "llama3.2".into(),
            ..Default::default()
        };

        // 1. Secret prompt suppresses any suggestion even with a prompt delimiter
        let (snap_pw, surf_pw) = make_surface("Password [sudo] > git", 21);
        ai.line_dirty_by_typing = true;
        ai.sync_from_surface(
            Some(&snap_pw),
            Some(&surf_pw),
            Some("pane-1"),
            &telemetry,
            Instant::now(),
        );
        assert!(ai.pending_debounce.is_none());

        // 2. Suffix advances incrementally as user continues typing matching chars
        let (snap1, surf1) = make_surface("PS C:\\repo> git st", 18);
        ai.active_ghost = Some(InlineGhostSuggestion {
            pane_id: "pane-1".into(),
            cursor_x: 18,
            cursor_y: 0,
            typed_input: "git st".into(),
            kind: InlineGhostKind::Suffix {
                suffix: "atus --short".into(),
            },
            source_label: "Ollama · llama3.2".into(),
        });
        let (snap2, surf2) = make_surface("PS C:\\repo> git sta", 19);
        ai.sync_from_surface(
            Some(&snap1),
            Some(&surf1),
            Some("pane-1"),
            &telemetry,
            Instant::now(),
        );
        ai.sync_from_surface(
            Some(&snap2),
            Some(&surf2),
            Some("pane-1"),
            &telemetry,
            Instant::now(),
        );
        assert_eq!(
            ai.active_ghost.as_ref().map(|g| &g.kind),
            Some(&InlineGhostKind::Suffix {
                suffix: "tus --short".into(),
            })
        );
    }
}
