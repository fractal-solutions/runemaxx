/**
 * runemaxx coding-agent stdio server, built on qflow. Speaks the NDJSON protocol in protocol.ts.
 * Launch from the Rune app with: bun run agent/main.ts
 */
import { promises as fs } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { AsyncFlow } from '@fractal-solutions/qflow';
import { LLMNode } from '@fractal-solutions/qflow/llm';
import {
  PROVIDERS,
  configFromEnv,
  createProject,
  insideDirectory,
  listProjects,
  mergeBuiltinMcpServers,
  normalizeMcpServers,
  normalizeTimeouts,
  normalizeWebSearch,
  providerById,
  listProviderModels,
  llmOptions,
  publicConfig,
  saveSettings,
  setMaxxHome,
  type AgentConfig,
} from './config';
import { installHttpIdleTimeout, setHttpIdleTimeout } from './http';
import { McpManager } from './mcp';
import { ProcessRegistry } from './processes';
import { deleteProject, exportProjectZip, requireProject } from './projects';
import { Channel, errorKind, errorMessage } from './protocol';
import { createToolRegistry, toolContext, type ApprovalMode, type ApprovalResponse, type ToolDeps } from './tools';
import { setBrowserTimeout } from './tools/browser';
import { setWebSearchConfig, setWebTimeout } from './tools/web';
import { cleanGeneratedTitle, contextTitle, sessionTitle, titlePrompt, type SessionTitleContext } from './titles';
import { CodingAgentNode, createLLM, nexusActiveServers, nexusSuppressedTools } from './agent';
import {
  MAXXUI_CATALOG,
  actionContextForModel,
  applyUiMessage,
  parseUiAction,
  parseUiMessage,
  surfacesFromDisplay,
  type UiSurface,
} from './ui';

const channel = new Channel(line => process.stdout.write(`${line}\n`));
let config: AgentConfig = configFromEnv();
installHttpIdleTimeout(config.timeouts.llmIdleMs);
setWebTimeout(config.timeouts.webMs);
setWebSearchConfig(config.web);
setBrowserTimeout(config.timeouts.browserMs);

type DisplayMessage = {
  id: string;
  role: 'user' | 'assistant' | 'tool';
  text: string;
  streaming?: boolean;
  name?: string;
  args?: Record<string, unknown>;
  result?: unknown;
  diff?: { path: string; before: string; after: string } | null;
  error?: string;
  /** A MaxxUI surface rendered beside the transcript text. */
  ui?: UiSurface;
};

interface Session {
  id: string;
  title: string;
  updatedAt: number;
  llmMessages: any[];
  display: DisplayMessage[];
  running: boolean;
  controller?: AbortController;
  approvalMode: ApprovalMode;
  /** Per-session "always allow" keys; never used for destructive shell commands. */
  allowed: Set<string>;
  /** Guards against a late title result overwriting a newer session's title. */
  titleToken: number;
  titlePending: boolean;
  /** User messages queued while the agent is running; drained between agent steps. */
  steerQueue: string[];
  /** Live MaxxUI surfaces, rebuilt from the display transcript on load. */
  surfaces: Map<string, UiSurface>;
}

const sessions = new Map<string, Session>();
/** Enough state to replay a failed turn without adding a second user message. */
interface TurnSnapshot {
  text: string;
  llmStart: number;
  displayStart: number;
  /** Hidden MaxxUI action context to replay with the same visible request. */
  context?: string;
}
const lastTurns = new Map<string, TurnSnapshot>();

function sessionsDirPath(): string {
  return path.join(config.maxxHome, '.sessions');
}

function sessionFilePath(id: string): string {
  const safe = id.replace(/[^a-zA-Z0-9_-]/g, '_');
  return path.join(sessionsDirPath(), `${safe}.json`);
}

async function saveSession(session: Session): Promise<void> {
  try {
    const dir = sessionsDirPath();
    await fs.mkdir(dir, { recursive: true });
    const data = {
      id: session.id,
      title: session.title,
      createdAt: session.createdAt,
      updatedAt: session.updatedAt,
      llmMessages: session.llmMessages,
      display: session.display,
      approvalMode: session.approvalMode,
      allowed: [...session.allowed],
      titleToken: session.titleToken,
      titlePending: session.titlePending,
      steerQueue: session.steerQueue,
    };
    await fs.writeFile(sessionFilePath(session.id), JSON.stringify(data), 'utf8');
  } catch (error) {
    process.stderr.write(`[runemaxx] failed to persist session ${session.id}: ${errorMessage(error)}\n`);
  }
}

