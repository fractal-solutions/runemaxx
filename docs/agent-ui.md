# Maxx Agent UI

Status: MaxxUI v0 implemented on `feature/agent-ui` (phases 1–5). Full A2UI compatibility is still deferred.

## Goal

Let Maxx answer with live, interactive surfaces: dashboards, tables, forms, status cards, and buttons. The user should be able to inspect results and act on them without reading a wall of Markdown or watching tool calls scroll past.

This is an A2UI-shaped feature, not a port of the A2UI JavaScript renderer.

## What A2UI does

A2UI v1.0 is a JSON protocol for agent-generated UI. The agent sends ordered messages; the client renders them with native widgets.

The core pieces are:

- **Surface**: a named UI region owned by one agent/session.
- **Components**: a flat list of typed component instances linked by `id` (an adjacency list), not nested JSON.
- **Data model**: JSON state addressed with JSON Pointers. Components bind to values with `{"@path": "/..."}`.
- **Catalog**: the allowlisted component and function schema shared by agent and renderer. No HTML, CSS, or executable code crosses the wire.
- **Messages**: `createSurface`, `updateComponents`, `updateDataModel`, `deleteSurface`; v1.0 also adds renderer/agent function calls.
- **Actions**: a clicked button can send an `action` event back to the agent; Tabs with `child` panels switch locally without a round-trip.
- **Progressive rendering**: the client can render as components arrive and fill in bindings later.

The useful lesson for Maxx is the shape: **agent emits data, renderer owns pixels and behavior**.

## Fit with Maxx

Maxx already has most of the plumbing:

| Need | Existing Maxx piece | Fit |
| --- | --- | --- |
| Ordered JSON transport | NDJSON `Channel` in `agent/protocol.ts` | High |
| Agent to UI events | `session.updated`, `tool.start/end`, `turn.*` | High |
| UI to agent requests | `prompt`, `session.*`, `approval.request` response | High |
| Native widgets | Rune + `rune-kit` controls | High |
| Theme/layout | `Kit`, `view.rs` | High |
| Persisted display | `Session.display` and `session.get` | Medium |
| Interactive surface state | not present | New |
| Safe schema/validation | ad hoc tool validation | New |
| A2UI renderer adapter | none exists | New |

There is no Rune A2UI renderer, and full A2UI v1.0 has more surface area than Maxx needs now: catalog negotiation, renderer functions, agent functions, accessibility mapping, and strict spec compliance.

**Verdict:** highly feasible. The right first move is a small, versioned MaxxUI subset that uses A2UI v1.0 envelopes where they fit, then expand toward compatibility if the feature earns it.

## Recommended scope

### MaxxUI v0

Ship a focused subset:

- Inline surfaces in the transcript, with an optional “open in side panel” later.
- A small Maxx-owned catalog.
- One agent tool to create/update/delete a surface.
- Literal values and `@path` bindings. No functions in v0.
- Event actions only. A click sends structured context back to the agent; the agent decides what to do next.
- No arbitrary HTML, CSS, JavaScript, images, video, or audio.
- Destructive work still goes through the existing approval gate.

Defer:

- Full A2UI v1.0 function RPC.
- Multi-catalog surfaces.
- Inline third-party catalogs.
- Charts and Mermaid inside surfaces.
- MCP-provided UI surfaces.
- A2UI certification tests.

### Rough effort

- **MVP:** approximately 2–3 focused weeks for one engineer, including protocol, renderer, tool, safety, and selftests.
- **Full A2UI v1.0 compatibility:** roughly 4–6+ weeks on top, mostly renderer functions, catalog negotiation, accessibility, and conformance work.

These are scope estimates, not commitments.

## What is implemented

- `agent/ui.ts`: catalog, types, structural validation, limits, revision handling, action validation, and display round-trip.
- `agent/tools/ui.ts`: `ui_render`, `ui_update`, and `ui_delete`.
- `agent/main.ts`: `ui.message` recording, `ui.action` routing, action context injection, and session persistence.
- `app/src/agent_ui.rs`: native renderer for the v0 catalog.
- `app/src/state.rs` and `app/src/view.rs`: surface persistence, live refresh, text-field state, and transcript rendering.
- `agent/selftest.ts`: render, update, action, stale-action, persistence, invalid-surface, delete, and unknown-surface transport checks.

## Wire design

Keep the existing NDJSON channel. Carry A2UI envelopes inside it.

Agent to UI:

