use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use crate::client::events::ClientLoopEvent;
use crate::client::inline_ai::is_dangerous_shell_command;
use crate::client::local_ai_http::{
    sanitize_untrusted_text, stream_chat_completion, ChatApiMessage, LocalAiEndpoint,
};

const MAX_HISTORY_ENTRIES: usize = 64;
const MAX_CHAT_ENTRIES: usize = 120;
const MAX_CONTEXT_MESSAGES: usize = 18;

const SYSTEM_PROMPT: &str = "\
Eres velm, un asistente local integrado en una terminal para programacion y sistemas. \
Responde de forma clara, directa y concisa en el idioma del usuario (por defecto espanol). \
Cuando sugieras un comando de terminal, ponlo en un unico bloque ```bash, ```sh, ```powershell o ```pwsh \
sin prefijos de prompt (`$` o `PS>`). Nunca uses emojis.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChatRole {
    User,
    Assistant,
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExtractedChatCommand {
    pub command: String,
    pub dangerous: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChatEntry {
    pub role: ChatRole,
    pub content: String,
    pub model_label: Option<String>,
    pub extracted_command: Option<ExtractedChatCommand>,
    pub is_error: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ChatSlashAction {
    Help,
    Model,
    Terminal,
    Run(String),
    Agents,
    Swarm,
    Doctor,
    Clear,
    Theme(Option<String>),
}

#[derive(Clone, Debug)]
pub(crate) struct ChatWorkerRequest {
    pub generation: u64,
    pub endpoint: LocalAiEndpoint,
    pub messages: Vec<ChatApiMessage>,
}

#[derive(Clone, Debug)]
pub(crate) enum ChatWorkerEventKind {
    Delta(String),
    Thinking(bool),
    Done,
    Error(String),
}

#[derive(Clone, Debug)]
pub(crate) struct ChatWorkerEvent {
    pub generation: u64,
    pub kind: ChatWorkerEventKind,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ChatState {
    pub active: bool,
    pub entries: Vec<ChatEntry>,
    pub input: String,
    pub cursor: usize,
    pub history: Vec<String>,
    pub history_idx: Option<usize>,
    pub scroll: usize,
    pub streaming: bool,
    pub thinking: bool,
    pub active_generation: u64,
    pub next_generation: u64,
    pub pending_request: Option<ChatWorkerRequest>,
    pub last_command: Option<ExtractedChatCommand>,
}

impl ChatState {
    pub(crate) fn new(active: bool) -> Self {
        Self {
            active,
            next_generation: 1,
            ..Self::default()
        }
    }

    pub(crate) fn insert_str(&mut self, text: &str) {
        let cleaned: String = text
            .chars()
            .filter(|ch| *ch == '\n' || *ch == '\t' || !ch.is_control())
            .collect();
        let cleaned = cleaned.replace('\t', "  ").replace('\n', " ");
        if cleaned.is_empty() {
            return;
        }
        let pos = self.cursor.min(self.input.len());
        let safe_pos = floor_char_boundary(&self.input, pos);
        self.input.insert_str(safe_pos, &cleaned);
        self.cursor = safe_pos + cleaned.len();
        self.history_idx = None;
    }

    pub(crate) fn backspace(&mut self) {
        if self.cursor == 0 || self.input.is_empty() {
            return;
        }
        let end = floor_char_boundary(&self.input, self.cursor.min(self.input.len()));
        let start = prev_char_boundary(&self.input, end);
        self.input.drain(start..end);
        self.cursor = start;
        self.history_idx = None;
    }

    pub(crate) fn delete(&mut self) {
        let start = floor_char_boundary(&self.input, self.cursor.min(self.input.len()));
        if start >= self.input.len() {
            return;
        }
        let end = next_char_boundary(&self.input, start);
        self.input.drain(start..end);
        self.cursor = start;
        self.history_idx = None;
    }

    pub(crate) fn move_left(&mut self) {
        let pos = floor_char_boundary(&self.input, self.cursor.min(self.input.len()));
        self.cursor = prev_char_boundary(&self.input, pos);
    }

    pub(crate) fn move_right(&mut self) {
        let pos = floor_char_boundary(&self.input, self.cursor.min(self.input.len()));
        self.cursor = next_char_boundary(&self.input, pos);
    }

    pub(crate) fn move_home(&mut self) {
        self.cursor = 0;
    }

    pub(crate) fn move_end(&mut self) {
        self.cursor = self.input.len();
    }

    pub(crate) fn history_up(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let next = match self.history_idx {
            None => self.history.len().saturating_sub(1),
            Some(idx) => idx.saturating_sub(1),
        };
        self.history_idx = Some(next);
        self.input = self.history[next].clone();
        self.cursor = self.input.len();
    }

    pub(crate) fn history_down(&mut self) {
        let Some(idx) = self.history_idx else {
            return;
        };
        if idx + 1 >= self.history.len() {
            self.history_idx = None;
            self.input.clear();
            self.cursor = 0;
        } else {
            let next = idx + 1;
            self.history_idx = Some(next);
            self.input = self.history[next].clone();
            self.cursor = self.input.len();
        }
    }

    pub(crate) fn take_input(&mut self) -> String {
        let text = self.input.trim().to_string();
        self.input.clear();
        self.cursor = 0;
        self.history_idx = None;
        if !text.is_empty() && self.history.last().is_none_or(|last| last != &text) {
            self.history.push(text.clone());
            if self.history.len() > MAX_HISTORY_ENTRIES {
                let overflow = self.history.len() - MAX_HISTORY_ENTRIES;
                self.history.drain(..overflow);
            }
        }
        text
    }

    pub(crate) fn scroll_up(&mut self, lines: usize) {
        self.scroll = self.scroll.saturating_add(lines).min(20_000);
    }

    pub(crate) fn scroll_down(&mut self, lines: usize) {
        self.scroll = self.scroll.saturating_sub(lines);
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.last_command = None;
        self.scroll = 0;
        self.streaming = false;
        self.thinking = false;
        self.pending_request = None;
        self.active_generation = 0;
    }

    pub(crate) fn push_system(&mut self, text: impl Into<String>) {
        self.push_entry(ChatEntry {
            role: ChatRole::System,
            content: sanitize_untrusted_text(&text.into(), true),
            model_label: None,
            extracted_command: None,
            is_error: false,
        });
        self.scroll = 0;
    }

    pub(crate) fn push_error(&mut self, text: impl Into<String>) {
        self.push_entry(ChatEntry {
            role: ChatRole::System,
            content: sanitize_untrusted_text(&text.into(), true),
            model_label: None,
            extracted_command: None,
            is_error: true,
        });
        self.scroll = 0;
    }

    pub(crate) fn queue_prompt(
        &mut self,
        prompt: String,
        endpoint: LocalAiEndpoint,
        cwd: Option<&str>,
    ) {
        let clean_prompt = sanitize_untrusted_text(&prompt, true);
        self.push_entry(ChatEntry {
            role: ChatRole::User,
            content: clean_prompt,
            model_label: None,
            extracted_command: None,
            is_error: false,
        });

        let mut messages = Vec::with_capacity(MAX_CONTEXT_MESSAGES + 1);
        let mut system = SYSTEM_PROMPT.to_string();
        if let Some(dir) = cwd.map(str::trim).filter(|s| !s.is_empty()) {
            system.push_str("\nDirectorio actual: ");
            system.push_str(&sanitize_untrusted_text(dir, false));
        }
        messages.push(ChatApiMessage {
            role: "system".to_string(),
            content: system,
        });

        let conv_entries: Vec<&ChatEntry> = self
            .entries
            .iter()
            .filter(|e| {
                matches!(e.role, ChatRole::User | ChatRole::Assistant) && !e.content.is_empty()
            })
            .collect();
        let start = conv_entries.len().saturating_sub(MAX_CONTEXT_MESSAGES);
        for entry in &conv_entries[start..] {
            let role = match entry.role {
                ChatRole::User => "user",
                ChatRole::Assistant => "assistant",
                ChatRole::System => continue,
            };
            messages.push(ChatApiMessage {
                role: role.to_string(),
                content: entry.content.clone(),
            });
        }

        let model_label = format!("{} / {}", endpoint.label, endpoint.model);
        self.push_entry(ChatEntry {
            role: ChatRole::Assistant,
            content: String::new(),
            model_label: Some(model_label),
            extracted_command: None,
            is_error: false,
        });

        let generation = self.next_generation.max(1);
        self.next_generation = generation.saturating_add(1);
        self.active_generation = generation;
        self.streaming = true;
        self.thinking = false;
        self.scroll = 0;
        self.pending_request = Some(ChatWorkerRequest {
            generation,
            endpoint,
            messages,
        });
    }

    pub(crate) fn apply_worker_event(&mut self, event: ChatWorkerEvent) -> bool {
        if event.generation != self.active_generation || !self.streaming {
            return false;
        }
        match event.kind {
            ChatWorkerEventKind::Thinking(flag) => {
                if self.thinking != flag {
                    self.thinking = flag;
                    return true;
                }
                false
            }
            ChatWorkerEventKind::Delta(delta) => {
                self.thinking = false;
                let sanitized = sanitize_untrusted_text(&delta, true);
                if sanitized.is_empty() {
                    return false;
                }
                if let Some(last) = self
                    .entries
                    .iter_mut()
                    .rev()
                    .find(|e| e.role == ChatRole::Assistant)
                {
                    last.content.push_str(&sanitized);
                }
                self.scroll = 0;
                true
            }
            ChatWorkerEventKind::Done => {
                self.streaming = false;
                self.thinking = false;
                if let Some(last) = self
                    .entries
                    .iter_mut()
                    .rev()
                    .find(|e| e.role == ChatRole::Assistant)
                {
                    let extracted = extract_runnable_shell_command(&last.content);
                    self.last_command = extracted.clone();
                    last.extracted_command = extracted;
                    if last.content.trim().is_empty() {
                        last.content = "(sin respuesta del modelo)".to_string();
                    }
                }
                true
            }
            ChatWorkerEventKind::Error(err) => {
                self.streaming = false;
                self.thinking = false;
                let clean = sanitize_untrusted_text(&err, false);
                if let Some(last) = self
                    .entries
                    .iter_mut()
                    .rev()
                    .find(|e| e.role == ChatRole::Assistant)
                {
                    if last.content.trim().is_empty() {
                        last.content = format!("Error: {clean}");
                    } else {
                        last.content.push_str(&format!("\n\nError: {clean}"));
                    }
                    last.is_error = true;
                }
                true
            }
        }
    }

    fn push_entry(&mut self, entry: ChatEntry) {
        self.entries.push(entry);
        if self.entries.len() > MAX_CHAT_ENTRIES {
            let overflow = self.entries.len() - MAX_CHAT_ENTRIES;
            self.entries.drain(..overflow);
        }
    }
}

pub(crate) fn parse_slash_command(raw: &str) -> Option<Result<ChatSlashAction, String>> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('/') {
        return None;
    }
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let cmd = parts.next().unwrap_or("").to_ascii_lowercase();
    let arg = parts.next().unwrap_or("").trim();
    let action = match cmd.as_str() {
        "/help" | "/ayuda" | "/?" => Ok(ChatSlashAction::Help),
        "/model" | "/modelo" | "/models" => Ok(ChatSlashAction::Model),
        "/terminal" | "/shell" | "/t" => Ok(ChatSlashAction::Terminal),
        "/run" | "/exec" => {
            if arg.is_empty() {
                Err("Uso: /run <comando> (lo inserta en la terminal sin ejecutarlo)".to_string())
            } else {
                Ok(ChatSlashAction::Run(arg.to_string()))
            }
        }
        "/agents" | "/agentes" => Ok(ChatSlashAction::Agents),
        "/swarm" | "/enjambre" => Ok(ChatSlashAction::Swarm),
        "/doctor" | "/diag" => Ok(ChatSlashAction::Doctor),
        "/clear" | "/limpiar" => Ok(ChatSlashAction::Clear),
        "/theme" | "/tema" => {
            let theme = (!arg.is_empty()).then(|| arg.to_string());
            Ok(ChatSlashAction::Theme(theme))
        }
        _ => Err(format!(
            "Comando desconocido: {cmd}. Usa /help para ver los comandos disponibles."
        )),
    };
    Some(action)
}

/// Extract the most recent runnable shell command fenced in bash/sh/zsh/powershell/pwsh/cmd.
/// Ignores non-shell code blocks (rust, json, python, etc.).
pub(crate) fn extract_runnable_shell_command(text: &str) -> Option<ExtractedChatCommand> {
    let mut found: Option<String> = None;
    let mut in_fence = false;
    let mut fence_is_shell = false;
    let mut current = Vec::<String>::new();

    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if let Some(rest) = trimmed.strip_prefix("```") {
            if !in_fence {
                in_fence = true;
                let lang = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                fence_is_shell = matches!(
                    lang.as_str(),
                    "bash"
                        | "sh"
                        | "zsh"
                        | "shell"
                        | "powershell"
                        | "pwsh"
                        | "ps1"
                        | "cmd"
                        | "console"
                );
                current.clear();
            } else {
                if fence_is_shell {
                    let lines: Vec<String> = current
                        .iter()
                        .map(|l| strip_prompt_prefix(l))
                        .filter(|l| !l.is_empty() && !l.starts_with('#'))
                        .collect();
                    if lines.len() == 1 {
                        let cmd = sanitize_untrusted_text(&lines[0], false);
                        if !cmd.is_empty() {
                            found = Some(cmd);
                        }
                    } else if lines.len() > 1 && lines.len() <= 3 {
                        let joined = lines.join(" && ");
                        let cmd = sanitize_untrusted_text(&joined, false);
                        if !cmd.is_empty() {
                            found = Some(cmd);
                        }
                    }
                }
                in_fence = false;
                fence_is_shell = false;
                current.clear();
            }
        } else if in_fence && fence_is_shell {
            current.push(raw_line.trim().to_string());
        }
    }

    found.map(|command| {
        let dangerous = is_dangerous_shell_command(&command);
        ExtractedChatCommand { command, dangerous }
    })
}

fn strip_prompt_prefix(line: &str) -> String {
    let trimmed = line.trim();
    let trimmed = trimmed.strip_prefix("PS> ").unwrap_or(trimmed);
    let trimmed = trimmed.strip_prefix("PS > ").unwrap_or(trimmed);
    let trimmed = trimmed.strip_prefix("$ ").unwrap_or(trimmed);
    trimmed
        .strip_prefix("> ")
        .unwrap_or(trimmed)
        .trim()
        .to_string()
}

pub(crate) struct ChatWorker {
    tx: mpsc::Sender<ChatWorkerRequest>,
    cancel_slot: Arc<Mutex<(u64, Arc<AtomicBool>)>>,
    events: Arc<Mutex<Vec<ChatWorkerEvent>>>,
}

impl ChatWorker {
    pub(in crate::client) fn spawn(event_tx: tokio::sync::mpsc::Sender<ClientLoopEvent>) -> Self {
        let (tx, rx) = mpsc::channel::<ChatWorkerRequest>();
        let cancel_slot = Arc::new(Mutex::new((0u64, Arc::new(AtomicBool::new(false)))));
        let events = Arc::new(Mutex::new(Vec::<ChatWorkerEvent>::new()));
        let cancel_bg = Arc::clone(&cancel_slot);
        let events_bg = Arc::clone(&events);

        let _ = std::thread::Builder::new()
            .name("velm-chat".to_string())
            .spawn(move || {
                while let Ok(req) = rx.recv() {
                    let cancel_flag = Arc::new(AtomicBool::new(false));
                    if let Ok(mut guard) = cancel_bg.lock() {
                        // Cancel any previous active generation before starting this one.
                        guard.1.store(true, Ordering::Relaxed);
                        *guard = (req.generation, Arc::clone(&cancel_flag));
                    }

                    let gen = req.generation;
                    let events_delta = Arc::clone(&events_bg);
                    let tx_delta = event_tx.clone();
                    let events_think = Arc::clone(&events_bg);
                    let tx_think = event_tx.clone();

                    let res = stream_chat_completion(
                        &req.endpoint,
                        &req.messages,
                        &cancel_flag,
                        move |delta| {
                            if let Ok(mut q) = events_delta.lock() {
                                q.push(ChatWorkerEvent {
                                    generation: gen,
                                    kind: ChatWorkerEventKind::Delta(delta.to_string()),
                                });
                            }
                            let _ = tx_delta.try_send(ClientLoopEvent::ChatUpdate);
                        },
                        move |thinking| {
                            if let Ok(mut q) = events_think.lock() {
                                q.push(ChatWorkerEvent {
                                    generation: gen,
                                    kind: ChatWorkerEventKind::Thinking(thinking),
                                });
                            }
                            let _ = tx_think.try_send(ClientLoopEvent::ChatUpdate);
                        },
                    );

                    if !cancel_flag.load(Ordering::Relaxed) {
                        let kind = match res {
                            Ok(()) => ChatWorkerEventKind::Done,
                            Err(err) => ChatWorkerEventKind::Error(err),
                        };
                        if let Ok(mut q) = events_bg.lock() {
                            q.push(ChatWorkerEvent {
                                generation: gen,
                                kind,
                            });
                        }
                        let _ = event_tx.try_send(ClientLoopEvent::ChatUpdate);
                    }
                }
            });

        Self {
            tx,
            cancel_slot,
            events,
        }
    }

    pub(crate) fn submit(&self, req: ChatWorkerRequest) {
        if let Ok(mut guard) = self.cancel_slot.lock() {
            guard.1.store(true, Ordering::Relaxed);
            guard.0 = req.generation;
            guard.1 = Arc::new(AtomicBool::new(false));
        }
        let _ = self.tx.send(req);
    }

    pub(crate) fn cancel_current(&self) {
        if let Ok(guard) = self.cancel_slot.lock() {
            guard.1.store(true, Ordering::Relaxed);
        }
    }

    pub(crate) fn drain_events(&self) -> Vec<ChatWorkerEvent> {
        let Ok(mut guard) = self.events.lock() else {
            return Vec::new();
        };
        std::mem::take(&mut *guard)
    }
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn prev_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    if i == 0 {
        return 0;
    }
    i -= 1;
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    if i >= s.len() {
        return s.len();
    }
    i += 1;
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};

    fn test_endpoint() -> LocalAiEndpoint {
        LocalAiEndpoint {
            label: "Ollama".to_string(),
            base_url: "http://127.0.0.1:11434/v1".to_string(),
            addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 11434),
            model: "qwen2.5-coder:7b".to_string(),
        }
    }

    #[test]
    fn utf8_composer_handles_accents_navigation_and_history() {
        let mut chat = ChatState::new(true);
        chat.insert_str("árbol");
        chat.move_left();
        chat.move_left();
        chat.insert_str("é");
        assert_eq!(chat.input, "árbéol");
        chat.backspace();
        assert_eq!(chat.input, "árbol");
        let sent = chat.take_input();
        assert_eq!(sent, "árbol");
        assert!(chat.input.is_empty());
        chat.history_up();
        assert_eq!(chat.input, "árbol");
        chat.history_down();
        assert!(chat.input.is_empty());
    }

    #[test]
    fn parses_slash_commands() {
        assert_eq!(
            parse_slash_command("/help"),
            Some(Ok(ChatSlashAction::Help))
        );
        assert_eq!(
            parse_slash_command("/model"),
            Some(Ok(ChatSlashAction::Model))
        );
        assert_eq!(
            parse_slash_command("/terminal"),
            Some(Ok(ChatSlashAction::Terminal))
        );
        assert_eq!(
            parse_slash_command("/run git status"),
            Some(Ok(ChatSlashAction::Run("git status".to_string())))
        );
        assert!(matches!(parse_slash_command("/run"), Some(Err(_))));
        assert_eq!(parse_slash_command("hola mundo"), None);
    }

    #[test]
    fn extracts_only_shell_commands_and_flags_dangerous_ones() {
        let safe_md = "Prueba esto:\n```bash\n$ git status -sb\n```\n```rust\nfn main() {}\n```";
        assert_eq!(
            extract_runnable_shell_command(safe_md),
            Some(ExtractedChatCommand {
                command: "git status -sb".to_string(),
                dangerous: false,
            })
        );

        let dangerous_md = "```sh\nrm -rf /tmp/demo\n```";
        assert_eq!(
            extract_runnable_shell_command(dangerous_md),
            Some(ExtractedChatCommand {
                command: "rm -rf /tmp/demo".to_string(),
                dangerous: true,
            })
        );

        let code_only = "```json\n{\"ok\":true}\n```";
        assert_eq!(extract_runnable_shell_command(code_only), None);
    }

    #[test]
    fn streaming_turn_accumulates_deltas_and_extracts_command() {
        let mut chat = ChatState::new(true);
        chat.queue_prompt("ver estado git".to_string(), test_endpoint(), Some("/repo"));
        let gen = chat.active_generation;
        assert!(chat.streaming);
        assert!(chat.apply_worker_event(ChatWorkerEvent {
            generation: gen,
            kind: ChatWorkerEventKind::Thinking(true),
        }));
        assert!(chat.thinking);
        assert!(chat.apply_worker_event(ChatWorkerEvent {
            generation: gen,
            kind: ChatWorkerEventKind::Delta("Usa:\n```bash\ngit status\n```".to_string()),
        }));
        assert!(!chat.thinking);
        assert!(chat.apply_worker_event(ChatWorkerEvent {
            generation: gen,
            kind: ChatWorkerEventKind::Done,
        }));
        assert!(!chat.streaming);
        assert_eq!(
            chat.last_command.as_ref().map(|c| c.command.as_str()),
            Some("git status")
        );
    }
}