async function removeSessionFile(id: string): Promise<void> {
  try { await fs.unlink(sessionFilePath(id)); } catch { /* ignore */ }
}

async function loadSessionsFromDisk(): Promise<void> {
  try {
    const dir = sessionsDirPath();
    await fs.mkdir(dir, { recursive: true });
    const entries = await fs.readdir(dir, { withFileTypes: true });
    for (const entry of entries) {
      if (!entry.isFile() || !entry.name.endsWith('.json')) continue;
      try {
        const raw = await fs.readFile(path.join(dir, entry.name), 'utf8');
        const data = JSON.parse(raw);
        if (!data || typeof data.id !== 'string') continue;
        const display = Array.isArray(data.display) ? data.display : [];
        const session: Session = {
          id: data.id,
          title: typeof data.title === 'string' ? data.title : 'New session',
          createdAt: Number(data.createdAt) || Date.now(),
          updatedAt: Number(data.updatedAt) || Date.now(),
          llmMessages: Array.isArray(data.llmMessages) ? data.llmMessages : [],
          display,
          running: false,
          approvalMode: ['ask', 'auto', 'locked', 'full'].includes(data.approvalMode) ? data.approvalMode : 'ask',
          allowed: new Set(Array.isArray(data.allowed) ? data.allowed.filter((x: unknown) => typeof x === 'string') : []),
          titleToken: Number(data.titleToken) || 0,
          titlePending: Boolean(data.titlePending),
          steerQueue: Array.isArray(data.steerQueue) ? data.steerQueue.filter((x: unknown) => typeof x === 'string') : [],
          surfaces: surfacesFromDisplay(display),
        };
        sessions.set(session.id, session);
      } catch (error) {
        process.stderr.write(`[runemaxx] failed to load session ${entry.name}: ${errorMessage(error)}\n`);
      }
    }
  } catch (error) {
    process.stderr.write(`[runemaxx] failed to load sessions: ${errorMessage(error)}\n`);
  }
}
const notify = (method: string, params: Record<string, unknown>) => channel.event(method, params);
const processes = new ProcessRegistry(notify);

const toolDeps: ToolDeps = {
  config: () => config,
  notify,
  processes,
  policy: sessionId => {
    const session = sessions.get(sessionId);
    return {
      mode: session?.approvalMode ?? (config.autoApprove ? 'auto' : 'ask'),
      allowed: session?.allowed ?? new Set<string>(),
    };
  },
  requestApproval: async request => {
    const approval = { ...request, id: request.id || crypto.randomUUID() };
    try {
      return await channel.request<ApprovalResponse>(
        'approval.request',
        approval as unknown as Record<string, unknown>,
        config.timeouts.approvalWaitMs,
      ) ?? { approved: false, always: false };
    } catch (error) {
      // The UI card is dismissed so it cannot approve a stale gate later.
      channel.event('approval.expired', { id: approval.id, sessionId: approval.sessionId });
      process.stderr.write(`[runemaxx] approval expired: ${errorMessage(error)}\n`);
      throw error;
    }
  },
  uiMessage: (sessionId, message) => {
    const session = sessions.get(sessionId);
    if (!session) throw new Error(`Unknown session: ${sessionId}`);
    channel.event('ui.message', message);
    record(session, 'ui.message', message);
    session.updatedAt = Date.now();
    channel.event('session.updated', sessionMeta(session));
    void saveSession(session);
  },
  uiSurface: (sessionId, surfaceId) => {
    const surface = sessions.get(sessionId)?.surfaces.get(surfaceId);
    return surface ? { surfaceId: surface.surfaceId, title: surface.title, revision: surface.revision } : undefined;
  },
  snapshotSession: sessionId => {
    const session = sessions.get(sessionId);
    return {
      llmMessages: structuredClone(session?.llmMessages ?? []),
      display: structuredClone(session?.display ?? []),
    };
  },
  restoreSession: (sessionId, payload) => {
    const session = sessions.get(sessionId);
    if (!session) throw new Error(`Unknown session: ${sessionId}`);
    session.llmMessages = structuredClone(payload.llmMessages ?? []);
    session.display = structuredClone(payload.display ?? []);
    session.titlePending = false;
    // Replay indices no longer describe this transcript; require a fresh turn before Retry.
    lastTurns.delete(session.id);
    session.updatedAt = Date.now();
    channel.event('session.restored', { sessionId: session.id });
    channel.event('session.updated', sessionMeta(session));
    void saveSession(session);
  },
};

