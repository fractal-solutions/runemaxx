<p align="center">
  <img src="app/assets/maxx-icon.png" width="96" alt="Maxx logo" />
</p>

<h1 align="center">Maxx</h1>

<p align="center">
  A native desktop coding agent that works in your projects, streams its answers, and asks before it changes anything.
</p>

Maxx pairs a Bun/qflow agent core with a fast Rune GPU interface. It can inspect a codebase, edit files, run shell and git commands, show diffs, keep several conversations organized, and answer with native interactive surfaces — all without leaving the app.

> **Early release:** Maxx is in active development. Start in mock mode to explore the UI, then connect DeepSeek, OpenAI, OpenRouter, Anthropic, or a local Ollama model.

## Download

### Install via npm

Maxx is published on npm as [`maxxcode`](https://www.npmjs.com/package/maxxcode). The package downloads the matching Maxx GitHub Release binary for your platform during install, then launches the desktop app.

```bash
npm install -g maxxcode --allow-scripts=maxxcode
```

Run it with:

```bash
maxxcode
```

`--allow-scripts=maxxcode` is required on npm 11.17+ because install scripts are blocked by default. On older npm versions the flag is unnecessary:

```bash
npm install -g maxxcode
```

Bun global installs also work, but postinstall must be trusted:

```bash
bun add -g maxxcode
bun pm -g trust maxxcode
maxxcode
```

If `maxxcode` reports that the binary is missing, rerun the installer manually:

```bash
node "<global-node_modules>/maxxcode/lib/install.js"
```

Supported npm install platforms: `win32/x64`, `darwin/arm64`, `linux/x64`. This installs the **desktop GUI app** (not a CLI agent); `maxx-agent` is bundled internally. If postinstall scripts are disabled/blocked, reinstall with `--allow-scripts=maxxcode`, trust the package in Bun, or download a release archive manually.

### Release archives

Grab the archive for your platform from **GitHub → Releases**:

| Platform | Archive | Run |
| --- | --- | --- |
| Windows x64 | `Maxx-<version>-windows-x64.zip` | `Maxx.exe` |
| macOS arm64 | `Maxx-<version>-macos-arm64.tar.gz` | `Maxx` |
| Linux x64 | `Maxx-<version>-linux-x64.tar.gz` | `maxx` |

Each archive contains the Rune app and a compiled `maxx-agent` executable, so Bun and Rust are **not** required. On first run, Maxx copies `.env.example` to `~/.runemaxx/.env` and starts in mock mode. Edit that file to connect a real provider. Provider and UI settings still persist in `~/.runemaxx/settings.json`.

Prefer a specific agent build? Set `QFLOW_AGENT` to its path; point it at a `.ts` file to run it through Bun, or at an executable to launch it directly.

## Highlights

- **Streaming chat** with readable tool calls and no raw JSON in the conversation.
- **Native interactive surfaces (MaxxUI)** — dashboards, tables, forms, status cards, and buttons rendered by Rune instead of Markdown, with allowlisted JSON-only components and actions that round-trip to the agent.
- **Project workspaces** under one MAXX folder; switch, ZIP-export, and typed-confirm delete from the sidebar.
- **Context-aware session titles** based on the result of the first turn, so the sidebar stays scannable.
- **Per-session approval modes** — Ask, Auto, and Locked — with destructive commands always gated.
- **49 qflow tools** for repository work, keyless web search, SQLite, browser/UI testing, verification, checkpoints, long-running processes, and MaxxUI surfaces.
- **Process panel** for dev servers and watchers: list, tail, stop, restart, and detected URLs/ports.
- **MCP server loading** from settings into the same qflow registry, with declared scopes and hidden secrets.
- **Settable, bounded timeouts** for LLM idle, tools, approvals, web, browser, MCP, and title generation.
- **Built-in diff viewer** for file writes and edits.
- **Provider switching** from the app; API keys stay local and are never shown back in the UI.
- **Clear turn states** — READY, RUNNING, RETRYING, WAITING, STOPPED — with honest retry behavior.
- **High-contrast light and dark themes**, with a compact approval gate and copyable diagnostics.

## Get started

### Requirements for building from source

- [Bun](https://bun.sh) 1.x
- Rust 1.99.1 with MSVC build tools on Windows
- An API key for a hosted provider, **or** Ollama, **or** mock mode

The prebuilt archives have no Bun or Rust requirement. For a source checkout, the first launch creates `.env` from `.env.example`, makes sure Cargo is on `PATH`, and opens the app with the mock adapter. No key is needed:

```powershell
bun run start
```

To use a real provider, edit the generated `.env`, then run the same command again:

```dotenv
QFLOW_MOCK=0
DEEPSEEK_API_KEY=sk-...
# QFLOW_PROVIDER=deepseek
# QFLOW_MODEL=deepseek-chat
# RUNEMAX_HOME=C:/path/to/your/MAXX-projects
# QFLOW_CWD=C:/path/to/the/project/you/want/Maxx/to/edit
# RUNEMAX_THEME=dark
```

```powershell
bun run start
```

Bun loads `.env` automatically and passes the configuration to the native app and its agent process. `.env` is gitignored; only `.env.example` is committed.

## Using Maxx

### Projects

Each direct child folder of `RUNEMAX_HOME` is a project. The default home is `~/runemaxx` and is created on startup.

Use the **PROJECTS** card in the sidebar to:

- create a new project folder with **New folder** and **Create**
- select an existing folder as the working directory
- press **ZIP** to export a project through a native **Save as** dialog
- press **×** to delete a project after typing its exact folder name

Exports include the whole folder (including empty directories) and are written where you choose; Maxx refuses to save an archive inside the folder being zipped. Deletion is limited to direct children of `RUNEMAX_HOME`, and the agent also checks the typed name before removing anything. If you delete the active project, Maxx moves the working directory back to the MAXX home folder.

The active folder is shown in the **PROJECT** strip above the chat. Maxx confines file tools to that folder.

### Sessions

Use **+ New session** to start a fresh conversation. Maxx assigns a safe fallback immediately, then replaces it after the first successful turn with a short title based on the actual request, assistant result, and tools used — for example “Agent bridge” or “SQLite migration status”. If title generation is unavailable, it uses a deterministic context fallback. Session rows stay title-only and show a running indicator while a turn is active; the approval mode lives in the **PERMISSIONS** bar.

### Interactive surfaces (MaxxUI)

Maxx can answer with an inline native surface instead of a wall of Markdown: verification dashboards, project overviews, tables, status cards, and small forms. The agent sends allowlisted JSON; Rune renders it with the same theme, typography, and controls as the rest of the app.

- **Components:** `Card`, `Column`, `Row`, `Divider`, `Text`, `Badge`, `Stat`, `KeyValue`, `Table`, `Progress`, `Callout`, `Chart`, `Tabs`, `Display`, `Keypad`, `Button`, `TextField`, `Checkbox`, `Select`, and `Slider`. Nested trees, flat component lists, `type`/`kind` aliases, and common tone/variant names are normalized to the catalog.
- **Charts:** `Chart` renders native line, area, bar, column, donut/pie, and sparkline views with labels, legends, tones, and optional value labels.
- **Local inputs:** `Display` + `Keypad` provide working calculator, number, letter, and direction pads. Sliders, tabs, keypads, and text fields update locally; values only reach the agent on an explicit submit.
- **Bindings:** values use `{"@path":"/key"}` against a JSON data model, so an update can refresh a dashboard without rebuilding the transcript.
- **Actions:** buttons and inputs send a structured `ui.action` back to the agent; the agent can answer, run a tool, or update the surface. Tabs with a `child` panel switch locally and instantly; use a Tabs action only when a tab needs fresh server data. Destructive actions still go through the normal approval gate.
- **Scroll behavior:** surface updates are applied in place instead of reloading the transcript, so an open dashboard does not jump back to the bottom when its data changes.
- **Persistent access:** a toolbar `UI` button and a `MaxxUI` chip beside the composer open the newest surface in the right inspector, so a dashboard stays available while the chat scrolls.
- **Safety:** no HTML, CSS, JavaScript, images, or functions cross the wire. Components are allowlisted; unknown properties are ignored, and depth, node count, text, data size, action context, and table rows are bounded. Obvious secrets are redacted before persistence.

The agent exposes `ui_render`, `ui_update`, and `ui_delete`. See [`docs/agent-ui.md`](docs/agent-ui.md) for the protocol, catalog, renderer mapping, and phased implementation notes.

### Approvals

The **PERMISSIONS** bar is always visible above the chat:

| Mode | Behavior |
| --- | --- |
| **Ask** | Prompt for every write or shell action. |
| **Auto** | Routine actions flow; “Always” is remembered per session and action. |
| **Locked** | Every action prompts, even previously allowed ones. |

Destructive shell commands — including `rm -rf`, `rmdir /s`, `git clean -fdx`, `git reset --hard`, force push, and similar patterns — always open a compact gate in every mode. **Always** is hidden for those commands.

Approval cards line up with diagnostics cards, and both are padded away from the turn-status strip above the composer.

### Providers and keys

Open **Controls** in the toolbar to change provider, model, API key, theme, and MAXX home. Supported presets include DeepSeek, OpenAI, OpenAI-compatible endpoints, OpenRouter, Anthropic, and Ollama. Custom base URLs can be set in `.env`. Settings persist at `~/.runemaxx/settings.json`, outside your project folders. That file also stores timeout settings and MCP server configuration. Secret env-ref values are never written there by the UI; only server metadata and env-ref key names are stored.

The API key is stored locally and is never returned by the agent’s public configuration response.

### Timeouts

The **Controls** panel has a **TIMEOUTS** card. Every value is in milliseconds and is clamped by the agent, so a mistaken setting cannot hang a turn:

| Setting | Default | What it bounds |
| --- | --- | --- |
| LLM idle | `1800000` | Time between streamed model bytes; resets on every byte. |
| Tool default | `120000` | Hard limit for one-shot qflow tool calls. |
| Approval wait | `300000` | How long a tool waits for a human approval card. |
| Web | `30000` | Keyless search and page fetch network deadline. |
| Browser | `60000` | Chrome/Edge DevTools connect and command deadline. |
| MCP | `60000` | MCP initialize, tool list, and tool call deadline. |
| Title | `8000` | Best-effort session title generation. |

`OVERRIDES` accepts a JSON object such as `{"repo_shell":300000}`. Keys can be exact tool names or prefixes such as `repo_`; the longest match wins. One-shot tools always keep a finite limit. Only a command started explicitly as a background process is allowed to run past a turn.

### MCP servers

Use the **MCP SERVERS** card in **Controls** to add, enable, disable, or remove a stdio MCP server. Give it a unique name, a command, arguments, and the scopes it declares:

| Scope | Allows |
| --- | --- |
| `repo:read` | Read-only repository and MCP tools. |
| `repo:write` | Repository mutations and other write-like MCP tools. |
| `network` | Network reads and calls. |
| `shell` | Shell-like MCP calls. |
| `browser` | Browser reads. |

Maxx launches the command locally, speaks newline-delimited JSON-RPC over stdio, and registers each advertised tool as `mcp_<server>_<tool>` in the qflow registry. Scopes are enforced before every MCP call; write-like calls follow the session approval mode. Only add servers you trust — they run with the agent’s local privileges.

Secrets are **references, not values**. The UI only ever sees `envRefKeys`; it never renders the value behind a reference. To give an MCP server a secret, add an entry to `~/.runemaxx/settings.json` after creating the server in the UI:

```json
{
  "mcpServers": [
    {
      "id": "odoo",
      "command": "bun",
      "args": ["run", "mcp/odoo.ts"],
      "cwd": "",
      "permissions": ["repo:read", "network"],
      "envRefs": { "ODOO_TOKEN": "ODOO_API_TOKEN" },
      "enabled": true
    }
  ]
}
```

Here `ODOO_TOKEN` is the variable name passed to the MCP child, and `ODOO_API_TOKEN` is the secret already present in the agent environment. The UI will show `ODOO_TOKEN` as an env ref key, never its contents. Changes to the server list are preserved by the agent when the UI sends settings back, so adding an `envRefs` map this way survives later UI edits.

### Themes and window icon

Use **Dark / Light** in the toolbar to switch between two flat, opaque, high-contrast themes. Set `RUNEMAX_THEME=light` or `RUNEMAX_THEME=dark` in `.env` to choose one at startup.

The Maxx mark appears once in the app, in the title bar beside the sidebar toggle, and as the window/taskbar icon on Windows. It is generated from `app/assets/maxx-icon.png`; run `bun run icon` to regenerate it. The running window, title bar, taskbar, and Alt+Tab use the icon automatically. An Explorer icon for the `.exe` itself would need a bundled `.ico` resource.

## Reliability

A slow provider should not fail just because no bytes arrive for a few minutes while you look away. Maxx uses a 30-minute socket idle deadline that resets on every streamed byte, and retries a stalled or dropped LLM call up to three times. Partial streamed text is cleared between attempts so a new answer never stitches onto an old one.

The toolbar pill and the strip above the composer always state what is happening:

| State | Meaning | What to do |
| --- | --- | --- |
| **READY** | Nothing is running. | Send a request. |
| **RUNNING** | The turn is active — streaming or using tools. | Wait, or press **Stop**. |
| **RETRYING** | A stalled call is being retried; the turn is still active. | Do nothing — do not resend. |
| **WAITING** | Paused on an approval gate. | Approve or deny. |
| **STOPPED** | The turn finished or failed; nothing is running. | Press **Retry turn** after a timeout/connection failure, or send a new request. |

**Retry turn** replays the same user message after rewinding the transcript, so you do not create a duplicate prompt. Tool actions that already completed may run again.

Agent stderr and protocol errors appear in the in-app **Diagnostics** card with **Copy all** and **Clear**, so the full text is easy to paste into an issue report.

## Tools

Maxx exposes 49 built-in tools through one qflow `ToolRegistry`, plus any `mcp_<server>_<tool>` loaded from configured MCP servers. The same tool contracts produce the LLM schemas, the approval rules, and the clickable summaries in the chat.

| Group | Tools | Approval |
| --- | --- | --- |
| Inspect | `repo_read_file`, `repo_list_dir`, `repo_search`, `repo_glob`, `repo_grep`, `repo_read_many` | Automatic |
| Change | `repo_write_file`, `repo_edit_file`, `repo_patch`, `repo_move`, `repo_delete` | Prompt; `repo_delete` always prompts; writes open the diff inspector |
| Run & verify | `repo_shell`, `task_run`, `code_diagnostics`, `repo_git_status`, `repo_git_diff`, `git_log`, `verify_change` | Prompt for execution; destructive commands always prompt |
| Plan | `plan_update`, `checkpoint` | Automatic; checkpoints live under `~/.runemaxx` |
| Web | `web_search`, `web_fetch` | Search is keyless; fetch prompts in Ask mode |
| SQLite | `db_schema`, `db_query`, `db_explain`, `db_execute`, `db_migrate_status` | Reads are automatic; writes prompt and destructive SQL always prompts |
| Browser/UI | `browser_open`, `browser_snapshot`, `browser_click`, `browser_type`, `browser_assert`, `browser_screenshot`, `browser_console`, `browser_network`, `browser_close` | Local Chrome/Edge automation; screenshots save under the project |
| Processes | `process_start`, `process_list`, `process_logs`, `process_wait`, `process_stop`, `process_restart` | Start/stop/restart prompt; public binds and dangerous commands always prompt |
| Interactive UI | `ui_render`, `ui_update`, `ui_delete` | Automatic; allowlisted JSON surfaces only; actions that ask for destructive work still prompt |
| MCP | `mcp_<server>_<tool>` | Declared scopes enforced; write-like calls follow session approval mode |

`web_search` needs no account or API key. It tries DuckDuckGo HTML first, then DuckDuckGo Lite, Mojeek, and Wikipedia, and reports which source answered. It never invents links. `web_fetch` pulls a public page as readable text and stays behind an approval gate.

Database tools work on SQLite files inside the active project. `db_query`, `db_explain`, `db_schema`, and `db_migrate_status` are read-only; `db_execute` uses positional parameters and asks before changing data. Unscoped `DELETE`/`UPDATE`, `DROP`, and similar SQL always prompt.

Browser tools drive an installed Chrome or Edge over the DevTools protocol. Maxx launches a private headless profile, so it does not touch your normal browser session. Set `MAXX_BROWSER` (or `CHROME_PATH`) if your browser is in a nonstandard place, `MAXX_CDP_PORT` to choose a debugging port, or `MAXX_CDP_URL` to attach to an already running browser.

`verify_change` bundles the practical post-edit checks: diff check, git status, project typecheck/lint scripts, and an optional task. `checkpoint` can save, list, load, and restore a named snapshot of a session plus its git state, so risky work has a clean rewind point.

Use `process_start` for dev servers, watchers, and tunnels. It returns immediately with a process id; output and detected `localhost` URLs stream into the **Processes** panel as events. `process_logs`, `process_wait`, `process_stop`, and `process_restart` manage the same process later. Destructive commands and public binds such as `0.0.0.0` always open an approval gate, even in Auto mode or when started from the UI.

Use `ui_render` when a result is easier to scan or act on as a surface, `ui_update` to refresh it after more tool output, and `ui_delete` when it is no longer useful. Surfaces are validated before they reach the renderer; invalid model output comes back as a tool error the agent can correct.

Wire names use underscores for OpenAI/DeepSeek-compatible tool validation. The UI renders them with dots and short human summaries; raw tool JSON never appears in the conversation.

## Configuration reference

Values set in `.env` provide startup defaults; values changed in **Controls** persist locally and take effect on the next change.

| Variable | Default | Purpose |
| --- | --- | --- |
| `QFLOW_MOCK` | `0` | `1` uses the built-in mock adapter. |
| `QFLOW_PROVIDER` | DeepSeek when a key is present, otherwise OpenAI-compatible | Provider preset. |
| `QFLOW_MODEL` | Provider default | Model name. |
| `DEEPSEEK_API_KEY`, `OPENAI_API_KEY`, `OPENROUTER_API_KEY`, `ANTHROPIC_API_KEY` | empty | Provider credentials. |
| `OPENAI_BASE_URL`, `OLLAMA_BASE_URL` | preset default | Custom endpoint. |
| `RUNEMAX_HOME` | `~/runemaxx` | Parent folder for all projects. |
| `QFLOW_CWD` | active saved project | Starting working directory. |
| `QFLOW_AUTO_APPROVE` | `0` | Default for new sessions (`1` = Auto). |
| `QFLOW_MAX_STEPS` | `40` | Maximum agent steps per turn. |
| `QFLOW_HTTP_IDLE_TIMEOUT_MS` | `1800000` | Startup default for LLM idle timeout (ms); `0` is treated as disabled in env compatibility. |
| `QFLOW_TOOL_TIMEOUT_MS` | `120000` | Startup default for one-shot tool timeout (ms). |
| `QFLOW_LLM_ATTEMPTS` | `3` | Attempts for a stalled or connection-failed LLM call. |
| `MAXX_BROWSER`, `CHROME_PATH` | auto-detected | Chrome/Edge executable for browser/UI tools. |
| `MAXX_CDP_PORT` | `9300` + process offset | Debugging port for the private headless browser. |
| `MAXX_CDP_URL` | unset | Attach to an existing Chrome/Edge DevTools endpoint instead of launching one. |
| `RUNEMAX_THEME` | saved theme, else dark | Force `light` or `dark` at startup. |

## Development

```powershell
bun run selftest    # offline protocol, retry, approval, title, ZIP, delete, and MaxxUI render/action smoke test
bun run icon        # regenerate app/assets/maxx-icon.png
bun run app         # run the native app directly (requires Cargo on PATH)
bun run agent:mock  # run just the agent with the mock adapter
```

Headless UI snapshots are useful for checking layout without a display:

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo build --manifest-path app/Cargo.toml
$bin = 'target\debug\runemaxx.exe'

& $bin --list-scenes
& $bin --scene chat --snap target/headless/chat.png --tree target/headless/chat.tree.json --settle
& $bin --scene approval-light --snap target/headless/approval-light.png --settle
& $bin --scene failure --snap target/headless/failure.png --settle
& $bin --scene ui --snap target/headless/ui.png --settle
& $bin --scene ui-calc --snap target/headless/ui-calc.png --settle
```

`--tree` dumps keys, roles, labels, text, and rectangles so layout checks can be automated. Script events in `app/scripts/` use `t`, `type`, `key`, `tap`, and `mark`.

### Architecture

```text
Rune UI (Rust)  ── NDJSON over stdin/stdout ──  Maxx agent (Bun/TypeScript, qflow)
  sidebar, chat, gates, diff                     tools, approvals, provider calls
```

The UI and agent are separate processes, so either can be tested independently. The agent owns approval policy and tool execution; the UI renders agent-initiated requests and sends the user's answer back over the same channel. One JSON object per line carries `req`, `res`, and `evt` messages.

## Roadmap

- Durable sessions and budgets for long-running work
- File tree and multi-pane layouts
- Expand MaxxUI toward full A2UI compatibility (functions, catalog negotiation, conformance)
- Web target via Rune's WASM build
- A trust/sandbox model for custom plugins beyond MCP

## Layout

```text
agent/       agent core, protocol, config, selftest
agent/ui.ts  MaxxUI catalog, validation, limits, and action checks
agent/tools/ qflow tool families: repo, web, database, browser, extras, ui
app/src/     Rune UI: bridge, protocol, state, view, agent_ui, main
app/assets/  Maxx icon used in-app and as the window icon
app/scripts/ headless interaction scripts
docs/        design and protocol notes, including docs/agent-ui.md
vendor/rune/ pinned Rune source for API reference
```
