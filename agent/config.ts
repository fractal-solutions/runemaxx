/** Provider-neutral configuration. Every provider goes through qflow's LLMNode adapters. */
import { mkdirSync, readFileSync, writeFileSync, promises as fs } from 'node:fs';
import os from 'node:os';
import path from 'node:path';

export interface ProviderPreset {
  id: string;
  label: string;
  /** qflow adapter id (deepseek, openai, openai-compatible, anthropic, ollama, ...). */
  adapter: string;
  defaultModel: string;
  models: string[];
  baseUrl?: string;
  apiKeyEnv?: string;
  baseUrlEnv?: string;
  needsKey: boolean;
}

export const PROVIDERS: ProviderPreset[] = [
  {
    id: 'deepseek',
    label: 'DeepSeek',
    adapter: 'deepseek',
    defaultModel: 'deepseek-chat',
    models: ['deepseek-chat', 'deepseek-reasoner'],
    apiKeyEnv: 'DEEPSEEK_API_KEY',
    needsKey: true,
  },
  {
    id: 'openai-compatible',
    label: 'OpenAI-compatible',
    adapter: 'openai-compatible',
    defaultModel: 'gpt-4o-mini',
    models: ['gpt-4o-mini', 'gpt-4o', 'gpt-4.1-mini'],
    apiKeyEnv: 'OPENAI_API_KEY',
    baseUrlEnv: 'OPENAI_BASE_URL',
    needsKey: false,
  },
  {
    id: 'openai',
    label: 'OpenAI',
    adapter: 'openai',
    defaultModel: 'gpt-4o-mini',
    models: ['gpt-4o-mini', 'gpt-4o', 'gpt-4.1-mini'],
    apiKeyEnv: 'OPENAI_API_KEY',
    needsKey: true,
  },
  {
    id: 'openrouter',
    label: 'OpenRouter',
    adapter: 'openrouter',
    defaultModel: 'openai/gpt-4o-mini',
    models: ['openai/gpt-4o-mini', 'anthropic/claude-3.5-haiku', 'deepseek/deepseek-chat'],
    apiKeyEnv: 'OPENROUTER_API_KEY',
    needsKey: true,
  },
  {
    id: 'anthropic',
    label: 'Anthropic',
    adapter: 'anthropic',
    defaultModel: 'claude-3-5-haiku-latest',
    models: ['claude-3-5-haiku-latest', 'claude-sonnet-4-20250514'],
    apiKeyEnv: 'ANTHROPIC_API_KEY',
    needsKey: true,
  },
  {
    id: 'ollama',
    label: 'Ollama (local)',
    adapter: 'ollama',
    defaultModel: 'qwen2.5-coder',
    models: ['qwen2.5-coder', 'codellama', 'llama3.1'],
    baseUrl: 'http://localhost:11434/api/chat',
    baseUrlEnv: 'OLLAMA_BASE_URL',
    needsKey: false,
  },
];

export function providerById(id: string): ProviderPreset {
  return PROVIDERS.find(p => p.id === id) ?? PROVIDERS[0]!;
}

/** All durations are milliseconds. One-shot tools always have a finite hard limit. */
export interface TimeoutsConfig {
  /** Idle time between streamed LLM bytes. */
  llmIdleMs: number;
  /** Default hard limit for one-shot qflow tool calls. */
  toolDefaultMs: number;
  /** How long a tool may wait for a human approval card. */
  approvalWaitMs: number;
  /** Keyless web search/fetch network deadline. */
  webMs: number;
  /** Chrome DevTools Protocol connect/command deadline. */
  browserMs: number;
  /** MCP initialize/tools-list/tools-call deadline. */
  mcpMs: number;
  /** Best-effort context-title generation deadline. */
  titleMs: number;
  /** Per-tool overrides. Keys may be exact names or prefixes such as `repo_`. */
  tools: Record<string, number>;
}

export const DEFAULT_TIMEOUTS: TimeoutsConfig = {
  llmIdleMs: 1_800_000,
  toolDefaultMs: 120_000,
  approvalWaitMs: 300_000,
  webMs: 30_000,
  browserMs: 60_000,
  mcpMs: 60_000,
  titleMs: 8_000,
  tools: {},
};

