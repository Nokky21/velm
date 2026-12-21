use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use unicode_width::UnicodeWidthStr;

use crate::app::state::Palette;
use crate::client::chat::{ChatRole, ChatState};
use crate::client::live_telemetry::LiveTelemetrySnapshot;
use crate::protocol::CursorState;

const MAX_COLUMN_WIDTH: u16 = 92;

pub(super) struct ChatViewRender {
    pub(super) cursor: Option<CursorState>,
    pub(super) run_command_rect: Rect,
}

fn contrast_fg(palette: &Palette) -> Color {
    match palette.panel_bg {
        Color::Reset => palette.surface_dim,
        c => c,
    }
}

fn put_text(buffer: &mut Buffer, x: u16, y: u16, max_w: u16, text: &str, style: Style) {
    if max_w == 0 || y >= buffer.area.bottom() {
        return;
    }
    buffer.set_stringn(x, y, text, usize::from(max_w), style);
}

fn draw_rounded_box(buffer: &mut Buffer, area: Rect, border_style: Style, bg: Color) {
    if area.width < 2 || area.height < 2 {
        return;
    }
    buffer.set_style(area, Style::default().bg(bg));
    let right = area.right() - 1;
    let bottom = area.bottom() - 1;
    buffer[(area.x, area.y)]
        .set_symbol("╭")
        .set_style(border_style);
    buffer[(right, area.y)]
        .set_symbol("╮")
        .set_style(border_style);
    buffer[(area.x, bottom)]
        .set_symbol("╰")
        .set_style(border_style);
    buffer[(right, bottom)]
        .set_symbol("╯")
        .set_style(border_style);
    for x in area.x + 1..right {
        buffer[(x, area.y)].set_symbol("─").set_style(border_style);
        buffer[(x, bottom)].set_symbol("─").set_style(border_style);
    }
    for y in area.y + 1..bottom {
        buffer[(area.x, y)].set_symbol("│").set_style(border_style);
        buffer[(right, y)].set_symbol("│").set_style(border_style);
    }
}

