<div align="center">

<img src="assets/velm-banner.svg" alt="velm — Local-first terminal workspace in Rust" width="100%" />

<br />
<br />

[![CI (term-ci)](https://github.com/Nokky21/velm/actions/workflows/term-ci.yml/badge.svg)](https://github.com/Nokky21/velm/actions/workflows/term-ci.yml)
[![Release](https://img.shields.io/github/v/release/Nokky21/velm?color=e5a93c&labelColor=131313)](https://github.com/Nokky21/velm/releases/latest)
![Platforms: macOS · Linux · Windows](https://img.shields.io/badge/platforms-macOS%20%C2%B7%20Linux%20%C2%B7%20Windows-131313?labelColor=131313)
![Rust 1.96.1](https://img.shields.io/badge/rust-1.96.1-131313?labelColor=131313)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-131313?labelColor=131313)](LICENSE)

<p>
  <strong>English</strong> · <a href="README.es.md">Español</a>
</p>

<p>
  <a href="https://nokky21.github.io/velm/">Website &amp; Interactive TUI</a> ·
  <a href="#quick-install">Install</a> ·
  <a href="#local-suite">Local Suite</a> ·
  <a href="#verifiable-privacy">Privacy</a> ·
  <a href="#platform-support">Platforms</a> ·
  <a href="#documentation">Docs</a>
</p>

</div>

---

**`velm`** is a local-first terminal workspace manager written in Rust for **macOS, Linux, and Windows**. It runs inside your existing terminal emulator (Alacritty, Ghostty, WezTerm, Kitty, or Windows Terminal), keeps sessions alive behind a local daemon, adds `OSC 133` semantic command marks, and ships an opt-in modular suite (`term-ai`, `term-repos`, `term-claude`, `term-sql`) with **verifiable zero telemetry**.

> **Fork notice:** `velm` is an Apache-2.0 fork of [`herdrdev/herdr`](https://github.com/herdrdev/herdr) (`v0.9.5`). See [NOTICE](NOTICE) for full attribution and the inventory of modified and added files.

---

## Quick Install

Prebuilt SHA-256 verified binaries are published on [GitHub Releases](https://github.com/Nokky21/velm/releases/latest) (`macos-arm64`, `macos-x86_64`, `linux-x86_64`, `linux-arm64`, `windows-x86_64`).

### macOS & Linux

```bash
curl -fsSL https://nokky21.github.io/velm/install.sh | sh
```

### Windows 10 / 11 (PowerShell)

```powershell
irm https://nokky21.github.io/velm/install.ps1 | iex
```

### First steps (20 seconds)

```bash
velm overview                  # visual summary of installed tools, state, commands & shortcuts
velm setup                     # interactive wizard for theme, local LLM, suite & startup agent
velm                           # opens directly in local AI Chat with spaces & agents visible (--terminal for shell)
velm model                     # inspect detected models, hardware RAM recommendations, and switch active model
```

Non-interactive setup example:

```bash
velm setup --preset full --local-ai ollama --agent antigravity
```

### Build from source (any platform)

Requires **Rust `1.96.1`** (pinned via [`rust-toolchain.toml`](rust-toolchain.toml)) and **Zig `0.16.0`** on `PATH` (for vendored `libghostty-vt`):

```bash
git clone https://github.com/Nokky21/velm && cd velm
cargo install --path . --locked
cargo install --path crates/term-ai --locked
cargo install --path crates/term-repos --locked
cargo install --path crates/term-claude --locked
cargo install --path crates/term-sql --locked
```

---

## Key Features

- **OpenCode-Style Local AI Chat on Launch (`velm` / `--terminal`):** `velm` opens straight into a centered, distraction-free AI Chat workspace (`v e l m`) with rounded dark-slate styling, Markdown & code-block rendering, SSE/NDJSON streaming, `<think>` stripping, and slash commands (`/help`, `/model`, `/terminal`, `/run`, `/agents`, `/swarm`, `/doctor`, `/clear`, `/theme`). Pass `velm --terminal` (`-t`) or click `[ Terminal ]` / press `Alt+C` to switch instantly to your persistent terminal.
- **Safe Command Staging (`Ctrl+R`, Zero Auto-Execute):** Runnable shell commands extracted from chat responses appear as a clickable `[ Insertar en terminal (Ctrl+R) ]` pill that switches to Terminal and pastes the command WITHOUT pressing Enter (and prefixes risky patterns with `# [revisar] `).
- **Reliable Multi-Server Local Model Discovery (`Alt+M` / `velm model --debug`):** Probes IPv4/IPv6 loopback, `OLLAMA_HOST`, `LM_STUDIO_URL`, `OPENAI_BASE_URL`, Ollama (`/api/tags`, `/api/ps`, `/v1/models`, recursive disk manifests, bounded `ollama list`), LM Studio (`/api/v0/models`, `/api/v1/models`, `/v1/models`, `.gguf` disk scan), llama.cpp (`/props`), Jan (`:1337`), GPT4All (`:4891`), KoboldCpp (`:5001`), vLLM (`:8000`), and Docker Model Runner (`:12434`) in parallel. Press `r` inside `Alt+M` to rescan or pass `--url <loopback>` to `velm model`.
- **Hardened Security & Supply Chain:** Zero yanked dependencies (`serde` `1.0.230`, `pin-project-lite` `0.2.19`), SHA-pinned GitHub Actions, strict version validation/TLS 1.2/zip-slip checks in installers, atomic `0o600` config writes, strict `shell_quote_command`, `ALLOWED_SWARM_CLIS` allowlist + ANSI/metachar sanitization in `swarm`, and CSI/OSC 52/C0/C1/bidi sanitization on all untrusted model outputs and names.
- **Clean Redesign, Zero Emojis, Zero Duplication:** Minimalist top bar (`[ Chat ] [ Terminal ]` + model pill + `Comandos` + optional `ctx %`), clean sidebar without duplicated live docks, 10-item `Ctrl+K` palette, rounded borders, and refined dark-slate `vesper` default palette.
- **Visual Orchestrator (`Ctrl+O`) & Swarm (`velm swarm`):** Unified org chart, selected-agent activity, live context/cost meter, explicit `← volver` navigation, and multi-agent Swarm worktrees (`dev`, `audit`, `research`) with upfront consumption warning and `velm swarm stop`.
- **OSC 133 Semantic Blocks (zsh & PowerShell) & Isolated State:** [`shell/term.zsh`](shell/term.zsh) and [`shell/term.ps1`](shell/term.ps1) emit `A/B/C/D` prompt marks (`Ctrl+G`, `Ctrl+B y`, `Ctrl+B Alt+E`), while `velm` keeps isolated config (`~/.config/velm/config.toml` / `%APPDATA%\velm\config.toml`) and sockets (`velm.sock`, `velm-client.sock`).

---

## Local Suite

All companion binaries share strict validation via [`crates/term-config`](crates/term-config) and can be launched from `Ctrl+K` or standalone from any shell.

| Binary | Purpose | Network / Safety Policy | Output | Guide |
|---|---|---|---|---|
| **`velm`** | OpenCode-style local Chat + Terminal multiplexer, Model & Agent Picker (`Alt+M` / `velm model`), Visual Orchestrator (`Ctrl+O`), `velm swarm`, `velm connect`, 10-item `Ctrl+K` palette, `velm overview`, `velm setup`, `velm update` | Zero telemetry, loopback-only local AI HTTP, ANSI/OSC 52 sanitization, atomic `0o600` config writes | TUI / CLI / `--json` | [README.md](README.md) |
| **`term-ai`** | Shell command suggestions (`Ctrl+G` in zsh & PowerShell), last-output explanation, `doctor`, `bench` | **Loopback HTTP only** (`127.0.0.1`, `::1`, `localhost`), `ureq` built **without TLS**, redirects disabled. Destructive commands are commented with `#` (exit 4) | CLI / stream | [docs/asistente.md](docs/asistente.md) |
| **`term-repos`** | Parallel TUI radar of local Git repositories + `2:GitHub` tab via local `gh` CLI (clone/open with `Enter`) | **Read-only local scan** (`GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0`). Never reads GitHub tokens directly; delegates to your local `gh` | TUI / `--json` | [docs/repos.md](docs/repos.md) |
| **`term-claude`** | Live local monitor for Claude sessions, context window bars, costs, detected agent CLIs, and local Ollama models | **Local read-only**, zero cloud calls. Deduplicates by `message.id` and highlights high-context sessions | TUI / `--json` | [docs/claude.md](docs/claude.md) |
| **`term-sql`** | Read-only-by-default PostgreSQL TUI for `local` and `dev` environments | **`env = "prod"` hard-blocked.** AST validation (`sqlparser`), explicit write confirmations (`F2`), transaction timeout | TUI / CLI | [docs/sql.md](docs/sql.md) |

---

## Architecture

```mermaid
flowchart LR
    Host["Alacritty · Ghostty · WezTerm · Kitty · Windows Terminal"] --> Velm["velm<br/>Chat · Terminal · Swarm · OSC 133"]
    Velm --> Shell["Shell + OSC 133<br/>shell/term.zsh · shell/term.ps1 · ^G"]
    Velm --> AI["term-ai<br/>Loopback HTTP (no TLS)"]
    Velm --> Repos["term-repos<br/>Read-only Git + local gh"]
    Velm --> Claude["term-claude<br/>Local transcripts + Ollama"]
    Velm --> SQL["term-sql<br/>local/dev Postgres"]
    AI -. "127.0.0.1 / ::1" .-> LLM["Ollama · LM Studio · llama.cpp · Jan"]
```

---

## Essential Commands & Shortcuts

| Command / Shortcut | Action |
|---|---|
| `velm` | Open directly into the local AI Chat workspace (with streaming & slash commands) |
| `velm --terminal` (`-t`) | Start directly in the persistent Terminal view |
| `Alt+C` / `[ Chat ]` `[ Terminal ]` | Toggle cleanly between Chat and Terminal at any time |
| `Ctrl+R` (in Chat) | Switch to Terminal and stage the last extracted shell command without executing |
| `Alt+M` / `velm model --debug` | Open the Model & Agent Picker (`r` rescans; `--url <loopback>` pins a local endpoint) |
| `velm connect [claude\|antigravity\|ollama]` | 1-step connector for Claude Code, Antigravity, Ollama, Codex, or OpenCode |
| `velm swarm "<goal>"` | Launch Orchestrator / Swarm multi-agent mode (allowlisted CLIs + consumption warning) |
| `velm swarm status` / `velm swarm stop` | Inspect or stop all active swarm workspaces immediately |
| `velm overview` (alias `velm all`, `velm guide`) | Visual map of installed tools, local state, commands, and shortcuts (`--plain`, `--json`) |
| `velm setup` | 20-second interactive wizard for theme, local AI, suite, and auto-start agent |
| `velm update` | Upgrade to the latest SHA-256 verified release (`--print` to inspect first) |
| `velm completion zsh\|bash\|fish\|powershell` | Generate shell completions |
| `Ctrl+K` | Clean 10-item searchable Command Palette |
| `Ctrl+B ?` | Open keybinds & Settings (`theme`, `integrations`, `local ai`) |
| `Ctrl+B c` / `Ctrl+B %` / `Ctrl+B "` | New tab / split pane vertically or horizontally |
| `Ctrl+B y` / `Ctrl+B Alt+E` | Copy last command output / explain last error with local LLM (`OSC 133`) |
| `Ctrl+G` / `Tab` / `Alt+I` | Transform prompt text to command inline / accept ghost suggestion / pause inline AI |
| `Ctrl+B d` | Detach while keeping all sessions and agents running |

---

## Verifiable Privacy

Privacy is enforced across three independent layers — every check runs in [`term-ci.yml`](.github/workflows/term-ci.yml):

1. **Compile-time dependency bans ([`deny.toml`](deny.toml)):** `reqwest`, `hyper`, `hyper-util`, `surf`, `isahc`, `attohttpc`, `rustls`, `native-tls`, and `openssl` are banned workspace-wide. Only `term-ai` may use `ureq` with `default-features = false` (no TLS).
2. **Static CI scan:** Verifies zero `curl`, `wget`, or `nc` invocations in `src/` and `crates/term-*`.
3. **Runtime socket probe:** Run `scripts/net.sh --probe` (macOS/Linux) to observe `velm` via `lsof` and confirm `0` external TCP/UDP sockets.

```bash
cargo deny check bans
bash scripts/net.sh --probe
```

---

## Platform Support

| Platform | Prebuilt Archive | `velm` + `term-ai` / `repos` / `claude` | `term-sql` Keychain | CI Status |
|---|---|---|---|---|
| **macOS Apple Silicon (`arm64`)** | `velm-*-macos-arm64.tar.gz` | Native | Native (macOS Keychain) | Build + nextest + zsh + clippy + deny |
| **macOS Intel (`x86_64`)** | `velm-*-macos-x86_64.tar.gz` | Native | Native (macOS Keychain) | Release build |
| **Linux (`x86_64` / `arm64` musl)** | `velm-*-linux-*.tar.gz` | Native (static musl) | Secret Service (roadmap) | Build + nextest + clippy |
| **Windows 10 / 11 (`x86_64`)** | `velm-*-windows-x86_64.zip` | Native (ConPTY + PowerShell `Ctrl+G`) | Credential Manager (roadmap) | Build + `term-*` tests |

---

## Documentation

- **Website & Interactive TUI:** https://nokky21.github.io/velm/ ([`site/index.html`](site/index.html))
- **Spanish README:** [`README.es.md`](README.es.md)
- **Tool Guides:** [`docs/asistente.md`](docs/asistente.md) · [`docs/repos.md`](docs/repos.md) · [`docs/sql.md`](docs/sql.md) · [`docs/claude.md`](docs/claude.md)
- **Shell & Terminal Extras:** [`shell/term.zsh`](shell/term.zsh) · [`shell/term.ps1`](shell/term.ps1) · [`extras/alacritty.toml`](extras/alacritty.toml)
- **License & Attribution:** [`LICENSE`](LICENSE) · [`NOTICE`](NOTICE)