export interface WebSearchConfig {
  /** Preferred provider in auto mode: built-in keyless providers are tried first, then configured providers. */
  provider: 'auto' | 'duckduckgo' | 'duckduckgo-lite' | 'duckduckgo-instant' | 'mojeek' | 'wikipedia' | 'searxng' | 'brave';
  /** Optional self-hosted or public SearXNG base URL (keyless JSON API). */
  searxngUrl: string;
  /** Optional Brave Search API key (keyed; used only when configured/selected). */
  braveApiKey: string;
}

export const DEFAULT_WEB_SEARCH: WebSearchConfig = {
  provider: 'auto',
  searxngUrl: '',
  braveApiKey: '',
};

/** A settings-managed MCP server. Secret values are env references, never stored in the UI. */
export interface McpServerConfig {
  id: string;
  name?: string;
  description?: string;
  command: string;
  args: string[];
  cwd: string;
  /** Scope names the server declares. Enforced before every MCP tool call. */
  permissions: string[];
  /** Environment variable name → name of another env var holding the secret. */
  envRefs: Record<string, string>;
  enabled: boolean;
  /** Built-in defaults shipped with Maxx. Disable-able, but not removable from UI. */
  builtin?: boolean;
}

export const MCP_SCOPES = ['repo:read', 'repo:write', 'network', 'shell', 'browser'] as const;

export const DEFAULT_BUILTIN_MCPS: McpServerConfig[] = [
  {
    id: 'builtin-context7',
    name: 'Context7',
    description: 'Up-to-date library docs and code examples. Runs via npx (Node.js required).',
    command: 'npx',
    args: ['-y', '@upstash/context7-mcp'],
    cwd: '',
    permissions: ['network'],
    envRefs: {},
    enabled: false,
    builtin: true,
  },
  {
    id: 'builtin-serena',
    name: 'Serena',
    description: 'Semantic code navigation/editing. Runs via uvx (uv required). Uses current project cwd.',
    command: 'uvx',
    args: ['--from', 'git+https://github.com/oraios/serena', 'serena', 'start-mcp-server', '--context', 'ide-assistant', '--project-from-cwd'],
    cwd: '',
    permissions: ['repo:read', 'repo:write'],
    envRefs: {},
    enabled: false,
    builtin: true,
  },
  {
    id: 'builtin-rea',
    name: 'REA (Reverse Engineer Anything)',
    description: 'Reverse-engineering MCP server (morluto/rea). Runs via npx (Node.js required).',
    command: 'npx',
    args: ['-y', 'rea-agents@latest', 'mcp'],
    cwd: '',
    permissions: ['repo:read', 'network'],
    envRefs: {},
    enabled: false,
    builtin: true,
  },
  {
    id: 'builtin-excel',
    name: 'Excel MCP Server',
    description: 'Excel workbook MCP server (haris-musa). Runs via uvx (uv required).',
    command: 'uvx',
    args: ['excel-mcp-server', 'stdio'],
    cwd: '',
    permissions: ['repo:read', 'repo:write'],
    envRefs: {},
    enabled: false,
    builtin: true,
  },
];

export interface AgentConfig {
  provider: string;
  model: string;
  apiKey: string;
  baseUrl: string;
  /** Active project directory: a child of maxxHome by default. */
  cwd: string;
  /** Parent folder that holds all runemaxx projects. */
  maxxHome: string;
  autoApprove: boolean;
  maxSteps: number;
  /** Whole-turn retries for stalled/connection-failed LLM calls (our loop, not qflow's). */
  maxLlmAttempts: number;
  /** User-editable deadlines, including the streamed LLM idle deadline. */
  timeouts: TimeoutsConfig;
  /** Web search provider configuration. Keyless providers are prioritized in auto mode. */
  web: WebSearchConfig;
  /** External MCP servers whose tools are loaded into the qflow registry. */
  mcpServers: McpServerConfig[];
  /** Nexus mode: prefer active MCP tools when they provide equivalent capability. */
  preferMcpTools: boolean;
  mock: boolean;
  /** Per-provider API keys. Active provider key is mirrored in apiKey. */
  providerApiKeys: Record<string, string>;
}

export interface ProjectInfo {
  name: string;
  path: string;
}

const env = (name?: string): string => (name ? Bun.env[name] ?? '' : '');

/** `~/runemaxx` unless RUNEMAX_HOME is set in .env. */
export function defaultMaxxHome(): string {
  const configured = env('RUNEMAX_HOME').trim();
  if (configured) return path.resolve(configured);
  const home = env('USERPROFILE') || env('HOME') || os.homedir();
  return path.resolve(home, 'runemaxx');
}