const registry = createToolRegistry(toolDeps);
const toolCtx = toolContext(toolDeps);
const mcp = new McpManager(registry, toolDeps, notify);

function systemPrompt(): string {
  const lines = [
    'You are runemaxx, a coding agent embedded in a native Rune desktop app. Your agentic framework is qflow.',
    `MAXX home: ${config.maxxHome}. Active project: ${config.cwd}. All paths must be relative to the active project.`,
    'Repository tools: use repo_glob / repo_grep / repo_read_file / repo_read_many to inspect before editing. Use repo_patch for several exact edits at once, repo_move to rename, repo_delete to remove. Writes and moves ask according to the session mode; deletion always asks.',
    'Verification: run code_diagnostics or task_run for project scripts, repo_shell or git_log for commands/history, and plan_update to keep a short plan. Use verify_change after edits to check diff, status and project checks.',
    'Web: web_search is keyless and falls back from DuckDuckGo HTML to DDG Lite, Mojeek and Wikipedia. Report which source answered and never invent links. web_fetch retrieves a public page as readable text and asks for approval in Ask mode.',
    'Databases: SQLite only. db_schema lists structure; db_query and db_explain are read-only; db_migrate_status compares migration files; db_execute writes with approval. Always use SQL parameters for values.',
    'Browser/UI testing: browser_open, browser_snapshot, browser_click, browser_type, browser_assert, browser_screenshot, browser_console and browser_network drive a local Chrome/Edge over CDP. Use browser_close when finished.',
    'Long-running commands: use process_start for servers/watchers/tunnels. It returns immediately; then use process_list, process_logs, process_wait, process_stop or process_restart. Never use task_run for a command that does not exit.',
    'MCP: tools prefixed mcp_ come from configured MCP servers. Their declared scopes are enforced; mutating calls ask according to the session approval mode. Public binds (0.0.0.0) always ask.',
    'Interactive UI: use ui_render proactively when the answer is a procedure or checklist, comparison, dashboard, data table, form, calculator, keypad, or multi-step control. Do not wait for the user to ask for a surface. Prefer Chart for numeric trends (line, area, bar, column, donut, sparkline). For filters or ranges, use Tabs where each item has a `child` panel so switching is local and instant; use a Tabs action only when a tab needs fresh server data. Use Display + Keypad for calculators, number pads, letter pads, and direction pads so keystrokes stay local. Surfaces are allowlisted JSON data only: no HTML, CSS, JavaScript, images, or functions. When you render a surface, keep the chat to one short sentence and do not duplicate the surface data in prose.',
    `MaxxUI catalog: ${Object.keys(MAXXUI_CATALOG.components).join(', ')}. Components may be nested; type/kind aliases and common tone/variant names are normalized. Every surface needs one component with id "root". Bind values with {"@path":"/key"}; controls declare {"event":{"name":"action_name","context":{...},"userMessage":"..."}}. When a control changes a surface, call ui_update before replying; never claim a range/filter changed without updating the surface.`,
    'checkpoint saves or restores a named session snapshot; offer it before risky work.',
    'Destructive commands such as rm -rf, git clean -fdx, force push and unscoped SQL deletes always ask, even in Auto mode.',
  ];
  if (config.preferMcpTools) {
    const activeMcpTools = registry.definitions().filter(d => d.name.startsWith('mcp_')).map(d => d.name);
    const activeServers = nexusActiveServers(registry);
    const suppressed = nexusSuppressedTools(registry, config);
    const parts = ['Nexus mode is ACTIVE (MCP-preferred).'];
    if (activeMcpTools.length) {
      parts.push(`Active MCP tools available: ${activeMcpTools.join(', ')}.`);
    } else {
      parts.push('No MCP tools are currently active/connected; built-in tools remain available until equivalent MCP tools connect.');
    }
    if (activeServers.length) parts.push(`Active Nexus MCP servers: ${activeServers.join(', ')}.`);
    if (suppressed.length) parts.push(`Built-in tools replaced by active MCP equivalents in this mode: ${suppressed.join(', ')}. Use the MCP tool versions instead.`);
    parts.push('MCP tools are prefixed mcp_ and come from configured MCP servers. Permission/scope enforcement and session approval mode still apply.');
    lines.push(parts.join(' '));
  }
  lines.push('Be concise: report what changed, what you verified, and any remaining risk. When the task is complete, answer with a short summary and no tool call.');
  return lines.join('\n');
}

