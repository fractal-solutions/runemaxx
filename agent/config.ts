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
  /** Bun socket idle deadline in ms; reset on every streamed byte. 0 disables it. */
  httpIdleTimeoutMs: number;
  mock: boolean;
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

export function configFromEnv(): AgentConfig {
  const stored = readSettings();
  const providerId = env('QFLOW_PROVIDER') || stored.provider || (env('DEEPSEEK_API_KEY') ? 'deepseek' : 'openai-compatible');
  const preset = providerById(providerId);
  const maxxHome = path.resolve(env('RUNEMAX_HOME').trim() || stored.maxxHome || defaultMaxxHome());
  mkdirSync(maxxHome, { recursive: true });
  const storedCwd = stored.cwd && insideDirectory(maxxHome, stored.cwd) ? path.resolve(stored.cwd) : maxxHome;
  return {
    provider: preset.id,
    model: env('QFLOW_MODEL') || stored.model || preset.defaultModel,
    apiKey: env(preset.apiKeyEnv) || stored.apiKey || env('OPENAI_API_KEY') || env('DEEPSEEK_API_KEY') || '',
    baseUrl: env(preset.baseUrlEnv) || stored.baseUrl || preset.baseUrl || '',
    cwd: env('QFLOW_CWD') ? path.resolve(env('QFLOW_CWD')) : storedCwd,
    maxxHome,
    autoApprove: env('QFLOW_AUTO_APPROVE') === '1' || stored.autoApprove === true,
    maxSteps: Number(env('QFLOW_MAX_STEPS') || stored.maxSteps || 40),
    maxLlmAttempts: positiveInt(env('QFLOW_LLM_ATTEMPTS'), 3),
    httpIdleTimeoutMs: nonNegativeInt(env('QFLOW_HTTP_IDLE_TIMEOUT_MS'), 1_800_000),
    mock: env('QFLOW_MOCK') === '1',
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

export function publicConfig(config: AgentConfig) {
  return {
    provider: config.provider,
    model: config.model,
    cwd: config.cwd,
    maxxHome: config.maxxHome,
    hasKey: Boolean(config.apiKey) || config.provider === 'ollama',
    autoApprove: config.autoApprove,
    maxSteps: config.maxSteps,
    maxLlmAttempts: config.maxLlmAttempts,
    httpIdleTimeoutMs: config.httpIdleTimeoutMs,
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