interface StoredSettings {
  provider?: string;
  model?: string;
  apiKey?: string;
  baseUrl?: string;
  maxxHome?: string;
  cwd?: string;
  autoApprove?: boolean;
  maxSteps?: number;
  timeouts?: Partial<TimeoutsConfig>;
  web?: Partial<WebSearchConfig>;
  mcpServers?: McpServerConfig[];
  preferMcpTools?: boolean;
  mock?: boolean;
  providerApiKeys?: Record<string, string>;
}

/** Settings live outside the projects folder, so changing that folder cannot lose them. */
function settingsPath(): string {
  const home = env('USERPROFILE') || env('HOME') || os.homedir();
  return path.join(home, '.runemaxx', 'settings.json');
}

function readSettings(): StoredSettings {
  try {
    const parsed = JSON.parse(readFileSync(settingsPath(), 'utf8'));
    return parsed && typeof parsed === 'object' ? parsed as StoredSettings : {};
  } catch {
    return {};
  }
}

export function saveSettings(config: AgentConfig): void {
  const file = settingsPath();
  mkdirSync(path.dirname(file), { recursive: true });
  const stored: StoredSettings = {
    provider: config.provider,
    model: config.model,
    apiKey: config.apiKey,
    baseUrl: config.baseUrl,
    maxxHome: config.maxxHome,
    cwd: config.cwd,
    autoApprove: config.autoApprove,
    maxSteps: config.maxSteps,
    timeouts: config.timeouts,
    web: config.web,
    mcpServers: config.mcpServers,
    preferMcpTools: config.preferMcpTools,
    mock: config.mock,
    providerApiKeys: config.providerApiKeys,
  };
  writeFileSync(file, `${JSON.stringify(stored, null, 2)}\n`, 'utf8');
}

export function insideDirectory(root: string, candidate: string): boolean {
  const rootKey = path.resolve(root).toLowerCase();
  const candidateKey = path.resolve(candidate).toLowerCase();
  return candidateKey === rootKey || candidateKey.startsWith(`${rootKey}${path.sep}`);
}

function positiveInt(value: string, fallback: number): number {
  const parsed = Number(value);
  return Number.isFinite(parsed) && parsed > 0 ? Math.max(1, Math.floor(parsed)) : fallback;
}

function nonNegativeInt(value: string, fallback: number): number {
  if (!value.trim()) return fallback;
  const parsed = Number(value);
  return Number.isFinite(parsed) && parsed >= 0 ? Math.floor(parsed) : fallback;
}

/** Millisecond values are clamped so a bad setting can never hang the agent. */
export function clampMs(value: unknown, fallback: number, min = 1_000, max = 3_600_000): number {
  const parsed = typeof value === 'number' ? value : Number(value);
  if (!Number.isFinite(parsed)) return fallback;
  return Math.min(max, Math.max(min, Math.floor(parsed)));
}

export function normalizeTimeouts(value: unknown, base: TimeoutsConfig = DEFAULT_TIMEOUTS): TimeoutsConfig {
  const input = value && typeof value === 'object' ? value as Record<string, unknown> : {};
  const tools: Record<string, number> = { ...(base.tools ?? {}) };
  const rawTools = input.tools && typeof input.tools === 'object' ? input.tools as Record<string, unknown> : {};
  for (const [name, duration] of Object.entries(rawTools)) {
    const key = name.trim();
    if (!key) continue;
    if (duration === 0 || duration === null) delete tools[key];
    else tools[key] = clampMs(duration, tools[key] ?? base.toolDefaultMs);
  }
  return {
    llmIdleMs: clampMs(input.llmIdleMs ?? base.llmIdleMs, DEFAULT_TIMEOUTS.llmIdleMs, 10_000),
    toolDefaultMs: clampMs(input.toolDefaultMs ?? base.toolDefaultMs, DEFAULT_TIMEOUTS.toolDefaultMs),
    approvalWaitMs: clampMs(input.approvalWaitMs ?? base.approvalWaitMs, DEFAULT_TIMEOUTS.approvalWaitMs, 5_000),
    webMs: clampMs(input.webMs ?? base.webMs, DEFAULT_TIMEOUTS.webMs),
    browserMs: clampMs(input.browserMs ?? base.browserMs, DEFAULT_TIMEOUTS.browserMs),
    mcpMs: clampMs(input.mcpMs ?? base.mcpMs, DEFAULT_TIMEOUTS.mcpMs),
    titleMs: clampMs(input.titleMs ?? base.titleMs, DEFAULT_TIMEOUTS.titleMs, 1_000, 60_000),
    tools,
  };
}

