/** Provider-neutral model configuration. Every provider goes through qflow's LLMNode adapters. */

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
  return PROVIDERS.find(p => p.id === id) ?? PROVIDERS[0];
}

export interface AgentConfig {
  provider: string;
  model: string;
  apiKey: string;
  baseUrl: string;
  cwd: string;
  autoApprove: boolean;
  maxSteps: number;
  mock: boolean;
}

const env = (name?: string): string => (name ? Bun.env[name] ?? '' : '');

export function configFromEnv(): AgentConfig {
  const providerId = env('QFLOW_PROVIDER') || (env('DEEPSEEK_API_KEY') ? 'deepseek' : 'openai-compatible');
  const preset = providerById(providerId);
  return {
    provider: preset.id,
    model: env('QFLOW_MODEL') || preset.defaultModel,
    apiKey: env(preset.apiKeyEnv) || env('OPENAI_API_KEY') || env('DEEPSEEK_API_KEY') || '',
    baseUrl: env(preset.baseUrlEnv) || preset.baseUrl || '',
    cwd: env('QFLOW_CWD') || process.cwd(),
    autoApprove: env('QFLOW_AUTO_APPROVE') === '1',
    maxSteps: Number(env('QFLOW_MAX_STEPS') || 40),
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
    maxRetries: 1,
  };
}

export function publicConfig(config: AgentConfig) {
  return {
    provider: config.provider,
    model: config.model,
    cwd: config.cwd,
    autoApprove: config.autoApprove,
    maxSteps: config.maxSteps,
    mock: config.mock,
    hasKey: Boolean(config.apiKey) || config.provider === 'ollama',
  };
}
