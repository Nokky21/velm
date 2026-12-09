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
velm                           # launch the TUI with the sidebar "suite local" dock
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

- **Zero-Friction Direct Launch & OpenCode-Style Model Picker (`Alt+M` / top bar pill):** `velm` opens straight into your terminal with no blocking setup modal. Click the top-bar model pill (`● IA: Ollama · model ▾` or `○ elegir modelo ▾`), press `Alt+M`, or run `velm model` to search and pick from all detected local models (Ollama, LM Studio, llama.cpp, Jan) and installed coding agents in one click.
- **Parallel Local Model Discovery & Inline Ghost Autocomplete:** Probes IPv4/IPv6, `OLLAMA_HOST`, `LM_STUDIO_URL`, `OPENAI_BASE_URL` (strictly loopback), LM Studio `/api/v0/models`, and on-disk Ollama manifests in parallel. Type normally to receive dimmed ghost completions right on your prompt line (`Tab`/`→` accept, `Ctrl+G` convert text to command inline, `Alt+I` pause) with zero popups or extra tabs.
- **1-Click Agent Hub (`velm connect --launch`) & Expanded Windows Detection:** Automatically finds Antigravity (`agy`/`antigravity` CLI and Desktop IDE under `AppData`/`Programs`/`resources/app/bin`), Claude Code, Ollama, Codex, and OpenCode even outside `PATH`, handles Windows `.cmd`/`.bat` shims, and creates missing hook directories without hand-editing JSON.
- **Visual Orchestrator (`Ctrl+O`) & PowerShell 5.1-Safe Swarm (`velm swarm`):** Unified org chart, selected-agent activity, live context/cost meter (`◈ 58% · $0.39`), explicit `← volver` navigation, and multi-agent Swarm worktrees (`dev`, `audit`, `research`) using resolved binary paths, your active local model, an upfront consumption warning, and 1-command stop (`velm swarm stop`).
- **OSC 133 Semantic Blocks (zsh & PowerShell) & Isolated State:** [`shell/term.zsh`](shell/term.zsh) and [`shell/term.ps1`](shell/term.ps1) emit `A/B/C/D` prompt marks (`Ctrl+G`, `Ctrl+B y`, `Ctrl+B Alt+E`), while `velm` uses its own config (`~/.config/velm/config.toml` / `%APPDATA%\velm\config.toml`) and sockets (`velm.sock`, `velm-client.sock`).

---

## Local Suite

All companion binaries share strict validation via [`crates/term-config`](crates/term-config) and can be launched from the top bar, `Ctrl+K`, or standalone from any shell.

| Binary | Purpose | Network / Safety Policy | Output | Guide |
|---|---|---|---|---|
| **`velm`** | Core terminal multiplexer, Model & Agent Picker (`Alt+M` / `velm model`), Visual Orchestrator (`Ctrl+O`), `velm swarm`, `velm connect`, `Ctrl+K` palette, `velm overview`, `velm setup`, `velm update` | Zero telemetry, no background update pings, no remote plugin downloads | TUI / CLI / `--json` | [README.md](README.md) |
| **`term-ai`** | Shell command suggestions (`Ctrl+G` in zsh & PowerShell), last-output explanation, `doctor`, `bench` | **Loopback HTTP only** (`127.0.0.1`, `::1`, `localhost`), `ureq` built **without TLS**, redirects disabled. Destructive commands are commented with `#` (exit 4) | CLI / stream | [docs/asistente.md](docs/asistente.md) |
| **`term-repos`** | Parallel TUI radar of local Git repositories + `2:GitHub` tab via local `gh` CLI (clone/open with `Enter`) | **Read-only local scan** (`GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0`). Never reads GitHub tokens directly; delegates to your local `gh` | TUI / `--json` | [docs/repos.md](docs/repos.md) |
| **`term-claude`** | Live local monitor for Claude sessions, context window bars, costs, detected agent CLIs, and local Ollama models | **Local read-only**, zero cloud calls. Deduplicates by `message.id` and highlights high-context sessions | TUI / `--json` | [docs/claude.md](docs/claude.md) |
| **`term-sql`** | Read-only-by-default PostgreSQL TUI for `local` and `dev` environments | **`env = "prod"` hard-blocked.** AST validation (`sqlparser`), explicit write confirmations (`F2`), transaction timeout | TUI / CLI | [docs/sql.md](docs/sql.md) |

---

## Architecture

```mermaid
flowchart LR
    Host["Alacritty · Ghostty · WezTerm · Kitty · Windows Terminal"] --> Velm["velm<br/>Daemon · Workspaces · Swarm · OSC 133 · Top Bar"]
    Velm --> Shell["Shell + OSC 133<br/>shell/term.zsh · shell/term.ps1 · ^G"]
    Velm --> AI["term-ai<br/>Loopback HTTP (no TLS)"]
    Velm --> Repos["term-repos<br/>Read-only Git + local gh"]
    Velm --> Claude["term-claude<br/>Local transcripts + Ollama"]
    Velm --> SQL["term-sql<br/>local/dev Postgres"]
    AI -. "127.0.0.1 / ::1" .-> LLM["LM Studio · Ollama · llama.cpp"]
```

---

## Essential Commands & Shortcuts

| Command / Shortcut | Action |
|---|---|
| `velm` | Launch straight into your persistent terminal with live model selector & widgets |
| `Alt+M` / click `IA: model ▾` / `velm model` | Open the searchable Model & Agent Picker (Ollama, LM Studio, llama.cpp, Jan + agents) |
| `velm connect [claude\|antigravity\|ollama]` | 1-step connector for Claude Code, Antigravity, Ollama, Codex, or OpenCode |
| `velm swarm "<goal>"` | Launch Orchestrator / Swarm multi-agent mode (with consumption warning & confirmation) |
| `velm swarm status` / `velm swarm stop` | Inspect or stop all active swarm workspaces immediately |
| `velm overview` (alias `velm all`, `velm guide`) | Visual map of installed tools, local state, commands, and shortcuts (`--plain`, `--json`) |
| `velm setup` | 20-second interactive wizard for theme, local AI, suite, and auto-start agent |
| `velm update` | Upgrade to the latest SHA-256 verified release (`--print` to inspect first) |
| `velm completion zsh\|bash\|fish\|powershell` | Generate shell completions |
| `Ctrl+K` | Quick searchable Command Palette (pick model, orchestrator, agents, repos, tokens, swarm, themes, tour) |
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