const WEB_PROVIDERS = new Set<WebSearchConfig['provider']>(['auto', 'duckduckgo', 'duckduckgo-lite', 'duckduckgo-instant', 'mojeek', 'wikipedia', 'searxng', 'brave']);
export function normalizeWebSearch(value: unknown, base: WebSearchConfig = DEFAULT_WEB_SEARCH): WebSearchConfig {
  const input = value && typeof value === 'object' ? value as Record<string, unknown> : {};
  const provider = String(input.provider ?? base.provider) as WebSearchConfig['provider'];
  return {
    provider: WEB_PROVIDERS.has(provider) ? provider : base.provider,
    searxngUrl: String(input.searxngUrl ?? base.searxngUrl ?? '').trim(),
    braveApiKey: String(input.braveApiKey ?? base.braveApiKey ?? '').trim(),
  };
}

export function normalizeMcpServers(value: unknown): McpServerConfig[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const servers: McpServerConfig[] = [];
  for (const item of value) {
    if (!item || typeof item !== 'object') continue;
    const raw = item as Record<string, unknown>;
    const id = String(raw.id ?? '').trim().replace(/[^a-zA-Z0-9_-]/g, '-');
    const command = String(raw.command ?? '').trim();
    if (!id || !command || seen.has(id.toLowerCase())) continue;
    seen.add(id.toLowerCase());
    const args = Array.isArray(raw.args) ? raw.args.map(arg => String(arg)) : [];
    const permissions = (Array.isArray(raw.permissions) ? raw.permissions.map(permission => String(permission)) : [])
      .filter(permission => (MCP_SCOPES as readonly string[]).includes(permission));
    const envRefs: Record<string, string> = {};
    if (raw.envRefs && typeof raw.envRefs === 'object') {
      for (const [key, secret] of Object.entries(raw.envRefs as Record<string, unknown>)) {
        const cleanKey = key.trim();
        if (cleanKey) envRefs[cleanKey] = String(secret ?? '').trim();
      }
    }
    servers.push({
      id,
      name: String(raw.name ?? '').trim() || undefined,
      description: String(raw.description ?? '').trim() || undefined,
      command,
      args,
      cwd: String(raw.cwd ?? '').trim(),
      permissions: [...new Set(permissions)],
      envRefs,
      enabled: raw.enabled !== false,
      builtin: raw.builtin === true,
    });
  }
  return servers;
}

const REMOVED_BUILTIN_MCP_IDS = new Set(['builtin-pdf']);

export function mergeBuiltinMcpServers(servers: McpServerConfig[]): McpServerConfig[] {
  const byId = new Map(servers.map(s => [s.id.toLowerCase(), s]));
  const merged: McpServerConfig[] = [];
  for (const builtin of DEFAULT_BUILTIN_MCPS) {
    const existing = byId.get(builtin.id.toLowerCase());
    if (existing) {
      merged.push({
        ...builtin,
        id: builtin.id,
        builtin: true,
        // Preserve user state, but refresh shipped defaults so updates/fixes apply.
        enabled: existing.enabled,
        envRefs: existing.envRefs ?? {},
        cwd: existing.cwd || builtin.cwd,
      });
      byId.delete(builtin.id.toLowerCase());
    } else {
      merged.push({ ...builtin });
    }
  }
  for (const server of byId.values()) {
    if (REMOVED_BUILTIN_MCP_IDS.has(server.id.toLowerCase())) continue;
    merged.push({ ...server, builtin: server.builtin === true });
  }
  return merged;
}

/** Sanitized for the UI: names only, never secret values or resolved env contents. */
export function publicMcpServers(config: AgentConfig) {
  return config.mcpServers.map(server => ({
    id: server.id,
    name: server.name ?? server.id,
    description: server.description ?? '',
    command: server.command,
    args: server.args,
    cwd: server.cwd,
    permissions: server.permissions,
    envRefKeys: Object.keys(server.envRefs),
    enabled: server.enabled,
    builtin: server.builtin === true,
  }));
}

