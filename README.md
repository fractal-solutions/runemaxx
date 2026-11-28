# runemaxx · Agentic Studio

A Copilot-style coding agent desktop app: **runemaxx** is the agentic core (Bun/TypeScript, built on qflow), **Rune** is the native GPU-rendered UI (Rust). The two processes talk over a small bidirectional NDJSON channel on stdin/stdout, so either side can be tested independently.

This is v1: streaming chat, sessions sidebar, file/search/git/shell tools, approval gates with an "always allow" option, and a real split/unified diff inspector.

```
┌─────────────────────────────────────────────────────────┐
│ Rune app (Rust)                                         │
│  sessions │ chat + tool cards + approval │ diff inspector│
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
- The UI uses Rune's GPU visuals — gradients, glass panels, luminous ambient layers, spring transitions — plus `rune-kit`'s markdown and diff components.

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
# QFLOW_CWD=C:/path/to/the/project/you/want/the/agent/to/edit
```

Then run the same command again:

```powershell
bun run start
```

Bun loads `.env` automatically and the value is inherited by the Rust app and its child agent. `.env` is gitignored; only `.env.example` is committed. You can also change provider/model/key from the app's **Settings** panel — the key is sent to the child agent over stdin and is never written to disk.

Other useful commands:

```powershell
bun run selftest    # offline protocol + approval-gate smoke test
bun run app         # run the app directly (requires cargo on PATH, no .env setup)
bun run agent:mock  # run just the agent against the mock adapter
```

Errors and agent stderr appear in an in-app **Diagnostics** panel with **Copy all** and **Clear** buttons, so you can paste the full message without selecting text.

## Headless verification (Rune's agent tooling)

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo build --manifest-path app/Cargo.toml
$bin = 'target\debug\runemaxx.exe'

& $bin --list-scenes
& $bin --scene chat --snap target/chat.png --size 1180x760 --settle
& $bin --scene approval --snap target/approval.png --settle
& $bin --scene diff --snap target/diff.png --settle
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

Methods: `initialize`, `config.set`, `session.new/list/get/delete`, `prompt`, `cancel`, `shutdown`; events: `assistant.start/delta/end`, `tool.start/end`, `turn.start/end`, `session.added/updated`, `config.changed`.

## Tools and approvals

| Tool | Side effect | Approval |
| --- | --- | --- |
| `repo_read_file`, `repo_list_dir`, `repo_search` | read | automatic |
| `repo_write_file`, `repo_edit_file` | write | prompt; diff appears in inspector |
| `repo_shell` | execute | prompt |
| `repo_git_status`, `repo_git_diff` | read | automatic |

Wire names use underscores because DeepSeek/OpenAI-compatible tool-name validation rejects `.`. The UI renders them with dots.

Paths are confined to `QFLOW_CWD`. "Always" adds the tool to an in-process allow-list; "auto-approve" in Settings disables all gates. Writes emit before/after text and Rune renders it with `FileDiff::from_texts`.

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
