/**
 * runemaxx coding-agent stdio server, built on qflow. Speaks the NDJSON protocol in protocol.ts.
 * Launch from the Rune app with: bun run agent/main.ts
 */
import { AsyncFlow } from '@fractal-solutions/qflow';
import { PROVIDERS, providerById, configFromEnv, publicConfig, type AgentConfig } from './config';
import { Channel, errorMessage } from './protocol';
import { createToolRegistry, type ApprovalResponse } from './tools';
import { CodingAgentNode, createLLM } from './agent';

const channel = new Channel(line => process.stdout.write(`${line}\n`));
let config: AgentConfig = configFromEnv();
const autoAllowed = new Set<string>();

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
};

interface Session {
  id: string;
  title: string;
  updatedAt: number;
  llmMessages: any[];
  display: DisplayMessage[];
  running: boolean;
  controller?: AbortController;
}

const sessions = new Map<string, Session>();
const registry = createToolRegistry(
  {
    config: () => config,
    notify: (method, params) => channel.event(method, params),
    requestApproval: async request => {
      const response = await channel.request<ApprovalResponse>('approval.request', request as any);
      return response ?? { approved: false, always: false };
    },
  },
  autoAllowed,
);

function systemPrompt(): string {
  return [
    'You are runemaxx, a coding agent embedded in a native Rune desktop app. Your agentic framework is qflow.',
    `Workspace root: ${config.cwd}. All paths must be relative to it.`,
    'Use tools to inspect the codebase before answering. Prefer read_file, list_dir and search over guessing.',
    'For code changes use edit_file (exact replacement) or write_file; the user approves each side effect.',
    'Use shell for builds/tests/git commands. Be concise and report what changed and how you verified it.',
    'When the task is complete, answer with a short summary; do not call a tool in your final message.',
  ].join('\n');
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
  } else if (method === 'tool.start') {
    session.display.push({
      id: String(params.id),
      role: 'tool',
      text: '',
      name: String(params.name),
      args: params.args ?? {},
    });
  } else if (method === 'tool.end') {
    const message = session.display.find(m => m.id === params.id && m.role === 'tool');
    if (message) {
      message.result = params.result ?? null;
      message.diff = params.diff ?? null;
      message.error = params.error ? String(params.error) : undefined;
    }
  }
  if (session.display.length > 400) session.display.splice(0, session.display.length - 400);
}

channel
  .on('initialize', () => ({
    version: '1.0.0',
    qflow: '2.0.0',
    providers: PROVIDERS.map(p => ({
      id: p.id,
      label: p.label,
      defaultModel: p.defaultModel,
      models: p.models,
      needsKey: p.needsKey,
    })),
    config: publicConfig(config),
    tools: registry.definitions().map(tool => ({
      name: tool.name,
      description: tool.description,
      sideEffect: tool.sideEffect,
      parameters: tool.parameters,
    })),
  }))
  .on('config.set', params => {
    const next = { ...config };
    if (typeof params.provider === 'string') next.provider = params.provider;
    if (typeof params.model === 'string') next.model = params.model;
    if (typeof params.apiKey === 'string') next.apiKey = params.apiKey;
    if (typeof params.baseUrl === 'string') next.baseUrl = params.baseUrl;
    if (typeof params.cwd === 'string') next.cwd = params.cwd;
    if (typeof params.autoApprove === 'boolean') next.autoApprove = params.autoApprove;
    if (typeof params.maxSteps === 'number') next.maxSteps = params.maxSteps;
    if (!next.model || next.model === config.model && params.provider && params.provider !== config.provider) {
      next.model = providerById(next.provider).defaultModel;
    }
    config = next;
    channel.event('config.changed', publicConfig(config));
    return publicConfig(config);
  })
  .on('session.new', () => {
    const session = newSession();
    channel.event('session.added', sessionMeta(session));
    return sessionMeta(session);
  })
  .on('session.list', () => [...sessions.values()].sort((a, b) => b.updatedAt - a.updatedAt).map(sessionMeta))
  .on('session.get', params => {
    const session = getSession(String(params.id ?? ''));
    return { ...sessionMeta(session), messages: session.display };
  })
  .on('session.delete', params => {
    const id = String(params.id ?? '');
    const session = sessions.get(id);
    if (session?.running) session.controller?.abort(new Error('Session deleted'));
    sessions.delete(id);
    return { ok: true };
  })
  .on('cancel', params => {
    const session = sessions.get(String(params.id ?? ''));
    session?.controller?.abort(new Error('Cancelled by user'));
    return { ok: true };
  })
  .on('prompt', async params => {
    const session = getSession(String(params.sessionId ?? ''));
    if (session.running) throw new Error('This session is already running. Stop it first.');
    const text = String(params.text ?? '').trim();
    if (!text) throw new Error('Empty prompt.');

    if (session.title === 'New session') {
      session.title = text.length > 48 ? `${text.slice(0, 48)}…` : text;
    }
    session.updatedAt = Date.now();
    session.display.push({ id: crypto.randomUUID(), role: 'user', text });
    session.llmMessages.push({ role: 'user', content: text });
    channel.event('session.updated', sessionMeta(session));

    const emit = (method: string, eventParams: Record<string, unknown>) => {
      channel.event(method, eventParams);
      record(session, method, eventParams);
    };
    const llm = createLLM(config);
    const node = new CodingAgentNode({ channel, llm, session, registry, config: () => config, emit });
    session.controller = node.controller;
    session.running = true;
    channel.event('turn.start', { sessionId: session.id });

    void (async () => {
      try {
        const answer = await new AsyncFlow(node).runAsync({});
        emit('turn.end', { sessionId: session.id, ok: true, text: answer ?? '' });
      } catch (error) {
        const message = errorMessage(error);
        emit('turn.end', { sessionId: session.id, ok: false, error: message });
        session.display.push({ id: crypto.randomUUID(), role: 'assistant', text: `Error: ${message}` });
      } finally {
        session.running = false;
        session.controller = undefined;
        channel.event('session.updated', sessionMeta(session));
      }
    })();

    return { accepted: true, sessionId: session.id };
  })
  .on('shutdown', () => {
    channel.event('agent.stopped', {});
    setTimeout(() => process.exit(0), 20);
    return { ok: true };
  });

// Keep stderr for diagnostics; stdout is reserved for the protocol.
process.stderr.write(`[runemaxx] ready (provider=${config.provider}, cwd=${config.cwd})\n`);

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
