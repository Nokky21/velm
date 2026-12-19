use super::*;

const TAB_SCROLL_BUTTON_WIDTH: u16 = 3;
const MIN_TAB_STRIP_WIDTH: u16 =
    MIN_TAB_WIDTH + NEW_TAB_WIDTH + TAB_SCROLL_BUTTON_WIDTH.saturating_mul(2);

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_tab_bar(
    buffer: &mut Buffer,
    area: Rect,
    snapshot: &ClientShellSnapshot,
    config: &ClientShellConfig,
    live_telemetry: &crate::client::live_telemetry::LiveTelemetrySnapshot,
    inline_ai: &crate::client::inline_ai::InlineAiState,
    chat_active: bool,
    tab_scroll: &mut usize,
    reveal_focused_tab: &mut bool,
    tab_drag_insert_index: Option<usize>,
    hits: &mut ShellHitMap,
) {
    let palette = &config.palette;
    buffer.set_style(area, Style::default().bg(palette.panel_bg));
    hits.top_bar_actions.clear();
    hits.tabs.clear();
    hits.new_tab = Rect::default();
    hits.tab_scroll_left = Rect::default();
    hits.tab_scroll_right = Rect::default();

    let mouse_chrome = config.mouse_capture;
    let content = tab_bar_content_area(snapshot, area);
    let mut x = content.x;

    let tabs = snapshot
        .tabs
        .iter()
        .filter(|tab| Some(tab.workspace_id.as_str()) == snapshot.focused_workspace_id.as_deref())
        .collect::<Vec<_>>();
    let desired_widths = tabs
        .iter()
        .map(|tab| {
            let label = tab_label(tab);
            display_width(&label).saturating_add(4).max(MIN_TAB_WIDTH)
        })
        .collect::<Vec<_>>();
    let new_tab_width = if mouse_chrome { NEW_TAB_WIDTH } else { 0 };
    let desired_total = desired_widths
        .iter()
        .copied()
        .fold(0_u16, u16::saturating_add)
        .saturating_add(tabs.len().saturating_sub(1).min(u16::MAX as usize) as u16)
        .saturating_add(new_tab_width);
    let overflow = !chat_active
        && desired_total > content.width
        && (!mouse_chrome || content.width >= MIN_TAB_STRIP_WIDTH);

    let switcher_width = display_width(" Chat ") + 1 + display_width(" Terminal ") + 2;
    let show_switcher = mouse_chrome
        && (chat_active
            || (!overflow
                && content.width >= 20
                && desired_total.saturating_add(switcher_width) <= content.width));

    if show_switcher {
        let chat_label = " Chat ";
        let chat_w = display_width(chat_label);
        let chat_rect = Rect::new(x, area.y, chat_w, 1);
        let chat_style = if chat_active {
            Style::default()
                .fg(panel_contrast_fg(palette))
                .bg(palette.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(palette.overlay1).bg(palette.surface0)
        };
        buffer.set_style(chat_rect, chat_style);
        put_text(
            buffer,
            chat_rect.x,
            chat_rect.y,
            chat_rect.width,
            chat_label,
            chat_style,
        );
        hits.top_bar_actions
            .push((chat_rect, TopBarAction::SwitchChat));
        x = chat_rect.right().saturating_add(1);

        let term_label = " Terminal ";
        let term_w = display_width(term_label);
        if x.saturating_add(term_w) <= content.right() {
            let term_rect = Rect::new(x, area.y, term_w, 1);
            let term_style = if !chat_active {
                Style::default()
                    .fg(panel_contrast_fg(palette))
                    .bg(palette.accent)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(palette.overlay1).bg(palette.surface0)
            };
            buffer.set_style(term_rect, term_style);
            put_text(
                buffer,
                term_rect.x,
                term_rect.y,
                term_rect.width,
                term_label,
                term_style,
            );
            hits.top_bar_actions
                .push((term_rect, TopBarAction::SwitchTerminal));
            x = term_rect.right().saturating_add(2);
        }
    }

    if !chat_active {
        let remaining_for_tabs = content.right().saturating_sub(x);
        let available = if overflow && mouse_chrome {
            remaining_for_tabs
                .saturating_sub(NEW_TAB_WIDTH)
                .saturating_sub(TAB_SCROLL_BUTTON_WIDTH.saturating_mul(2))
        } else {
            remaining_for_tabs.saturating_sub(new_tab_width)
        };
        let max_scroll = max_tab_scroll(&desired_widths, available);
        if !overflow {
            *tab_scroll = 0;
        } else if *reveal_focused_tab {
            if let Some(focused) = tabs.iter().position(|tab| tab.focused) {
                *tab_scroll =
                    centered_tab_scroll(focused, &desired_widths, available).min(max_scroll);
            }
        } else {
            *tab_scroll = (*tab_scroll).min(max_scroll);
        }
        *reveal_focused_tab = false;

        let tab_right = if overflow && mouse_chrome {
            hits.tab_scroll_left = Rect::new(
                x,
                content.y,
                TAB_SCROLL_BUTTON_WIDTH.min(remaining_for_tabs),
                1,
            );
            put_text(
                buffer,
                hits.tab_scroll_left.x,
                content.y,
                hits.tab_scroll_left.width,
                " < ",
                Style::default()
                    .fg(if *tab_scroll > 0 {
                        palette.overlay1
                    } else {
                        palette.overlay0
                    })
                    .bg(palette.surface0),
            );
            x = hits.tab_scroll_left.right();
            content
                .right()
                .saturating_sub(NEW_TAB_WIDTH + TAB_SCROLL_BUTTON_WIDTH)
        } else {
            content.right().saturating_sub(new_tab_width)
        };

        let mut first_visible = None;
        let mut last_visible = None;
        for (index, tab) in tabs.iter().enumerate().skip(*tab_scroll) {
            let name = tab_label(tab);
            let desired = desired_widths[index];
            let remaining = tab_right.saturating_sub(x);
            let width = desired.min(remaining);
            if width == 0 {
                break;
            }
            let rect = Rect::new(x, area.y, width, 1);
            let style = if tab.focused {
                let base = Style::default().fg(palette.text).bg(palette.surface1);
                if tab.custom_label {
                    base.add_modifier(Modifier::BOLD)
                } else {
                    base
                }
            } else if tab.custom_label {
                Style::default().fg(palette.overlay1).bg(palette.surface0)
            } else {
                Style::default().fg(palette.overlay0).bg(palette.surface0)
            };
            let padding = width.saturating_sub(display_width(&name));
            let left = padding / 2;
            let text = format!(
                "{empty:left$}{name}{empty:right_padding$}",
                empty = "",
                left = left as usize,
                right_padding = padding.saturating_sub(left) as usize,
            );
            put_text(buffer, rect.x, rect.y, rect.width, &text, style);
            hits.tabs.push((rect, tab.tab_id.clone()));
            first_visible.get_or_insert(index);
            last_visible = Some(index);
            x = x.saturating_add(width + 1);
            if width < desired {
                break;
            }
        }

        if overflow && mouse_chrome {
            hits.tab_scroll_right = Rect::new(tab_right, area.y, TAB_SCROLL_BUTTON_WIDTH, 1);
            let can_scroll_right = *tab_scroll < max_scroll;
            put_text(
                buffer,
                hits.tab_scroll_right.x,
                area.y,
                hits.tab_scroll_right.width,
                " > ",
                Style::default()
                    .fg(if can_scroll_right {
                        palette.overlay1
                    } else {
                        palette.overlay0
                    })
                    .bg(palette.surface0),
            );
            hits.new_tab = Rect::new(
                hits.tab_scroll_right.right(),
                area.y,
                content
                    .right()
                    .saturating_sub(hits.tab_scroll_right.right())
                    .min(NEW_TAB_WIDTH),
                1,
            );
        } else if mouse_chrome {
            hits.new_tab = Rect::new(
                x.min(content.right()),
                area.y,
                content.right().saturating_sub(x).min(NEW_TAB_WIDTH),
                1,
            );
        }
        if mouse_chrome {
            put_text(
                buffer,
                hits.new_tab.x,
                area.y,
                hits.new_tab.width,
                " + ",
                Style::default().fg(palette.overlay1).bg(palette.panel_bg),
            );
            x = hits.new_tab.right().saturating_add(1);
        }

        if first_visible.is_some_and(|index| index > 0) {
            let ellipsis_x = if hits.tab_scroll_left.width > 0 {
                hits.tab_scroll_left.right()
            } else {
                content.x
            };
            put_text(
                buffer,
                ellipsis_x,
                area.y,
                u16::from(ellipsis_x < content.right()),
                "…",
                Style::default().fg(palette.overlay0),
            );
        }
        if last_visible.is_some_and(|index| index + 1 < tabs.len()) {
            let ellipsis_x = if hits.tab_scroll_right.width > 0 {
                hits.tab_scroll_right.x.saturating_sub(1)
            } else {
                content.right().saturating_sub(1)
            };
            put_text(
                buffer,
                ellipsis_x,
                area.y,
                u16::from(ellipsis_x >= content.x && ellipsis_x < content.right()),
                "…",
                Style::default().fg(palette.overlay0),
            );
        }

        if let Some(insert_index) = tab_drag_insert_index {
            if let Some(indicator_x) = tab_drop_indicator_x(hits, &tabs, insert_index) {
                put_text(
                    buffer,
                    indicator_x.min(content.right().saturating_sub(1)),
                    area.y,
                    1,
                    "│",
                    Style::default().fg(palette.accent),
                );
            }
        }

        if snapshot.tab_bar_right.is_empty() && !overflow && mouse_chrome {
            let on_secondary_tab =
                tabs.len() > 1 && tabs.first().is_some_and(|first| !first.focused);
            if on_secondary_tab {
                let back_label = " ← volver ";
                let back_w = display_width(back_label);
                if x.saturating_add(back_w) <= content.right() {
                    let rect = Rect::new(x, area.y, back_w, 1);
                    let style = Style::default()
                        .fg(panel_contrast_fg(palette))
                        .bg(palette.accent)
                        .add_modifier(Modifier::BOLD);
                    buffer.set_style(rect, style);
                    put_text(buffer, rect.x, rect.y, rect.width, back_label, style);
                    hits.top_bar_actions
                        .push((rect, TopBarAction::BackToTerminal));
                    x = rect.right().saturating_add(1);
                }
            }
        }
    }

    if snapshot.tab_bar_right.is_empty() && !overflow && mouse_chrome {
        render_top_bar_actions(
            buffer,
            area.y,
            x,
            content.right(),
            live_telemetry,
            inline_ai,
            palette,
            hits,
        );
    }
    render_tab_bar_status(buffer, area, snapshot, palette);
}

#[allow(clippy::too_many_arguments)]
fn render_top_bar_actions(
    buffer: &mut Buffer,
    y: u16,
    min_x: u16,
    right_edge: u16,
    live_telemetry: &crate::client::live_telemetry::LiveTelemetrySnapshot,
    inline_ai: &crate::client::inline_ai::InlineAiState,
    palette: &Palette,
    hits: &mut ShellHitMap,
) {
    use crate::client::inline_ai::InlineAiPillTone;

    let (ai_pill, ai_tone) = inline_ai.top_bar_pill(live_telemetry);
    let comandos_label = " Comandos ".to_string();
    let available = right_edge.saturating_sub(min_x);
    let mut items: Vec<(String, TopBarAction, InlineAiPillTone)> = vec![
        (
            comandos_label.clone(),
            TopBarAction::CommandPalette,
            InlineAiPillTone::Muted,
        ),
        (ai_pill.clone(), TopBarAction::LocalAiPrompt, ai_tone),
    ];
    if let Some(tokens_pill) = live_telemetry.top_bar_tokens_pill() {
        let full_needed = display_width(&comandos_label)
            .saturating_add(1)
            .saturating_add(display_width(&ai_pill))
            .saturating_add(1)
            .saturating_add(display_width(&tokens_pill));
        let chosen_tokens = if full_needed > available {
            live_telemetry
                .context_pct
                .map(|pct| format!(" ctx {pct}% "))
                .unwrap_or(tokens_pill)
        } else {
            tokens_pill
        };
        items.push((chosen_tokens, TopBarAction::Tokens, InlineAiPillTone::Muted));
    }

    let mut cursor_right = right_edge;
    for (label, action, tone) in items {
        let w = display_width(&label);
        let Some(start_x) = cursor_right.checked_sub(w) else {
            break;
        };
        if start_x < min_x {
            break;
        }
        let rect = Rect::new(start_x, y, w, 1);
        let style = match tone {
            InlineAiPillTone::Online => Style::default()
                .fg(palette.green)
                .bg(palette.surface0)
                .add_modifier(Modifier::BOLD),
            InlineAiPillTone::Accent => Style::default()
                .fg(palette.accent)
                .bg(palette.surface0)
                .add_modifier(Modifier::BOLD),
            InlineAiPillTone::Warning => Style::default()
                .fg(palette.yellow)
                .bg(palette.surface0)
                .add_modifier(Modifier::BOLD),
            InlineAiPillTone::Muted => Style::default().fg(palette.overlay1).bg(palette.surface0),
        };
        buffer.set_style(rect, style);
        put_text(buffer, rect.x, rect.y, rect.width, &label, style);
        hits.top_bar_actions.push((rect, action));
        cursor_right = start_x.saturating_sub(1);
    }
}

pub(crate) fn tab_bar_status_width(snapshot: &ClientShellSnapshot) -> u16 {
    let content = snapshot.tab_bar_right.iter().fold(0u16, |width, segment| {
        width.saturating_add(display_width(&segment.text))
    });
    let separators = snapshot.tab_bar_right.len().saturating_sub(1);
    content.saturating_add(
        display_width(&snapshot.tab_bar_right_separator)
            .saturating_mul(separators.min(u16::MAX as usize) as u16),
    )
}

fn tab_bar_status_area(snapshot: &ClientShellSnapshot, area: Rect) -> Option<Rect> {
    let width = tab_bar_status_width(snapshot);
    if width == 0 {
        return None;
    }
    let reserved = width.saturating_add(1);
    (area.width.saturating_sub(reserved) >= MIN_TAB_STRIP_WIDTH)
        .then(|| Rect::new(area.right().saturating_sub(width), area.y, width, 1))
}

fn tab_bar_content_area(snapshot: &ClientShellSnapshot, area: Rect) -> Rect {
    let reserved = tab_bar_status_area(snapshot, area)
        .map(|status| status.width.saturating_add(1))
        .unwrap_or(0);
    Rect {
        width: area.width.saturating_sub(reserved),
        ..area
    }
}

fn render_tab_bar_status(
    buffer: &mut Buffer,
    area: Rect,
    snapshot: &ClientShellSnapshot,
    palette: &Palette,
) {
    let Some(status) = tab_bar_status_area(snapshot, area) else {
        return;
    };
    let separator_width = display_width(&snapshot.tab_bar_right_separator);
    let mut x = status.x;
    for (index, segment) in snapshot.tab_bar_right.iter().enumerate() {
        if index > 0 && separator_width > 0 {
            put_text(
                buffer,
                x,
                area.y,
                separator_width,
                &snapshot.tab_bar_right_separator,
                Style::default().fg(palette.overlay0).bg(palette.panel_bg),
            );
            x = x.saturating_add(separator_width);
        }
        let width = display_width(&segment.text);
        let style = if segment.accent {
            Style::default()
                .fg(panel_contrast_fg(palette))
                .bg(palette.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(palette.overlay1).bg(palette.panel_bg)
        };
        put_text(buffer, x, area.y, width, &segment.text, style);
        x = x.saturating_add(width);
    }
}

fn max_tab_scroll(desired_widths: &[u16], available: u16) -> usize {
    let mut width = 0_u16;
    for (index, tab_width) in desired_widths.iter().enumerate().rev() {
        let gap = u16::from(index + 1 < desired_widths.len());
        let next = width.saturating_add(*tab_width).saturating_add(gap);
        if next > available {
            return (index + 1).min(desired_widths.len().saturating_sub(1));
        }
        width = next;
    }
    0
}

fn centered_tab_scroll(focused: usize, desired_widths: &[u16], available: u16) -> usize {
    let mut width = desired_widths.get(focused).copied().unwrap_or(0);
    let mut first = focused;
    let mut last = focused;
    loop {
        let mut grew = false;
        if first > 0 {
            let next = width
                .saturating_add(1)
                .saturating_add(desired_widths[first - 1]);
            if next <= available {
                first -= 1;
                width = next;
                grew = true;
            }
        }
        if last + 1 < desired_widths.len() {
            let next = width
                .saturating_add(1)
                .saturating_add(desired_widths[last + 1]);
            if next <= available {
                last += 1;
                width = next;
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    first
}

fn tab_label(tab: &ClientShellTab) -> String {
    let label = if tab.label.is_empty() {
        tab.tab_id.as_str()
    } else {
        tab.label.as_str()
    };
    if tab.zoomed {
        format!("{label} Z")
    } else {
        label.to_string()
    }
}

fn tab_drop_indicator_x(
    hits: &ShellHitMap,
    tabs: &[&ClientShellTab],
    insert_index: usize,
) -> Option<u16> {
    if hits.tabs.is_empty() {
        return None;
    }
    if let Some((rect, _)) = tabs.get(insert_index).and_then(|target| {
        hits.tabs
            .iter()
            .find(|(_, tab_id)| tab_id == &target.tab_id)
    }) {
        return Some(rect.x);
    }
    hits.tabs.last().map(|(rect, _)| rect.right())
}
