# runemaxx · Agentic Studio

A Copilot-style coding agent desktop app: **runemaxx** is the agentic core (Bun/TypeScript, built on qflow), **Rune** is the native GPU-rendered UI (Rust). The two processes talk over a small bidirectional NDJSON channel on stdin/stdout, so either side can be tested independently.

This is v1: streaming chat, sessions sidebar, file/search/git/shell tools, per-session approval modes, destructive-command gates, a MAXX projects folder, and a real split/unified diff inspector.

```
┌─────────────────────────────────────────────────────────┐
│ Rune app (Rust)                                         │
│ sessions+projects │ chat + compact gates │ diff inspector │
│       NDJSON over stdio (bridge.rs)                     │
├─────────────────────────────────────────────────────────┤
│ runemaxx agent (Bun/TS, qflow)                          │
│  AsyncFlow → CodingAgentNode → LLMNode                  │
│  ToolRegistry / ToolSpec → read, list, search, write,   │
│  edit, shell, git_status, git_diff                      │
└─────────────────────────────────────────────────────────┘
```

## Why this shape

- runemaxx's agent core is Bun-only and ESM-only; Rune is a native Rust renderer. A JSON-line protocol keeps each side in its native runtime with no FFI.
- The agent uses qflow's `AsyncFlow`, `AsyncNode`, `LLMNode`, `ToolSpec` and `ToolRegistry`. Native tool calls (rather than `AgentEngine`'s JSON-in-a-prompt loop) keep assistant text streamable and work across OpenAI-compatible, DeepSeek, Anthropic and Ollama adapters.
- The UI uses flat, opaque high-contrast light and dark themes plus `rune-kit`'s markdown and diff components.

## Requirements

- Bun (`bun --version`)
- Rust 1.99.1 + MSVC build tools on Windows (`rustup toolchain install 1.99.1`)
- `@fractal-solutions/qflow` 2.0.0-canary.4 (already in `node_modules`)
- An API key for DeepSeek/OpenAI/OpenRouter/Anthropic, **or** Ollama, **or** mock mode.

Rune is pinned to `dacf5d89ba56939c5ff2565c7e6a2983f7f7e276` on `dev`, with the same rev in every dependency and every `[patch.crates-io]` entry (see `Cargo.toml`).

## Run

No API key is required for the first run. One command creates `.env` from `.env.example`, adds cargo to `PATH` if needed, and starts the app with the mock adapter:

```powershell
bun run start
```

To use a real provider, edit the generated `.env`:

```dotenv
QFLOW_MOCK=0
DEEPSEEK_API_KEY=sk-...
# or OPENAI_API_KEY / OPENROUTER_API_KEY / ANTHROPIC_API_KEY
# RUNEMAX_HOME=C:/path/to/your/MAXX-projects
# QFLOW_CWD=C:/path/to/the/project/you/want/the/agent/to/edit
# QFLOW_HTTP_IDLE_TIMEOUT_MS=1800000  # 30 min socket idle deadline (0 disables)
# QFLOW_LLM_ATTEMPTS=3                # retries for stalled/connection-failed calls
```

Then run the same command again:

```powershell
bun run start
```

Bun loads `.env` automatically and the value is inherited by the Rust app and its child agent. `.env` is gitignored; only `.env.example` is committed.

MAXX projects are direct child folders of `RUNEMAX_HOME`, which defaults to `~/runemaxx`. The folder is created on startup. Use the sidebar's **PROJECTS** card to create or switch projects; use **Controls** in the toolbar to change provider, model, API key, and the MAXX home folder. The **PERMISSIONS** bar is always visible above the chat with Ask / Auto / Locked for the active session; new sessions use the default set in **Controls**. UI changes are persisted in a local settings file outside the projects folder, so they survive restarts. Values set explicitly in `.env` still provide the initial defaults.

The toolbar's **Dark / Light** button switches between two flat, opaque high-contrast themes and saves the choice. Set `RUNEMAX_THEME=light` or `RUNEMAX_THEME=dark` in `.env` to force one at startup.

The dark **Maxx** mark is the same PNG in the sidebar, the toolbar, an empty chat, and the window/taskbar icon (title bar, taskbar and Alt+Tab on Windows). The asset lives at `app/assets/maxx-icon.png`; regenerate it with `bun run icon` (the generator uses no native image dependencies). To give Explorer a custom icon for the `.exe` itself, embed a `.ico` resource in the binary — `rune::set_app_icon` covers the running window and taskbar.

Other useful commands:

```powershell
bun run selftest    # offline protocol + approval-gate smoke test
bun run icon        # regenerate app/assets/maxx-icon.png
bun run app         # run the app directly (requires cargo on PATH, no .env setup)
bun run agent:mock  # run just the agent against the mock adapter
```

Errors and agent stderr appear in an in-app **Diagnostics** panel with **Copy all** and **Clear** buttons, so you can paste the full message without selecting text.

### Timeouts, turn states, and retry