```json
{"t":"evt","method":"ui.message","params":{"version":"1.0","createSurface":{"surfaceId":"ui-7f3a","catalogId":"maxx://catalogs/maxxui/v1/catalog.json","title":"Verification","components":[{"id":"root","component":"Card","child":"body"},{"id":"body","component":"Column","children":["title","run"]},{"id":"title","component":"Text","text":{"@path":"/title"}},{"id":"run","component":"Button","child":"run_label","action":{"event":{"name":"run_checks","context":{"scope":"all"},"userMessage":"Run the project checks"}}},{"id":"run_label","component":"Text","text":"Run checks"}],"dataModel":{"title":"Verification"}}}}
```

UI to agent:

```json
{"t":"req","method":"ui.action","params":{"version":"1.0","sessionId":"...","action":{"name":"run_checks","surfaceId":"ui-7f3a","sourceComponentId":"run","revision":1,"timestamp":"2026-12-02T10:00:00Z","userMessage":"Run the project checks","context":{"scope":"all"}}}}
```

Why wrap instead of inventing a parallel protocol:

- `Channel` already frames and orders messages.
- `approval.request` proves the UI can answer an agent request.
- The envelope stays close enough to A2UI that a later adapter is realistic.
- Existing session/replay code can treat a surface like another display message.

Rules:

- `surfaceId` is generated by the agent and globally unique.
- Every surface belongs to one session.
- Components are a flat map; exactly one `root` is required.
- Unknown components are rejected; unknown properties are ignored and dangling references are dropped so one bad node does not discard the whole surface.
- Nested trees, flat lists, `type`/`kind` aliases, string gaps, and common tone/variant names are normalized before validation.
- Excessive depth, node count, text, data, or action context still produce a structured validation error the agent can retry.
- Surface revisions increment on every update so stale actions can be rejected.

## State and persistence

Add a first-class surface record rather than stuffing markup into assistant text.

Suggested shape:

```text
UiSurface {
  id, catalog_id, root, components: map<id, component>,
  data: JSON, revision, title, created_at, updated_at
}
```

Attach it to the transcript as a new display message kind, for example:

```text
ChatMessage {
  role: ... | Ui,
  text: fallback / accessible summary,
  ui: Option<UiSurface>
}
```

The agent records `ui.message` events in `Session.display`, so `session.get` replays surfaces exactly as the user last saw them. `updateComponents` and `updateDataModel` are applied to the visible surface in place, so the transcript does not reload or jump to the bottom while a dashboard is open. A UI action is recorded as a user-visible action turn (or a steer entry if a turn is already running) and never re-fires during replay. Tabs panels switch locally and do not send an action unless the item has no panel and the Tabs component declares one.

Components referenced by a Tabs item's `child` render only through the selected tab, even if a model also lists them elsewhere in the tree. The toolbar `UI` button and the `MaxxUI` chip beside the composer open the newest surface in the inspector so it stays available while the transcript scrolls.

`Display` and `Keypad` share the same `value` binding path (`{"@path":"/calc"}`). Digits, operators, backspace, letters, and directions update a local value map and rebuild only the surface; the agent receives nothing until the pad's `Enter`/submit action. Sliders use the same local value map, so dragging is immediate and does not snap back to the old data model.

The renderer keeps a per-session surface map keyed by `surfaceId`; updates mutate the map and bump the revision.

## Renderer plan

Put this in a new module such as `app/src/agent_ui.rs` instead of growing `app/src/view.rs`. It should expose one entry point:

```text
render_surface(surface, &mut State, &Kit) -> El
```

Mapping for v0:

| A2UI component | Rune mapping |
| --- | --- |
| `Card` | `rune_kit::Card` / styled column |
| `Row`, `Column` | existing `row()` / `col()` layout helpers |
| `Divider` | 1 px rule |
| `Text` | native text with wrap/truncate; no HTML |
| `Badge` | existing badge treatment / small pill |
| `Stat` | label, value, optional delta |
| `KeyValue` | two-column compact table |
| `Table` | compact native rows; large bodies capped |
| `Progress` | `rune_kit::Progress` |
| `Callout` | tinted card with info/warn/error tone |
| `Chart` | native `canvas(Shape)` line, area, bar, column, donut/pie, sparkline |
| `Tabs` | choice row; switches to the selected item's `child` panel locally, or sends `ui.action` when no panel exists |
| `Display` | local readout for keypads, sliders, and text fields |
| `Keypad` | local calculator, number, letter, and direction pads; shares a value binding with `Display` |
| `Button` | `rune_kit::Button`; sends `ui.action` |
| `TextField` | `TextInput` / `TextArea` with local edit state |
| `Checkbox` | `rune_kit::Checkbox` |
| `Select` | selectable option chips; sends `ui.action` |
| `Slider` | `rune_kit::Slider`; sends `ui.action` on release |

Rules:

