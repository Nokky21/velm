<div align="center">

<img src="assets/velm-banner.svg" alt="velm — Tu workspace de terminal, 100% local" width="100%" />

<br />
<br />

[![CI (term-ci)](https://github.com/Nokky21/velm/actions/workflows/term-ci.yml/badge.svg)](https://github.com/Nokky21/velm/actions/workflows/term-ci.yml)
[![Release](https://img.shields.io/github/v/release/Nokky21/velm?color=e5a93c&labelColor=131313)](https://github.com/Nokky21/velm/releases/latest)
![Plataformas: macOS · Linux · Windows](https://img.shields.io/badge/plataformas-macOS%20%C2%B7%20Linux%20%C2%B7%20Windows-131313?labelColor=131313)
![Rust 1.96.1](https://img.shields.io/badge/rust-1.96.1-131313?labelColor=131313)
[![Licencia: Apache-2.0](https://img.shields.io/badge/licencia-Apache--2.0-131313?labelColor=131313)](LICENSE)

<p>
  <a href="README.md">English</a> · <strong>Español</strong>
</p>

<p>
  <a href="https://nokky21.github.io/velm/">Web y TUI interactiva</a> ·
  <a href="#instalación-rápida">Instalar</a> ·
  <a href="#suite-local">Suite local</a> ·
  <a href="#privacidad-verificable">Privacidad</a> ·
  <a href="#soporte-por-plataforma">Plataformas</a> ·
  <a href="#documentación">Documentación</a>
</p>

</div>

---

**`velm`** es un gestor de workspaces de terminal en Rust pensado para trabajar **100% en local** en **macOS, Linux y Windows**. Corre dentro de tu emulador favorito (Alacritty, Ghostty, WezTerm, Kitty o Windows Terminal), mantiene tus sesiones vivas en un daemon local, integra marcas semánticas `OSC 133` e incluye una suite modular opcional (`term-ai`, `term-repos`, `term-claude`, `term-sql`) con **cero telemetría verificable**.

> **Sobre el fork:** `velm` es un fork bajo licencia [Apache-2.0](LICENSE) de [`herdrdev/herdr`](https://github.com/herdrdev/herdr) (`v0.9.5`). Consulta [NOTICE](NOTICE) para ver la atribución completa y el inventario de ficheros modificados y añadidos.

---

## Instalación rápida

Los binarios precompilados y firmados con SHA-256 están disponibles en [GitHub Releases](https://github.com/Nokky21/velm/releases/latest) (`macos-arm64`, `macos-x86_64`, `linux-x86_64`, `linux-arm64`, `windows-x86_64`).

### macOS y Linux

```bash
curl -fsSL https://nokky21.github.io/velm/install.sh | sh
```

### Windows 10 / 11 (PowerShell)

```powershell
irm https://nokky21.github.io/velm/install.ps1 | iex
```

### Primeros pasos (20 segundos)

```bash
velm overview                  # mapa visual de herramientas instaladas, estado, comandos y atajos
velm setup                     # asistente interactivo para tema, IA local, suite y agente al inicio
velm                           # abre la TUI con el dock lateral "suite local"
```

Configuración rápida en una línea:

```bash
velm setup --preset full --local-ai ollama --agent antigravity
```

### Compilar desde fuente (cualquier plataforma)

Requiere **Rust `1.96.1`** (fijado en [`rust-toolchain.toml`](rust-toolchain.toml)) y **Zig `0.16.0`** en el `PATH` (para `libghostty-vt`):

```bash
git clone https://github.com/Nokky21/velm && cd velm
cargo install --path . --locked
cargo install --path crates/term-ai --locked
cargo install --path crates/term-repos --locked
cargo install --path crates/term-claude --locked
cargo install --path crates/term-sql --locked
```

---

## Qué ofrece

- **TUI con ratón y dock lateral `suite local`:** Cambia de workspace, redimensiona paneles y abre **Repos Git**, **Tokens/Contexto de Claude**, **SQL seguro**, **IA local** o la pestaña **`local ai`** en un clic desde la barra lateral.
- **Pestaña `local ai` y arranque automático:** Pulsa `Ctrl+B ?` (o `menu → settings → local ai`) para activar modelos locales (`LM Studio`, `Ollama`, `llama.cpp`), herramientas de la suite y el agente que quieres corriendo siempre al abrir `velm` (`agy`/Antigravity, `ollama`, `claude`, `codex`, `opencode` o comando propio) sin editar TOML a mano.
- **Bloques semánticos `OSC 133`:** [`shell/term.zsh`](shell/term.zsh) emite marcas `A/B/C/D` para copiar la salida exacta del último comando (`Ctrl+B y`) o explicar el último error con tu LLM local (`Ctrl+B Alt+E`).
- **Aislado de `herdr`:** Usa su propia configuración (`~/.config/velm/config.toml` / `%APPDATA%\velm\config.toml`) y sockets propios (`velm.sock`, `velm-client.sock`).

---

## Suite local

Todos los binarios comparten validación en [`crates/term-config`](crates/term-config) y arrancan **apagados por defecto** (`enabled = false`) hasta que los activas con `velm setup` o desde Settings → `local ai`.

| Binario | Qué hace | Política de red / seguridad | Salida | Guía |
|---|---|---|---|---|
| **`velm`** | Multiplexor principal, workspaces, paneles, dock lateral, `velm overview`, `velm setup` | Cero telemetría, sin pings de actualización ni descarga remota de plugins | TUI / CLI / `--json` | [README.es.md](README.es.md) |
| **`term-ai`** | Sugiere comandos en `zsh` (`Ctrl+G`), explica la última salida, `doctor`, `bench` | **Solo HTTP en loopback** (`127.0.0.1`, `::1`, `localhost`), `ureq` compilado **sin TLS**, sin redirecciones. Comandos destructivos salen comentados con `#` (código 4) | CLI / stream | [docs/asistente.md](docs/asistente.md) |
| **`term-repos`** | Radar TUI paralelo de repositorios Git locales, ramas, cambios y worktrees | **Solo lectura.** Ejecuta `git` con `GIT_OPTIONAL_LOCKS=0` y `GIT_TERMINAL_PROMPT=0`. Red solo si pulsas `r` | TUI / `--json` | [docs/repos.md](docs/repos.md) |
| **`term-claude`** | Monitor local de sesiones en `~/.claude/projects` (contexto, tokens, sidechain y coste) | **Solo lectura local**, cero red. Deduplica por `message.id` y alerta de contexto alto | TUI / `--json` | [docs/claude.md](docs/claude.md) |
| **`term-sql`** | Cliente TUI de PostgreSQL solo lectura por defecto para `local` y `dev` | **`env = "prod"` prohibido.** Análisis AST (`sqlparser`), confirmación explícita en escritura (`F2`) y timeout de transacción | TUI / CLI | [docs/sql.md](docs/sql.md) |

---

## Privacidad verificable

La privacidad se aplica en tres capas independientes — comprobadas en cada push por [`term-ci.yml`](.github/workflows/term-ci.yml):

1. **Bloqueo en compilación ([`deny.toml`](deny.toml)):** `reqwest`, `hyper`, `hyper-util`, `surf`, `isahc`, `attohttpc`, `rustls`, `native-tls` y `openssl` están prohibidos en todo el workspace. Solo `term-ai` puede usar `ureq` sin TLS.
2. **Chequeo estático en CI:** Verifica cero llamadas a `curl`, `wget` o `nc` en `src/` y `crates/term-*`.
3. **Auditoría en ejecución:** Ejecuta `scripts/net.sh --probe` (macOS/Linux) para monitorizar `velm` con `lsof` y confirmar `0` sockets externos.

---

## Soporte por plataforma

| Plataforma | Archivo de release | `velm` + `term-ai` / `repos` / `claude` | Llavero `term-sql` | Estado CI |
|---|---|---|---|---|
| **macOS Apple Silicon (`arm64`)** | `velm-*-macos-arm64.tar.gz` | Nativo | Nativo (Llavero macOS) | Build + nextest + zsh + clippy + deny |
| **macOS Intel (`x86_64`)** | `velm-*-macos-x86_64.tar.gz` | Nativo | Nativo (Llavero macOS) | Release build |
| **Linux (`x86_64` / `arm64` musl)** | `velm-*-linux-*.tar.gz` | Nativo (musl estático) | Secret Service (roadmap) | Build + nextest + clippy |
| **Windows 10 / 11 (`x86_64`)** | `velm-*-windows-x86_64.zip` | Nativo (ConPTY) | Credential Manager (roadmap) | Build + tests `term-*` |

---

## Documentación

- **Web y TUI interactiva:** https://nokky21.github.io/velm/ ([`site/index.html`](site/index.html))
- **README en inglés:** [`README.md`](README.md)
- **Guías por herramienta:** [`docs/asistente.md`](docs/asistente.md) · [`docs/repos.md`](docs/repos.md) · [`docs/sql.md`](docs/sql.md) · [`docs/claude.md`](docs/claude.md)
- **Extras de shell y terminal:** [`shell/term.zsh`](shell/term.zsh) · [`extras/alacritty.toml`](extras/alacritty.toml)
- **Licencia y atribución:** [`LICENSE`](LICENSE) · [`NOTICE`](NOTICE)