function newSession(): Session {
  const id = crypto.randomUUID();
  const session: Session = {
    id,
    title: 'New session',
    updatedAt: Date.now(),
    llmMessages: [{ role: 'system', content: systemPrompt() }],
    display: [],
    running: false,
    approvalMode: config.autoApprove ? 'auto' : 'ask',
    allowed: new Set<string>(),
    titleToken: 0,
    titlePending: false,
    steerQueue: [],
    surfaces: new Map(),
  };
  sessions.set(id, session);
  return session;
}

function getSession(id: string): Session {
  const session = sessions.get(id) ?? (id ? undefined : newSession());
  if (!session) throw new Error(`Unknown session: ${id}`);
  return session;
}

function sessionMeta(session: Session) {
  return {
    id: session.id,
    title: session.title,
    updatedAt: session.updatedAt,
    running: session.running,
    approvalMode: session.approvalMode,
    titlePending: session.titlePending,
    preview: session.display.at(-1)?.text.slice(0, 80) ?? '',
  };
}

function record(session: Session, method: string, params: any): void {
  session.updatedAt = Date.now();
  if (method === 'assistant.start') {
    session.display.push({ id: String(params.id), role: 'assistant', text: '', streaming: true });
  } else if (method === 'assistant.delta') {
    const message = session.display.find(m => m.id === params.id && m.role === 'assistant');
    if (message) message.text += String(params.delta ?? '');
  } else if (method === 'assistant.end') {
    const message = session.display.find(m => m.id === params.id && m.role === 'assistant');
    if (message) {
      message.text = String(params.text ?? message.text);
      message.streaming = false;
    } else {
      session.display.push({ id: String(params.id), role: 'assistant', text: String(params.text ?? '') });
    }
  } else if (method === 'llm.retry') {
    // A failed attempt may have streamed partial text; start the next attempt clean.
    const message = session.display.find(m => m.id === params.id && m.role === 'assistant');
    if (message) {
      message.text = '';
      message.streaming = true;
    }
  } else if (method === 'tool.start') {
    session.display.push({
      id: String(params.id),
      role: 'tool',
      text: '',
      name: String(params.name),
      args: params.args ?? {},
      running: true,
    });
  } else if (method === 'tool.end') {
    const message = session.display.find(m => m.id === params.id && m.role === 'tool');
    if (message) {
      message.result = params.result ?? null;
      message.diff = params.diff ?? null;
      message.error = params.error ? String(params.error) : undefined;
      message.running = false;
    }
  } else if (method === 'ui.message') {
    recordUiMessage(session, params);
  }
  if (session.display.length > 400) {
    session.display.splice(0, session.display.length - 400);
    const visible = new Set(session.display.map(item => item.ui?.surfaceId).filter((id): id is string => Boolean(id)));
    for (const id of [...session.surfaces.keys()]) {
      if (!visible.has(id)) session.surfaces.delete(id);
    }
  }
}

/** Validate a surface message, then keep the transcript and live surface map in sync. */
function recordUiMessage(session: Session, params: unknown): void {
  try {
    const message = parseUiMessage(params);
    const outcome = applyUiMessage(session.surfaces, message);
    if (outcome.deleted) {
      const index = session.display.findIndex(item => item.ui?.surfaceId === outcome.deleted);
      if (index >= 0) session.display.splice(index, 1);
      return;
    }
    const surface = outcome.surface;
    if (!surface) return;
    // The surface header carries the title; keep the transcript row text empty so a
    // generated dashboard is not immediately followed by a duplicate heading.
    const existing = session.display.find(item => item.ui?.surfaceId === surface.surfaceId);
    if (existing) {
      existing.text = '';
      existing.ui = surface;
    } else {
      session.display.push({ id: crypto.randomUUID(), role: 'assistant', text: '', ui: surface });
    }
  } catch (error) {
    process.stderr.write(`[runemaxx] ignored invalid ui.message: ${errorMessage(error)}\n`);
  }
}