fn wrap_text(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return vec![String::new()];
    }
    let mut lines = Vec::new();
    for raw in text.lines() {
        if raw.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        let mut cur_w = 0usize;
        for ch in raw.chars() {
            let cw = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
            if cur_w + cw > width && !current.is_empty() {
                lines.push(std::mem::take(&mut current));
                cur_w = 0;
            }
            current.push(ch);
            cur_w += cw;
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

enum StyledLineKind {
    Blank,
    UserBar(String),
    AssistantHeader(String),
    SystemText { text: String, is_error: bool },
    Heading(String),
    Bullet(String),
    Plain(String),
    CodeFenceLabel(String),
    CodeLine(String),
    RunCommandPill { label: String, dangerous: bool },
}

fn build_transcript_lines(chat: &ChatState, col_w: usize) -> Vec<StyledLineKind> {
    let inner_w = col_w.saturating_sub(4).max(16);
    let mut out = Vec::new();
    let total = chat.entries.len();

    for (idx, entry) in chat.entries.iter().enumerate() {
        if idx > 0 {
            out.push(StyledLineKind::Blank);
        }
        match entry.role {
            ChatRole::User => {
                for line in wrap_text(&entry.content, inner_w) {
                    out.push(StyledLineKind::UserBar(line));
                }
            }
            ChatRole::System => {
                for line in wrap_text(&entry.content, inner_w) {
                    out.push(StyledLineKind::SystemText {
                        text: line,
                        is_error: entry.is_error,
                    });
                }
            }
            ChatRole::Assistant => {
                let header = if idx + 1 == total && chat.streaming {
                    let status = if chat.thinking {
                        "pensando..."
                    } else {
                        "generando..."
                    };
                    match entry.model_label.as_deref() {
                        Some(m) => format!("velm · {m} · {status}"),
                        None => format!("velm · {status}"),
                    }
                } else {
                    match entry.model_label.as_deref() {
                        Some(m) => format!("velm · {m}"),
                        None => "velm".to_string(),
                    }
                };
                out.push(StyledLineKind::AssistantHeader(header));

                if entry.content.is_empty() && chat.streaming && idx + 1 == total {
                    let wait = if chat.thinking {
                        "razonando respuesta..."
                    } else {
                        "esperando primer token..."
                    };
                    out.push(StyledLineKind::SystemText {
                        text: wait.to_string(),
                        is_error: false,
                    });
                    continue;
                }

                let mut in_code = false;
                for raw in entry.content.lines() {
                    let trimmed = raw.trim();
                    if let Some(rest) = trimmed.strip_prefix("```") {
                        if !in_code {
                            in_code = true;
                            let lang = rest.split_whitespace().next().unwrap_or("codigo");
                            out.push(StyledLineKind::CodeFenceLabel(lang.to_string()));
                        } else {
                            in_code = false;
                        }
                        continue;
                    }
                    if in_code {
                        for code_line in wrap_text(raw, inner_w.saturating_sub(2)) {
                            out.push(StyledLineKind::CodeLine(code_line));
                        }
                    } else if let Some(h) = trimmed
                        .strip_prefix("### ")
                        .or_else(|| trimmed.strip_prefix("## "))
                        .or_else(|| trimmed.strip_prefix("# "))
                    {
                        for line in wrap_text(h, inner_w) {
                            out.push(StyledLineKind::Heading(line));
                        }
                    } else if let Some(b) = trimmed
                        .strip_prefix("- ")
                        .or_else(|| trimmed.strip_prefix("* "))
                    {
                        for (bi, line) in wrap_text(b, inner_w.saturating_sub(2))
                            .into_iter()
                            .enumerate()
                        {
                            if bi == 0 {
                                out.push(StyledLineKind::Bullet(format!("• {line}")));
                            } else {
                                out.push(StyledLineKind::Bullet(format!("  {line}")));
                            }
                        }
                    } else if trimmed.is_empty() {
                        out.push(StyledLineKind::Blank);
                    } else {
                        for line in wrap_text(raw, inner_w) {
                            out.push(StyledLineKind::Plain(line));
                        }
                    }
                }

                if idx + 1 == total && !chat.streaming {
                    if let Some(cmd) = entry.extracted_command.as_ref() {
                        let label = if cmd.dangerous {
                            " [ Revisar comando peligroso (Ctrl+R) ] ".to_string()
                        } else {
                            " [ Insertar en terminal (Ctrl+R) ] ".to_string()
                        };
                        out.push(StyledLineKind::Blank);
                        out.push(StyledLineKind::RunCommandPill {
                            label,
                            dangerous: cmd.dangerous,
                        });
                    }
                }
            }
        }
    }

    out
}

fn render_inline_code_line(
    buffer: &mut Buffer,
    x: u16,
    y: u16,
    max_w: u16,
    text: &str,
    base_style: Style,
    code_style: Style,
) {
    let mut col = x;
    let end = x.saturating_add(max_w);
    let mut in_code = false;
    for part in text.split('`') {
        if col >= end {
            break;
        }
        if !part.is_empty() {
            let style = if in_code { code_style } else { base_style };
            let rem = end.saturating_sub(col);
            buffer.set_stringn(col, y, part, usize::from(rem), style);
            col = col.saturating_add(
                u16::try_from(UnicodeWidthStr::width(part))
                    .unwrap_or(u16::MAX)
                    .min(rem),
            );
        }
        in_code = !in_code;
    }
}

fn render_composer(
    buffer: &mut Buffer,
    box_rect: Rect,
    chat: &ChatState,
    palette: &Palette,
) -> Option<CursorState> {
    let border_fg = if chat.streaming {
        palette.accent
    } else {
        palette.surface_dim
    };
    let card_bg = if palette.sidebar_bg == ratatui::style::Color::Reset {
        palette.surface0
    } else {
        palette.sidebar_bg
    };
    draw_rounded_box(
        buffer,
        box_rect,
        Style::default().fg(border_fg).bg(card_bg),
        card_bg,
    );

    if box_rect.width < 6 || box_rect.height < 3 {
        return None;
    }
    let y = box_rect.y + 1;
    let prompt_x = box_rect.x + 2;
    let prompt_style = Style::default()
        .fg(palette.accent)
        .bg(card_bg)
        .add_modifier(Modifier::BOLD);
    put_text(buffer, prompt_x, y, 2, "> ", prompt_style);

    let field_x = prompt_x + 2;
    let field_w = box_rect.right().saturating_sub(field_x + 2);
    if field_w == 0 {
        return None;
    }

    if chat.input.is_empty() {
        let placeholder = if chat.streaming {
            "generando... Esc para cancelar"
        } else {
            "pregunta algo o usa /help para comandos..."
        };
        put_text(
            buffer,
            field_x,
            y,
            field_w,
            placeholder,
            Style::default().fg(palette.overlay0).bg(card_bg),
        );
        return Some(CursorState {
            x: field_x,
            y,
            visible: true,
            shape: 6,
        });
    }

    let cursor_byte = chat.cursor.min(chat.input.len());
    let prefix = if chat.input.is_char_boundary(cursor_byte) {
        &chat.input[..cursor_byte]
    } else {
        &chat.input
    };
    let prefix_w = UnicodeWidthStr::width(prefix);
    let visible_max = usize::from(field_w.saturating_sub(1));

    // Horizontally scroll composer text so cursor stays visible.
    let mut start_byte = 0usize;
    let mut skip_w = prefix_w.saturating_sub(visible_max);
    while skip_w > 0 && start_byte < cursor_byte {
        if let Some(ch) = chat.input[start_byte..].chars().next() {
            let cw = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
            start_byte += ch.len_utf8();
            skip_w = skip_w.saturating_sub(cw);
        } else {
            break;
        }
    }

    let visible_slice = &chat.input[start_byte..];
    put_text(
        buffer,
        field_x,
        y,
        field_w,
        visible_slice,
        Style::default().fg(palette.text).bg(card_bg),
    );
    let cursor_offset = UnicodeWidthStr::width(&chat.input[start_byte..cursor_byte])
        .min(usize::from(field_w.saturating_sub(1))) as u16;
    Some(CursorState {
        x: field_x + cursor_offset,
        y,
        visible: true,
        shape: 6,
    })
}

pub(super) fn render_chat_view(
    buffer: &mut Buffer,
    area: Rect,
    chat: &ChatState,
    telemetry: &LiveTelemetrySnapshot,
    palette: &Palette,
) -> ChatViewRender {
    buffer.set_style(area, Style::default().fg(palette.text).bg(palette.panel_bg));
    if area.width < 20 || area.height < 6 {
        return ChatViewRender {
            cursor: None,
            run_command_rect: Rect::default(),
        };
    }

    let col_w = area.width.saturating_sub(4).min(MAX_COLUMN_WIDTH);
    let col_x = area.x + (area.width.saturating_sub(col_w)) / 2;

    if chat.entries.is_empty() {
        // Editorial centered empty state inspired by OpenCode / Linear.
        let center_y = area.y + area.height.saturating_sub(9) / 2;
        let wordmark = "v e l m";
        let wm_w = u16::try_from(UnicodeWidthStr::width(wordmark)).unwrap_or(7);
        put_text(
            buffer,
            col_x + col_w.saturating_sub(wm_w) / 2,
            center_y,
            col_w,
            wordmark,
            Style::default()
                .fg(palette.accent)
                .bg(palette.panel_bg)
                .add_modifier(Modifier::BOLD),
        );

        let subtitle = "chat local y terminal para tus agentes";
        let sub_w = u16::try_from(UnicodeWidthStr::width(subtitle)).unwrap_or(0);
        put_text(
            buffer,
            col_x + col_w.saturating_sub(sub_w) / 2,
            center_y.saturating_add(1),
            col_w,
            subtitle,
            Style::default().fg(palette.overlay1).bg(palette.panel_bg),
        );

        let status_line = if telemetry.ai_online {
            let label = if telemetry.ai_label.is_empty() {
                "IA local"
            } else {
                &telemetry.ai_label
            };
            let model = if telemetry.ai_model.is_empty() {
                "listo"
            } else {
                &telemetry.ai_model
            };
            if col_w >= 68 {
                format!("• {label} / {model} · chat + autocompletado Tab ($0 API)")
            } else {
                format!("• {label} / {model} · loopback ($0 API)")
            }
        } else if !telemetry.ai_models.is_empty() {
            format!(
                "o {} modelo(s) en disco · pulsa Alt+M o escribe /model",
                telemetry.ai_models.len()
            )
        } else if telemetry.ai_server_up_no_model {
            "! servidor local sin modelos · pulsa Alt+M para instalar".to_string()
        } else {
            "o sin modelo activo · inicia Ollama / LM Studio o pulsa Alt+M".to_string()
        };
        let status_color = if telemetry.ai_online {
            palette.green
        } else if telemetry.ai_server_up_no_model {
            palette.yellow
        } else {
            palette.overlay0
        };
        let st_w = u16::try_from(UnicodeWidthStr::width(status_line.as_str()))
            .unwrap_or(0)
            .min(col_w);
        put_text(
            buffer,
            col_x + col_w.saturating_sub(st_w) / 2,
            center_y.saturating_add(3),
            col_w,
            &status_line,
            Style::default().fg(status_color).bg(palette.panel_bg),
        );

        let composer_rect = Rect::new(col_x, center_y.saturating_add(5), col_w, 3);
        let cursor = render_composer(buffer, composer_rect, chat, palette);

        let hint = if col_w >= 84 {
            "Enter enviar · /model modelo · /terminal consola · Alt+M modelos · Ctrl+K comandos"
        } else {
            "Enter enviar · /terminal consola · Alt+M modelos · Ctrl+K comandos"
        };
        let hint_w = u16::try_from(UnicodeWidthStr::width(hint))
            .unwrap_or(0)
            .min(col_w);
        put_text(
            buffer,
            col_x + col_w.saturating_sub(hint_w) / 2,
            composer_rect.bottom().saturating_add(1),
            col_w,
            hint,
            Style::default().fg(palette.overlay0).bg(palette.panel_bg),
        );

        return ChatViewRender {
            cursor,
            run_command_rect: Rect::default(),
        };
    }

    // Conversation view with scrollable transcript and pinned bottom composer.
    let composer_h: u16 = 3;
    let footer_h: u16 = 1;
    let composer_y = area.bottom().saturating_sub(composer_h + footer_h);
    let transcript_top = area.y.saturating_add(1);
    let transcript_h = composer_y.saturating_sub(transcript_top + 1);

    let lines = build_transcript_lines(chat, usize::from(col_w));
    let visible_rows = usize::from(transcript_h);
    let max_scroll = lines.len().saturating_sub(visible_rows);
    let effective_scroll = chat.scroll.min(max_scroll);
    let end_idx = lines.len().saturating_sub(effective_scroll);
    let start_idx = end_idx.saturating_sub(visible_rows);

    let mut run_command_rect = Rect::default();
    let code_bg = if palette.sidebar_bg == ratatui::style::Color::Reset {
        palette.surface0
    } else {
        palette.sidebar_bg
    };
    let code_style = Style::default().fg(palette.accent).bg(code_bg);
    let base_text = Style::default().fg(palette.text).bg(palette.panel_bg);

    for (row_offset, line) in lines[start_idx..end_idx].iter().enumerate() {
        let y = transcript_top.saturating_add(row_offset as u16);
        match line {
            StyledLineKind::Blank => {}
            StyledLineKind::UserBar(text) => {
                let row_rect = Rect::new(col_x, y, col_w, 1);
                buffer.set_style(row_rect, Style::default().bg(palette.surface0));
                put_text(
                    buffer,
                    col_x,
                    y,
                    2,
                    "▎ ",
                    Style::default().fg(palette.accent).bg(palette.surface0),
                );
                put_text(
                    buffer,
                    col_x + 2,
                    y,
                    col_w.saturating_sub(3),
                    text,
                    Style::default()
                        .fg(palette.text)
                        .bg(palette.surface0)
                        .add_modifier(Modifier::BOLD),
                );
            }
            StyledLineKind::AssistantHeader(text) => {
                put_text(
                    buffer,
                    col_x,
                    y,
                    col_w,
                    text,
                    Style::default()
                        .fg(palette.overlay1)
                        .bg(palette.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
            }
            StyledLineKind::SystemText { text, is_error } => {
                let fg = if *is_error {
                    palette.red
                } else {
                    palette.overlay1
                };
                put_text(
                    buffer,
                    col_x,
                    y,
                    col_w,
                    text,
                    Style::default().fg(fg).bg(palette.panel_bg),
                );
            }
            StyledLineKind::Heading(text) => {
                put_text(
                    buffer,
                    col_x,
                    y,
                    col_w,
                    text,
                    Style::default()
                        .fg(palette.accent)
                        .bg(palette.panel_bg)
                        .add_modifier(Modifier::BOLD),
                );
            }
            StyledLineKind::Bullet(text) => {
                render_inline_code_line(buffer, col_x, y, col_w, text, base_text, code_style);
            }
            StyledLineKind::Plain(text) => {
                render_inline_code_line(buffer, col_x, y, col_w, text, base_text, code_style);
            }
            StyledLineKind::CodeFenceLabel(lang) => {
                let row_rect = Rect::new(col_x, y, col_w, 1);
                buffer.set_style(row_rect, Style::default().bg(code_bg));
                put_text(
                    buffer,
                    col_x,
                    y,
                    2,
                    "│ ",
                    Style::default().fg(palette.surface_dim).bg(code_bg),
                );
                put_text(
                    buffer,
                    col_x + 2,
                    y,
                    col_w.saturating_sub(3),
                    lang,
                    Style::default().fg(palette.overlay0).bg(code_bg),
                );
            }
            StyledLineKind::CodeLine(text) => {
                let row_rect = Rect::new(col_x, y, col_w, 1);
                buffer.set_style(row_rect, Style::default().bg(code_bg));
                put_text(
                    buffer,
                    col_x,
                    y,
                    2,
                    "│ ",
                    Style::default().fg(palette.accent).bg(code_bg),
                );
                put_text(
                    buffer,
                    col_x + 2,
                    y,
                    col_w.saturating_sub(3),
                    text,
                    Style::default().fg(palette.text).bg(code_bg),
                );
            }
            StyledLineKind::RunCommandPill { label, dangerous } => {
                let w = u16::try_from(UnicodeWidthStr::width(label.as_str()))
                    .unwrap_or(0)
                    .min(col_w);
                let pill_rect = Rect::new(col_x, y, w, 1);
                let style = if *dangerous {
                    Style::default()
                        .fg(contrast_fg(palette))
                        .bg(palette.yellow)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                        .fg(contrast_fg(palette))
                        .bg(palette.accent)
                        .add_modifier(Modifier::BOLD)
                };
                put_text(
                    buffer,
                    pill_rect.x,
                    pill_rect.y,
                    pill_rect.width,
                    label,
                    style,
                );
                run_command_rect = pill_rect;
            }
        }
    }

    let composer_rect = Rect::new(col_x, composer_y, col_w, composer_h);
    let cursor = render_composer(buffer, composer_rect, chat, palette);

    let footer = if chat.streaming {
        "generando respuesta · Esc cancelar · PgUp/PgDn scroll"
    } else if chat.last_command.is_some() {
        "Enter enviar · Ctrl+R insertar comando en terminal · /terminal consola · Alt+M modelos"
    } else {
        "Enter enviar · /help comandos · /model modelo · /terminal consola · Alt+M modelos"
    };
    put_text(
        buffer,
        col_x,
        composer_rect.bottom(),
        col_w,
        footer,
        Style::default().fg(palette.overlay0).bg(palette.panel_bg),
    );

    ChatViewRender {
        cursor,
        run_command_rect,
    }
}