- Resolve `@path` against the surface data model on every rebuild.
- Local input edits update the surface data immediately; server sync happens only on action.
- Use `Kit` colors, radii, typography, and spacing so surfaces feel native.
- Cap nodes, depth, text length, and table rows so one bad response cannot stall the UI.
- No network fetches and no file I/O from the renderer.
- Render a compact fallback card if a surface is invalid.

## Agent plan

Add a small UI tool family:

- `ui_render` — create a surface from `components` + `dataModel`.
- `ui_update` — replace components and/or patch the data model.
- `ui_delete` — remove a surface.

Tool result:

```json
{"ok":true,"surfaceId":"ui-7f3a","revision":1}
```

On validation failure, return a compact, actionable error to the model:

```json
{"ok":false,"errors":[{"path":"/components/2/children/0","message":"Unknown component id: run_label"}]}
```

The system prompt gets a generated catalog summary: component names, required props, supported bindings, action shape, and one small example. The model should use a surface when the result is a comparison, form, status dashboard, or decision; plain prose is still correct for explanations.

Action handling in `agent/main.ts`:

1. Validate the action against the live surface and revision.
2. If the session is running, queue the action as a steer item with structured context.
3. If idle, start a new turn with a visible user line (`action.userMessage` or a generated summary) and inject the structured action context into the model messages.
4. The action context tells the model to call `ui_update` before replying when the surface changes. A reply that only says “range set” without updating the visible surface is a bug.
5. Tabs with `child` panels never reach the agent; they switch locally and instantly.
6. Never let a surface action bypass approval.

## Safety and approval

The surface is data, not a remote control.

- Allowlist components and properties in the catalog; reject everything else.
- Strip or reject HTML, scripts, event attributes, and arbitrary URLs.
- Redact obvious secrets (private-key blocks, common API-key prefixes, bearer tokens) before data reaches a surface or is persisted; the UI never receives env values.
- Limit component count, recursion depth, data size, text size, and action context size.
- Bind actions to `surfaceId + sourceComponentId + revision`; reject stale or spoofed actions.
- A surface action can ask the agent to do something, but the normal tool policy still applies.
- Destructive commands, public binds, and other always-prompt operations remain approval-gated in every mode.
- Local-only actions in v0: `copyText` and user-initiated `openUrl` are acceptable; everything else goes through the agent.
- Do not render external images or media in v0.
- Keep a visible “generated by Maxx” fallback/accessible summary for each surface.

## First scenarios

Best first use cases, in order:

1. **Verification dashboard**: checks, failures, diff summary, and a “Run again” action.
2. **Project overview**: build/test status, open processes, changed files, and quick actions.
3. **Structured question**: a small form when the agent needs a choice or a few values before proceeding.
4. **Data inspection**: query results, schema, CSV/table preview with filters.

These prove the interaction loop without needing charts or arbitrary embedded apps.

## Implementation phases

1. **Schema and types** — done. `maxxui/v1` catalog, TypeScript types, validation and limits.
2. **Transport and persistence** — done. `ui.message`, `ui.action`, `Session.display`, revisions and stale-action checks.
3. **Renderer v0** — done. Native component map, inline transcript rendering, theme integration, fallbacks and size limits.
4. **Agent tool loop** — done. `ui_render`, `ui_update`, `ui_delete`, catalog prompt block, validation errors, actions as turns or steers.
5. **Safety and tests** — done. Selftests cover render, update, action, stale action, persistence, invalid surfaces, delete, and unknown-surface transport. Manual Windows pass is the `ui` scene.
6. **Optional compatibility** — deferred. A2UI functions, catalog negotiation, accessible attributes, and a spec-compatibility suite only if the feature is used.

## Acceptance criteria for MVP

- Maxx can render a dashboard from real tool output.
- A user can click an action and the agent receives structured context.
- Surface data updates without rebuilding the whole transcript.
- Surfaces survive session reload and replay.
- Invalid model output is rejected with a useful error.
- A surface cannot bypass approval or leak secrets.
- The transcript stays responsive with the node/size limits enforced.

## Open decisions

1. Inline only, or allow pinning a surface to the right inspector? Recommendation: inline first, pin later.
2. Full A2UI v1.0 compatibility now, or MaxxUI subset? Recommendation: subset now, compatibility later.
3. First production scenario? Recommendation: verification dashboard.
4. Should MCP servers be allowed to return surfaces in a later phase? Recommendation: yes, but only after the local catalog and action policy are stable.

## Sources

- A2UI overview: <https://a2ui.org/concepts/overview/>
- A2UI v1.0 protocol: <https://a2ui.org/specification/v1.0-a2ui/>
- A2UI actions and functions: <https://a2ui.org/concepts/actions-and-functions/>
- A2UI catalogs: <https://a2ui.org/concepts/catalogs/>