async function workspacePayload() {
  return {
    maxxHome: config.maxxHome,
    cwd: config.cwd,
    projects: await listProjects(config.maxxHome),
  };
}

function refreshSystemPrompts() {
  const prompt = systemPrompt();
  for (const session of sessions.values()) {
    if (session.llmMessages[0]?.role === 'system') session.llmMessages[0].content = prompt;
  }
}

async function commitConfig() {
  saveSettings(config);
  setHttpIdleTimeout(config.timeouts.llmIdleMs);
  setWebTimeout(config.timeouts.webMs);
  setWebSearchConfig(config.web);
  setBrowserTimeout(config.timeouts.browserMs);
  await mcp.refresh(config);
  refreshSystemPrompts();
  channel.event('config.changed', publicConfig(config));
  channel.event('workspace.changed', await workspacePayload());
}

/** Replace the fallback title with one based on what actually happened in the turn. */
async function finalizeSessionTitle(session: Session, context: SessionTitleContext, token: number): Promise<void> {
  let proposed = '';
  if (!config.mock) {
    try {
      // One attempt: title generation is a best-effort extra call, not a user turn.
      const llm = new LLMNode({ ...llmOptions(config), stream: false, maxRetries: 1, wait: 0 });
      llm.setParams({
        messages: [
          { role: 'system', content: 'You name coding sessions. Follow the user instructions exactly.' },
          { role: 'user', content: titlePrompt(context) },
        ],
        signal: AbortSignal.timeout(config.timeouts.titleMs),
      });
      const result = await llm.runAsync({}, {});
      proposed = cleanGeneratedTitle(String(result?.text ?? ''));
    } catch (error) {
      process.stderr.write(`[runemaxx] title generation failed, using context fallback: ${errorMessage(error)}\n`);
    }
  }
  if (!proposed) proposed = contextTitle(context);
  if (session.titleToken !== token) return;
  session.title = proposed;
  session.titlePending = false;
  session.updatedAt = Date.now();
  channel.event('session.updated', sessionMeta(session));
  void saveSession(session);
}

/** Start or replay a turn. Replay rewinds the session to before the same user message. */
async function startTurn(session: Session, text: string, replay: boolean, modelContext?: string) {
  if (session.running) throw new Error('This session is already running. Stop it first.');
  const clean = text.trim();
  if (!clean) throw new Error('Empty prompt.');

  const prior = replay ? lastTurns.get(session.id) : undefined;
  if (replay && !prior) throw new Error('No previous turn to retry.');
  if (prior) {
    session.llmMessages.length = prior.llmStart;
    session.display.length = prior.displayStart;
  }

  const shouldRefineTitle = session.title === 'New session' && !replay;
  if (shouldRefineTitle) {
    session.title = sessionTitle(clean);
  }

  const context = modelContext ?? prior?.context;
  const llmStart = session.llmMessages.length;
  const displayStart = session.display.length;
  session.display.push({ id: crypto.randomUUID(), role: 'user', text: clean });
  session.llmMessages.push({ role: 'user', content: context ? `${clean}\n\n${context}` : clean });
  lastTurns.set(session.id, { text: clean, llmStart, displayStart, context });
  session.updatedAt = Date.now();
  session.running = true;

  const emit = (method: string, eventParams: Record<string, unknown>) => {
    channel.event(method, eventParams);
    record(session, method, eventParams);
  };
  const llm = createLLM(config);
  const node = new CodingAgentNode({ channel, llm, session, registry, config: () => config, emit });
  session.controller = node.controller;
  channel.event('session.updated', sessionMeta(session));
  void saveSession(session);
  channel.event('turn.start', { sessionId: session.id, replay });

  void (async () => {
    let answerText = '';
    let turnOk = false;
    try {
      const answer = await new AsyncFlow(node).runAsync({});
      answerText = answer ?? '';
      turnOk = true;
      emit('turn.end', { sessionId: session.id, ok: true, kind: 'ok', text: answerText });
    } catch (error) {
      const kind = errorKind(error);
      const message = errorMessage(error);
      emit('turn.end', {
        sessionId: session.id,
        ok: false,
        error: message,
        kind,
        retryable: kind === 'timeout' || kind === 'connection',
        replayable: lastTurns.has(session.id),
      });
      session.display.push({
        id: crypto.randomUUID(),
        role: 'assistant',
        text: `${kind === 'cancelled' ? 'Stopped' : 'Error'}: ${message}`,
      });
    } finally {
      // Any tool still marked in-flight when the turn stops is no longer running.
      for (const item of session.display) {
        if (item.role === 'tool') item.running = false;
      }
      session.running = false;
      session.controller = undefined;
      channel.event('session.updated', sessionMeta(session));
      void saveSession(session);

      if (turnOk && shouldRefineTitle) {
        const tools = [...new Set(
          session.display
            .slice(displayStart)
            .filter(m => m.role === 'tool' && typeof m.name === 'string' && m.name)
            .map(m => m.name as string),
        )];
        const token = ++session.titleToken;
        session.titlePending = true;
        channel.event('session.updated', sessionMeta(session));
        void saveSession(session);
        void finalizeSessionTitle(session, { prompt: clean, answer: answerText, tools }, token);
      }
    }
  })();

  return { accepted: true, sessionId: session.id, replayed: replay };
}