/** Longest matching override wins; an explicit model argument wins over both. */
export function resolveToolTimeout(config: AgentConfig, tool: string, args: Record<string, unknown> = {}): number {
  if (args.timeoutMs !== undefined) return clampMs(args.timeoutMs, config.timeouts.toolDefaultMs);
  let match = '';
  for (const key of Object.keys(config.timeouts.tools)) {
    if ((tool === key || tool.startsWith(`${key}_`)) && key.length > match.length) match = key;
  }
  return match ? config.timeouts.tools[match]! : config.timeouts.toolDefaultMs;
}

export function configFromEnv(): AgentConfig {
  const stored = readSettings();
  const providerId = env('QFLOW_PROVIDER') || stored.provider || (env('DEEPSEEK_API_KEY') ? 'deepseek' : 'openai-compatible');
  const preset = providerById(providerId);
  const maxxHome = path.resolve(env('RUNEMAX_HOME').trim() || stored.maxxHome || defaultMaxxHome());
  mkdirSync(maxxHome, { recursive: true });
  const storedCwd = stored.cwd && insideDirectory(maxxHome, stored.cwd) ? path.resolve(stored.cwd) : maxxHome;
  const providerApiKeys: Record<string, string> = { ...(stored.providerApiKeys ?? {}) };
  if (stored.apiKey && stored.provider && !providerApiKeys[stored.provider]) {
    providerApiKeys[stored.provider] = stored.apiKey;
  }
  for (const p of PROVIDERS) {
    const fromEnv = p.apiKeyEnv ? env(p.apiKeyEnv) : '';
    if (fromEnv) providerApiKeys[p.id] = providerApiKeys[p.id] || fromEnv;
  }
  const activeProvider = preset.id;
  const apiKey = env(preset.apiKeyEnv) || providerApiKeys[activeProvider] || stored.apiKey || env('OPENAI_API_KEY') || env('DEEPSEEK_API_KEY') || '';
  if (apiKey) providerApiKeys[activeProvider] = apiKey;
  return {
    provider: activeProvider,
    model: env('QFLOW_MODEL') || stored.model || preset.defaultModel,
    apiKey,
    baseUrl: env(preset.baseUrlEnv) || stored.baseUrl || preset.baseUrl || '',
    cwd: env('QFLOW_CWD') ? path.resolve(env('QFLOW_CWD')) : storedCwd,
    maxxHome,
    autoApprove: env('QFLOW_AUTO_APPROVE') === '1' || stored.autoApprove === true,
    maxSteps: Number(env('QFLOW_MAX_STEPS') || stored.maxSteps || 40),
    maxLlmAttempts: positiveInt(env('QFLOW_LLM_ATTEMPTS'), 3),
    timeouts: normalizeTimeouts({
      ...stored.timeouts,
      ...(env('QFLOW_HTTP_IDLE_TIMEOUT_MS') ? { llmIdleMs: nonNegativeInt(env('QFLOW_HTTP_IDLE_TIMEOUT_MS'), DEFAULT_TIMEOUTS.llmIdleMs) } : {}),
      ...(env('QFLOW_TOOL_TIMEOUT_MS') ? { toolDefaultMs: nonNegativeInt(env('QFLOW_TOOL_TIMEOUT_MS'), DEFAULT_TIMEOUTS.toolDefaultMs) } : {}),
    }),
    web: normalizeWebSearch({
      ...stored.web,
      ...(env('RUNEMAX_SEARXNG_URL') || env('SEARXNG_URL') ? { searxngUrl: env('RUNEMAX_SEARXNG_URL') || env('SEARXNG_URL') } : {}),
      ...(env('BRAVE_SEARCH_API_KEY') ? { braveApiKey: env('BRAVE_SEARCH_API_KEY') } : {}),
    }),
    mcpServers: mergeBuiltinMcpServers(normalizeMcpServers(stored.mcpServers)),
    preferMcpTools: stored.preferMcpTools === true,
    mock: typeof stored.mock === 'boolean' ? stored.mock : env('QFLOW_MOCK') === '1',
    providerApiKeys,
  };
}

/** qflow LLMNode options for the active provider. */
export function llmOptions(config: AgentConfig): Record<string, unknown> {
  const preset = providerById(config.provider);
  return {
    provider: preset.adapter,
    model: config.model,
    apiKey: config.apiKey || undefined,
    ...(config.baseUrl ? { baseUrl: config.baseUrl } : {}),
    stream: true,
    // Retries live in CodingAgentNode so each attempt can reset streamed text in the UI.
    maxRetries: 1,
  };
}