A slow provider should not fail just because no bytes arrive for a few minutes while you look away. The agent sets Bun's socket idle deadline to 30 minutes by default (`QFLOW_HTTP_IDLE_TIMEOUT_MS`, milliseconds; `0` disables it). The timer resets on every streamed byte, so it does not cut off a long response. If a connection still stalls or drops, the LLM call is retried up to `QFLOW_LLM_ATTEMPTS` times (default 3) with short backoff; partial streamed text is cleared between attempts so you never see a half-finished reply stitched to a new one.

The toolbar pill and the strip above the composer always show one explicit state:

| State | Meaning | What to do |
| --- | --- | --- |
| `READY` | Nothing is running. | Send a request. |
| `RUNNING` | Turn active — streaming or using tools. | Wait, or press **Stop**. |
| `RETRYING` | A stalled call is being retried automatically; the turn is still active. | Do nothing — do not resend. |
| `WAITING` | Paused on an approval gate. | Approve or deny. |
| `STOPPED` | Turn finished or failed; nothing is running. | Press **Retry turn** after a timeout/connection failure, or send a new request. |

**Retry turn** replays the same user message after rewinding the transcript, so you do not create a duplicate prompt. Tool actions that already completed may run again. There is no ambiguous "Continue" button: a failed turn is plainly stopped, and **Send** always starts a new turn.

## Headless verification (Rune's agent tooling)

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo build --manifest-path app/Cargo.toml
$bin = 'target\debug\runemaxx.exe'

& $bin --list-scenes
& $bin --scene chat --snap target/headless/chat.png --size 1180x760 --settle
& $bin --scene light --snap target/headless/light.png --settle
& $bin --scene approval --snap target/headless/approval.png --settle
& $bin --scene approval-light --snap target/headless/approval-light.png --settle
& $bin --scene failure --snap target/headless/failure.png --settle
& $bin --scene failure-light --snap target/headless/failure-light.png --settle
& $bin --scene controls --snap target/headless/controls.png --settle
& $bin --scene diff --snap target/headless/diff.png --settle
& $bin --scene chat --tree target/tree.json --settle
& $bin --scene chat --script app/scripts/compose.json --snap target/composed.png --settle
```

`--tree` dumps keys, roles, labels, text and rects, so an agent can assert on the UI without a display. Script events use `t`, `type`, `key`, `tap`, `mark` (see `app/scripts/compose.json`).

## Protocol

One JSON object per line. Requests expect a response; events are one-way.

```jsonc
// UI → agent
{"t":"req","id":7,"method":"prompt","params":{"sessionId":"...","text":"Fix the retry test"}}
{"t":"res","id":12,"ok":true,"result":{"approved":true,"always":false}} // approval answer

// agent → UI
{"t":"evt","method":"assistant.delta","params":{"sessionId":"...","id":"...","delta":"I'll "}}
{"t":"evt","method":"tool.start","params":{"sessionId":"...","id":"...","name":"repo_edit_file","args":{}}}
{"t":"req","id":12,"method":"approval.request","params":{"tool":"repo_edit_file","reason":"...","preview":"..."}}
```

Methods: `initialize`, `config.set`, `workspace.list/create/select`, `session.new/list/get/delete/setApproval`, `prompt`, `cancel`, `shutdown`; events: `assistant.start/delta/end`, `tool.start/end`, `turn.start/end`, `session.added/updated`, `config.changed`, `workspace.changed`.

## Tools and approvals

| Tool | Side effect | Approval |
| --- | --- | --- |
| `repo_read_file`, `repo_list_dir`, `repo_search` | read | automatic |
| `repo_write_file`, `repo_edit_file` | write | prompt; diff appears in inspector |
| `repo_shell` | execute | prompt; destructive commands always prompt |

Wire names use underscores because DeepSeek/OpenAI-compatible tool-name validation rejects `.`. The UI renders them with dots.

Paths are confined to the active project under `RUNEMAX_HOME`. Each session has its own approval mode:

- **Ask** — prompt for every write/shell action.
- **Auto** — routine actions flow; "always allow" is remembered per session and per action.
- **Locked** — every action prompts, even ones previously allowed.

Destructive shell commands (`rm -rf`, `rmdir /s`, `Remove-Item -Recurse`, `git clean -fdx`, `git reset --hard`, force push, `sudo`, pipe-to-shell, and similar) **always** open a compact gate, in every mode, and cannot be covered by "Always". The gate hides **Always** for those commands. Writes emit before/after text and Rune renders it with `FileDiff::from_texts`.

## Roadmap

- MCP tool import/export through qflow's `ToolRegistry` / `QFlowMCPServer`
- Durable sessions (`SQLiteCheckpointer`) and budgets/tracing for long runs
- File tree, multi-pane layouts, reusable rune-kit components extracted into a design system
- Web target via Rune's wasm build

## Layout

```
agent/       runemaxx agent core, protocol, tools, mock adapter, selftest
app/src/     Rune UI: bridge.rs, protocol.rs, state.rs, view.rs, main.rs
app/scripts/ headless interaction scripts
vendor/rune/ pinned Rune source for API reference (not a build dependency)
```
