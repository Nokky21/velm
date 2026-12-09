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

- **Arranque directo tipo OpenCode y selector rápido de modelos (`Alt+M` / clic en la barra):** Al abrir `velm` entras directo a tu terminal sin pantallas previas ni pasos extra. Haz clic en el pill de modelo (`● IA: Ollama · modelo ▾` o `○ elegir modelo ▾`), pulsa `Alt+M` o ejecuta `velm model` para ver y elegir en 1 clic entre todos tus modelos locales (Ollama, LM Studio, llama.cpp, Jan) y tus agentes instalados.
- **Detección robusta de modelos locales y autocompletar inline:** Explora en paralelo IPv4/IPv6, `OLLAMA_HOST`, `LM_STUDIO_URL`, `OPENAI_BASE_URL` (solo loopback), API `/api/v0/models` de LM Studio y modelos de Ollama ya descargados en disco. Al escribir en tu consola recibes sugerencias fantasma directo junto al cursor (`Tab`/`→` aceptar, `Ctrl+G` transformar texto a comando, `Alt+I` pausar), sin ventanas aparte.
- **Hub de agentes en 1 clic (`velm connect --launch`) y detección ampliada en Windows:** Encuentra automáticamente Antigravity (CLI `agy`/`antigravity` y desktop IDE en `AppData`/`Programs`/`resources/app/bin`), Claude Code, Ollama, Codex y OpenCode aunque no estén en el `PATH`, maneja wrappers `.cmd`/`.bat` en Windows y crea los directorios/hooks faltantes sin editar JSON.
- **Orquestador visual (`Ctrl+O`) y modo Enjambre (`velm swarm`) compatible con PowerShell 5.1:** Vista unificada con organigrama en vivo, actividad y consumo en vivo (`◈ 58% · $0.39`), botón `← volver`, y enjambres multi-agente (`dev`, `audit`, `research`) en Git worktrees aislados con rutas resueltas, tu modelo local activo, **aviso obligatorio de consumo elevado** y parada con `velm swarm stop`.
- **Bloques semánticos `OSC 133` (zsh y PowerShell) y aislamiento:** [`shell/term.zsh`](shell/term.zsh) y [`shell/term.ps1`](shell/term.ps1) activan `Ctrl+G`, `Ctrl+B y` y `Ctrl+B Alt+E`, mientras `velm` usa su propia configuración (`~/.config/velm/config.toml` / `%APPDATA%\velm\config.toml`) y sockets propios (`velm.sock`, `velm-client.sock`).

---

## Suite local

Todos los binarios comparten validación en [`crates/term-config`](crates/term-config) y se abren desde la barra superior, `Ctrl+K` o directamente en cualquier consola.

| Binario | Qué hace | Política de red / seguridad | Salida | Guía |
|---|---|---|---|---|
| **`velm`** | Multiplexor principal, selector de modelos/agentes (`Alt+M` / `velm model`), widgets en vivo, orquestador visual `Ctrl+O`, `velm swarm`, `velm connect`, paleta `Ctrl+K`, `velm overview`, `velm setup`, `velm update` | Cero telemetría, sin pings de actualización ni descarga remota de plugins | TUI / CLI / `--json` | [README.es.md](README.es.md) |
| **`term-ai`** | Sugiere comandos en `zsh` y `PowerShell` (`Ctrl+G`), explica la última salida, `doctor`, `bench` | **Solo HTTP en loopback** (`127.0.0.1`, `::1`, `localhost`), `ureq` compilado **sin TLS**, sin redirecciones. Comandos destructivos salen comentados con `#` (código 4) | CLI / stream | [docs/asistente.md](docs/asistente.md) |
| **`term-repos`** | Radar TUI paralelo de repos Git locales + pestaña `2:GitHub` vía tu `gh` CLI local (clonar/abrir con `Enter`) | **Solo lectura local** (`GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0`). Nunca lee tokens de GitHub; delega en tu `gh` | TUI / `--json` | [docs/repos.md](docs/repos.md) |
| **`term-claude`** | Monitor local de sesiones Claude, barras de contexto, costes, CLIs de agentes detectados y modelos Ollama locales | **Solo lectura local**, cero nube. Deduplica por `message.id` y alerta de contexto alto | TUI / `--json` | [docs/claude.md](docs/claude.md) |
| **`term-sql`** | Cliente TUI de PostgreSQL solo lectura por defecto para `local` y `dev` | **`env = "prod"` prohibido.** Análisis AST (`sqlparser`), confirmación explícita en escritura (`F2`) y timeout de transacción | TUI / CLI | [docs/sql.md](docs/sql.md) |

---

## Comandos y atajos esenciales

| Comando / Atajo | Acción |
|---|---|
| `velm` | Abre directo tu terminal limpia con selector de modelos y widgets en vivo |
| `Alt+M` / clic en `IA: modelo ▾` / `velm model` | Abre el selector de modelos locales (Ollama, LM Studio, llama.cpp, Jan) y agentes instalados |
| `Ctrl+O` (o `[⬡ orquestador]`) | Abre el Orquestador visual (organigrama + actividad + tokens); pulsa `Esc` para volver siempre |
| `velm connect [claude\|antigravity\|ollama]` | Conecta Claude Code, Antigravity, Ollama, Codex u OpenCode en 1 paso |
| `velm swarm "<objetivo>"` | Lanza el modo Enjambre multi-agente (con aviso de consumo y confirmación) |
| `velm swarm status` / `velm swarm stop` | Consulta o detiene al instante todos los workspaces de enjambre activos |
| `velm overview` (alias `velm all`, `velm guide`) | Mapa visual de herramientas instaladas, estado local, comandos y atajos (`--plain`, `--json`) |
| `velm setup` | Asistente interactivo de 20s para tema, IA local, suite y agente al inicio |
| `velm update` | Actualiza a la última release verificada con SHA-256 (`--print` para inspeccionar antes) |
| `Ctrl+K` | Paleta rápida de comandos (elegir modelo, orquestador, agentes, repos, tokens, enjambre, temas, tutorial) |
| `Ctrl+G` / `Tab` / `Alt+I` | Convierte texto en comando inline / acepta sugerencia fantasma / pausa IA inline |
| `Ctrl+B y` / `Ctrl+B Alt+E` | Copia la salida del último comando / explica el último error con tu LLM local (`OSC 133`) |
| `Ctrl+B d` | Desconecta dejando sesiones y agentes corriendo en segundo plano |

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
| **Windows 10 / 11 (`x86_64`)** | `velm-*-windows-x86_64.zip` | Nativo (ConPTY + PowerShell `Ctrl+G`) | Credential Manager (roadmap) | Build + tests `term-*` |

---

## Documentación

- **Web y TUI interactiva:** https://nokky21.github.io/velm/ ([`site/index.html`](site/index.html))
- **README en inglés:** [`README.md`](README.md)
- **Guías por herramienta:** [`docs/asistente.md`](docs/asistente.md) · [`docs/repos.md`](docs/repos.md) · [`docs/sql.md`](docs/sql.md) · [`docs/claude.md`](docs/claude.md)
- **Extras de shell y terminal:** [`shell/term.zsh`](shell/term.zsh) · [`shell/term.ps1`](shell/term.ps1) · [`extras/alacritty.toml`](extras/alacritty.toml)
- **Licencia y atribución:** [`LICENSE`](LICENSE) · [`NOTICE`](NOTICE)