const MODEL_BASE_URLS: Record<string, string> = {
  openai: 'https://api.openai.com/v1',
  'openai-compatible': 'https://api.openai.com/v1',
  deepseek: 'https://api.deepseek.com',
  openrouter: 'https://openrouter.ai/api/v1',
  ollama: 'http://localhost:11434',
};

/** Ask the configured provider for its current model catalog. */
export async function listProviderModels(config: AgentConfig): Promise<string[]> {
  if (config.provider === 'anthropic') {
    const response = await fetch('https://api.anthropic.com/v1/models?limit=100', {
      headers: { 'x-api-key': config.apiKey, 'anthropic-version': '2023-06-01' },
    });
    if (!response.ok) throw new Error(`Anthropic models request failed (${response.status})`);
    const data: any = await response.json();
    return (data.data ?? []).map((model: any) => String(model.id)).filter(Boolean);
  }

  const base = (config.baseUrl || MODEL_BASE_URLS[config.provider] || '').replace(/\/+$/, '');
  if (!base) throw new Error(`No models endpoint known for provider ${config.provider}.`);
  const headers: Record<string, string> = {};
  if (config.apiKey) headers.Authorization = `Bearer ${config.apiKey}`;

  if (config.provider === 'ollama') {
    const root = base.replace(/\/api\/chat$/, '');
    const response = await fetch(`${root}/api/tags`, { headers });
    if (!response.ok) throw new Error(`Ollama models request failed (${response.status})`);
    const data: any = await response.json();
    return (data.models ?? []).map((model: any) => String(model.name)).filter(Boolean);
  }

  const root = base.replace(/\/chat\/completions$/, '');
  const response = await fetch(`${root}/models`, { headers });
  if (!response.ok) throw new Error(`Models request failed (${response.status})`);
  const data: any = await response.json();
  return (data.data ?? data.models ?? [])
    .map((model: any) => String(model.id ?? model.name ?? '')).filter(Boolean);
}

export function publicConfig(config: AgentConfig) {
  const providerHasKey: Record<string, boolean> = {};
  for (const p of PROVIDERS) {
    providerHasKey[p.id] = Boolean(config.providerApiKeys[p.id]) || !p.needsKey;
  }
  return {
    provider: config.provider,
    model: config.model,
    cwd: config.cwd,
    maxxHome: config.maxxHome,
    hasKey: Boolean(config.apiKey) || config.provider === 'ollama',
    providerHasKey,
    autoApprove: config.autoApprove,
    maxSteps: config.maxSteps,
    maxLlmAttempts: config.maxLlmAttempts,
    timeouts: config.timeouts,
    httpIdleTimeoutMs: config.timeouts.llmIdleMs,
    web: {
      provider: config.web.provider,
      searxngUrl: config.web.searxngUrl,
      hasBraveApiKey: Boolean(config.web.braveApiKey),
    },
    mcpServers: publicMcpServers(config),
    preferMcpTools: config.preferMcpTools,
    mock: config.mock,
  };
}

/** Direct child folders of runemaxx home. These are the user's projects. */
export async function listProjects(home: string): Promise<ProjectInfo[]> {
  try {
    const entries = await fs.readdir(home, { withFileTypes: true });
    return entries
      .filter(entry => entry.isDirectory() && !entry.name.startsWith('.'))
      .map(entry => ({ name: entry.name, path: path.join(home, entry.name) }))
      .sort((a, b) => a.name.localeCompare(b.name));
  } catch {
    return [];
  }
}

/** Create a project folder under runemaxx home; never accepts separators from the model/UI. */
export async function createProject(home: string, input: string): Promise<ProjectInfo> {
  const clean = input
    .trim()
    .replace(/[^a-zA-Z0-9._ -]/g, '-')
    .replace(/^[-.\s]+|[-.\s]+$/g, '');
  if (!clean || clean === '.' || clean === '..') throw new Error('Enter a project folder name.');
  const target = path.join(home, clean);
  await fs.mkdir(target, { recursive: true });
  return { name: clean, path: target };
}

/** Resolve and create a new MAXX home. Never returns a path outside the chosen folder. */
export function setMaxxHome(input: string): string {
  const clean = input.trim();
  if (!clean) throw new Error('Enter a folder for MAXX projects.');
  const target = path.resolve(clean);
  mkdirSync(target, { recursive: true });
  return target;
}