channel
  .on('initialize', async () => ({
    version: '1.0.0',
    qflow: '2.0.0',
    providers: PROVIDERS.map(p => ({
      id: p.id,
      label: p.label,
      defaultModel: p.defaultModel,
      models: p.models,
      needsKey: p.needsKey,
    })),
    approvalModes: ['ask', 'auto', 'locked', 'full'],
    config: publicConfig(config),
    ...(await workspacePayload()),
    tools: registry.definitions().map(tool => ({
      name: tool.name,
      description: tool.description,
      sideEffect: tool.sideEffect,
      parameters: tool.parameters,
    })),
  }))
  .on('mcp.list', async () => {
    mcp.emitStatuses(config);
    return { servers: mcp.listStatuses(config) };
  })
  .on('models.list', async () => {
    return { models: await listProviderModels(config) };
  })
  .on('config.set', async params => {
    const next = { ...config };
    const providerChanged = typeof params.provider === 'string' && params.provider !== config.provider;

    if (typeof params.maxxHome === 'string') {
      next.maxxHome = setMaxxHome(params.maxxHome);
      next.cwd = next.maxxHome;
    }
    if (typeof params.provider === 'string' && PROVIDERS.some(p => p.id === params.provider)) {
      next.provider = params.provider;
    }
    if (typeof params.model === 'string' && params.model.trim()) next.model = params.model.trim();
    if (typeof params.apiKey === 'string') {
      next.apiKey = params.apiKey;
      next.providerApiKeys = { ...next.providerApiKeys, [next.provider]: params.apiKey };
    }
    if (typeof params.baseUrl === 'string') next.baseUrl = params.baseUrl;
    if (typeof params.mock === 'boolean') next.mock = params.mock;
    // Configuring a real provider/key/model from the UI means the user wants live responses.
    if (params.mock !== true && (typeof params.apiKey === 'string' || typeof params.provider === 'string' || typeof params.model === 'string')) {
      next.mock = false;
    }
    // When switching provider, load that provider's stored key if no explicit key was provided.
    if (providerChanged && typeof params.apiKey !== 'string') {
      next.apiKey = next.providerApiKeys[next.provider] ?? '';
    }
    if (typeof params.cwd === 'string') {
      const target = path.resolve(params.cwd);
      if (!insideDirectory(next.maxxHome, target)) throw new Error('Project must live inside the MAXX folder.');
      await fs.stat(target);
      next.cwd = target;
    }
    if (typeof params.autoApprove === 'boolean') next.autoApprove = params.autoApprove;
    if (typeof params.preferMcpTools === 'boolean') next.preferMcpTools = params.preferMcpTools;
    if (typeof params.maxSteps === 'number') next.maxSteps = Math.min(200, Math.max(1, Math.floor(params.maxSteps)));
    if (params.timeouts && typeof params.timeouts === 'object') {
      next.timeouts = normalizeTimeouts(params.timeouts as Record<string, unknown>, config.timeouts);
    }
    if (params.web && typeof params.web === 'object') {
      next.web = normalizeWebSearch(params.web as Record<string, unknown>, config.web);
    }
    if (Array.isArray(params.mcpServers)) {
      // The UI intentionally never receives secret values. Keep the stored env
      // references for each server id when it sends back the settings list.
      const existing = new Map(config.mcpServers.map(server => [server.id.toLowerCase(), server]));
      next.mcpServers = mergeBuiltinMcpServers(normalizeMcpServers(params.mcpServers).map(server => ({
        ...server,
        // Keep existing secret mappings when UI omits them; accept explicit name mappings (no values exposed).
        envRefs: Object.keys(server.envRefs).length ? server.envRefs : (existing.get(server.id.toLowerCase())?.envRefs ?? {}),
      })));
    }
    if (providerChanged && !(typeof params.model === 'string' && params.model.trim())) {
      next.model = providerById(next.provider).defaultModel;
    }

    config = next;
    await commitConfig();
    return { ...publicConfig(config), ...(await workspacePayload()) };
  })
  .on('workspace.list', async () => workspacePayload())
  .on('workspace.create', async params => {
    const project = await createProject(config.maxxHome, String(params.name ?? ''));
    config.cwd = project.path;
    await commitConfig();
    return { ...project, ...(await workspacePayload()) };
  })
  .on('workspace.export', async params => {
    const project = await requireProject(config.maxxHome, params.path ?? params.name);
    const requested = String(params.outputPath ?? '').trim();
    if (!requested) throw new Error('Choose where to save the ZIP.');
    const output = path.resolve(requested);
    if (output === project.path || insideDirectory(project.path, output)) {
      throw new Error('Choose a destination outside the project being exported.');
    }
    const archive = await exportProjectZip(project);
    await fs.writeFile(output, archive.data);
    return {
      ok: true,
      name: project.name,
      path: output,
      bytes: archive.data.length,
      fileCount: archive.fileCount,
    };
  })
  .on('workspace.delete', async params => {
    if ([...sessions.values()].some(session => session.running)) {
      throw new Error('Stop the active turn before deleting a project.');
    }
    const project = await requireProject(config.maxxHome, params.path ?? params.name);
    await deleteProject(project, params.confirm);
    if (insideDirectory(project.path, config.cwd)) config.cwd = config.maxxHome;
    await commitConfig();
    return {
      ok: true,
      deleted: project.name,
      cwd: config.cwd,
      ...(await workspacePayload()),
    };
  })
  .on('workspace.select', async params => {
    const target = path.resolve(String(params.path ?? ''));
    if (!insideDirectory(config.maxxHome, target)) throw new Error('Project must live inside the MAXX folder.');
    const info = await fs.stat(target);
    if (!info.isDirectory()) throw new Error('That project is not a folder.');
    config.cwd = target;
    await commitConfig();
    return { ...publicConfig(config), ...(await workspacePayload()) };
  })
  .on('process.list', async params => ({
    processes: processes.list(String(params.sessionId ?? '') || undefined),
  }))
  .on('process.logs', async params => processes.logs(String(params.processId ?? ''), Number(params.lines ?? 120)))
  .on('process.start', async params => processes.start({
    command: String(params.command ?? ''),
    cwd: String(params.cwd ?? '.'),
    sessionId: String(params.sessionId ?? ''),
    name: params.name === undefined ? undefined : String(params.name),
    env: params.env && typeof params.env === 'object' ? params.env as Record<string, unknown> : {},
    waitForMs: params.waitForMs === undefined ? undefined : Number(params.waitForMs),
    skipApproval: true,
  }, toolCtx))
  .on('process.stop', async params => processes.stop(String(params.processId ?? '')))
  .on('process.restart', async params => processes.restart(String(params.processId ?? ''), toolCtx, true))
  .on('process.remove', async params => processes.remove(String(params.processId ?? '')))
  .on('session.new', () => {
    const session = newSession();
    channel.event('session.added', sessionMeta(session));
    void saveSession(session);
    return sessionMeta(session);
  })
  .on('session.list', () => [...sessions.values()].sort((a, b) => b.updatedAt - a.updatedAt).map(sessionMeta))
  .on('session.get', params => {
    const session = getSession(String(params.id ?? ''));
    return { ...sessionMeta(session), messages: session.display };
  })
  .on('ui.action', async (params: any) => {
    const requestedId = String(params.sessionId ?? params.action?.sessionId ?? '');
    let session = requestedId ? sessions.get(requestedId) : undefined;
    if (!session) {
      const surfaceId = String(params.action?.surfaceId ?? '');
      session = [...sessions.values()].find(candidate => candidate.surfaces.has(surfaceId));
    }
    if (!session) throw new Error('Unknown UI surface or session.');
    // Validation binds the action to the live surface revision and source component.
    const action = parseUiAction(params, session.surfaces);
    const surface = session.surfaces.get(action.surfaceId);
    if (!surface) throw new Error(`Unknown UI surface: ${action.surfaceId}`);
    const userMessage = action.userMessage?.trim() || `Use ${surface.title}: ${action.name.replace(/[_-]/g, ' ')}`;
    const context = actionContextForModel(action, surface);

    if (session.running) {
      session.llmMessages.push({ role: 'user', content: context });
      session.steerQueue.push(userMessage);
      session.display.push({ id: crypto.randomUUID(), role: 'user', text: userMessage });
      session.updatedAt = Date.now();
      channel.event('turn.steer', { sessionId: session.id, text: userMessage });
      channel.event('session.updated', sessionMeta(session));
      void saveSession(session);
      return { ok: true, queued: true, action: action.name, revision: surface.revision };
    }

    const result = await startTurn(session, userMessage, false, context);
    return { ...result, action: action.name, revision: surface.revision };
  })
  .on('session.setApproval', params => {
    const session = getSession(String(params.sessionId ?? ''));
    // Accept display-cased values from older UI builds too ("Auto", "Locked").
    const mode = String(params.mode ?? '').trim().toLowerCase();
    if (!['ask', 'auto', 'locked', 'full'].includes(mode)) throw new Error(`Unknown approval mode: ${mode}`);
    session.approvalMode = mode as ApprovalMode;
    session.allowed.clear();
    session.updatedAt = Date.now();
    channel.event('session.updated', sessionMeta(session));
    void saveSession(session);
    return sessionMeta(session);
  })
  .on('session.delete', params => {
    const id = String(params.id ?? '');
    const session = sessions.get(id);
    if (session?.running) session.controller?.abort(new Error('Session deleted'));
    sessions.delete(id);
    lastTurns.delete(id);
    void removeSessionFile(id);
    void Promise.all(processes.list(id).map(process => processes.stop(process.id).catch(() => undefined)));
    return { ok: true };
  })
  .on('cancel', params => {
    const session = sessions.get(String(params.id ?? ''));
    session?.controller?.abort(new Error('Cancelled by user'));
    return { ok: true };
  })
  .on('prompt', async params => {
    const session = getSession(String(params.sessionId ?? ''));
    const text = String(params.text ?? '').trim();
    if (!text) throw new Error('Empty prompt.');
    if (session.running) {
      session.steerQueue.push(text);
      session.display.push({ id: crypto.randomUUID(), role: 'user', text });
      session.updatedAt = Date.now();
      channel.event('turn.steer', { sessionId: session.id, text });
      channel.event('session.updated', sessionMeta(session));
    void saveSession(session);
      return { ok: true, steered: true };
    }
    return startTurn(session, text, false);
  })
  .on('session.retry', async params => {
    const session = getSession(String(params.sessionId ?? ''));
    return startTurn(session, lastTurns.get(session.id)?.text ?? '', true);
  })
  .on('shutdown', async () => {
    channel.event('agent.stopped', {});
    mcp.closeAll();
    await processes.closeAll();
    setTimeout(() => process.exit(0), 20);
    return { ok: true };
  });

await loadSessionsFromDisk();

// Tools from configured MCP servers must be in the registry before the UI asks for initialize.
await mcp.refresh(config);

// Keep stderr for diagnostics; stdout is reserved for the protocol.
channel.event('config.changed', publicConfig(config));
mcp.emitStatuses(config);
process.stderr.write(`[runemaxx] ready (provider=${config.provider}, maxxHome=${config.maxxHome}, cwd=${config.cwd})\n`);

const reader = Bun.stdin.stream().getReader();
const decoder = new TextDecoder();
let buffer = '';
try {
  while (true) {
    const { done, value } = await reader.read();
    if (done) break;
    buffer += decoder.decode(value, { stream: true });
    let newline: number;
    while ((newline = buffer.indexOf('\n')) !== -1) {
      const line = buffer.slice(0, newline).trim();
      buffer = buffer.slice(newline + 1);
      if (line) channel.receive(line);
    }
  }
} catch (error) {
  process.stderr.write(`[runemaxx] stdin error: ${errorMessage(error)}\n`);
} finally {
  channel.cancelAll('agent shutting down');
}
