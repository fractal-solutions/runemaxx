/**
 * A qflow AsyncNode that drives a native-tool-call agent loop.
 *
 * qflow supplies the flow orchestration, LLM adapters/events, tool contracts
 * and capability grants. Native tool calls (instead of AgentEngine's JSON-in-
 * a-prompt protocol) keep assistant text streamable and work across
 * OpenAI-compatible, DeepSeek and Anthropic providers.
 */
import { AsyncNode } from '@fractal-solutions/qflow';
import { AnthropicAdapter, LLMNode, registerLLMAdapter } from '@fractal-solutions/qflow/llm';
import type { ToolRegistry } from '@fractal-solutions/qflow/tool-spec';
import type { Channel } from './protocol';
import type { AgentConfig } from './config';
import { llmOptions, resolveToolTimeout } from './config';
import { errorKind, errorMessage, isRetryableTurnError } from './protocol';

export interface SessionLike {
  id: string;
  llmMessages: any[];
  steerQueue?: string[];
}

export interface AgentDeps {
  channel: Channel;
  llm: LLMNode;
  session: SessionLike;
  registry: ToolRegistry;
  config: () => AgentConfig;
  emit: (method: string, params: Record<string, unknown>) => void;
}

/** Offline adapter so the whole UI/protocol can be exercised without a key. */
class MockAdapter {
  id = 'mock';
  capabilities = { streaming: true, toolCalls: true, structuredOutput: true, reasoning: false, tokenUsage: true, cost: false };

  async complete(request: any) {
    const messages = request.messages ?? [];
    const last = messages[messages.length - 1];
    const hasToolResult = last?.role === 'tool';
    const userText = String([...messages].reverse().find((m: any) => m.role === 'user')?.content ?? '');
    if (hasToolResult) {
      return {
        text: 'Done. I inspected the workspace; the agent bridge and its tool loop are wired correctly.',
        toolCalls: [],
        usage: { prompt_tokens: 120, completion_tokens: 40 },
      };
    }
    if (/dangerous|rm\s+-rf/i.test(userText)) {
      return {
        text: 'I’ll try a cleanup command to verify the dangerous-command gate.',
        toolCalls: [{
          id: 'mock-dangerous',
          type: 'function',
          function: {
            name: 'repo_shell',
            arguments: JSON.stringify({ command: 'rm -rf .selftest-unsafe' }),
          },
        }],
        usage: { prompt_tokens: 95, completion_tokens: 25 },
      };
    }
    if (/write|edit/i.test(userText)) {
      return {
        text: 'I’ll write a small note to verify the approval gate.',
        toolCalls: [{
          id: 'mock-write',
          type: 'function',
          function: {
            name: 'repo_write_file',
            arguments: JSON.stringify({ path: '.selftest-tmp.txt', content: 'qflow selftest\n' }),
          },
        }],
        usage: { prompt_tokens: 90, completion_tokens: 25 },
      };
    }
    if (/dashboard|surface|ui_render/i.test(userText)) {
      return {
        text: 'I’ll render a small verification surface.',
        toolCalls: [{
          id: 'mock-ui',
          type: 'function',
          function: {
            name: 'ui_render',
            arguments: JSON.stringify({
              title: 'Verification',
              components: [
                { id: 'root', component: 'Card', child: 'body' },
                { id: 'body', component: 'Column', children: ['title', 'chart', 'tabs', 'run'] },
                { id: 'title', component: 'Text', text: { '@path': '/title' } },
                { id: 'chart', component: 'Chart', chartType: 'area', title: 'Checks over time', labels: ['Mon', 'Tue', 'Wed'], values: [12, 19, 15], height: 150 },
                { id: 'tabs', component: 'Tabs', items: [{ label: '7d', value: '7d' }, { label: '30d', value: '30d' }], value: '7d', action: { event: { name: 'set_range' } } },
                { id: 'run', component: 'Button', child: 'run_label', action: { event: { name: 'run_checks', context: { scope: 'all' }, userMessage: 'Run checks' } } },
                { id: 'run_label', component: 'Text', text: 'Run checks' },
              ],
              dataModel: { title: 'Verification' },
            }),
          },
        }],
        usage: { prompt_tokens: 95, completion_tokens: 25 },
      };
    }
    return {
      text: 'I’ll inspect the workspace first.',
      toolCalls: [{
        id: 'mock-call-1',
        type: 'function',
        function: { name: 'repo_read_file', arguments: JSON.stringify({ path: 'package.json' }) },
      }],
      usage: { prompt_tokens: 80, completion_tokens: 20 },
    };
  }

  async stream(request: any, context: any = {}) {
    const result = await this.complete(request);
    const parts = result.text.match(/[\s\S]{1,7}/g) ?? [];
    let accumulated = '';
    for (let index = 0; index < parts.length; index += 1) {
      accumulated += parts[index];
      context.onDelta?.({ delta: parts[index], text: accumulated, index, raw: null });
    }
    return result;
  }
}

let mockRegistered = false;
export function ensureMockAdapter(): void {
  if (mockRegistered) return;
  registerLLMAdapter('mock', new MockAdapter());
  mockRegistered = true;
}

/**
 * qflow's Anthropic adapter forwards OpenAI-format messages unchanged. Anthropic
 * requires tool calls and tool results as content blocks, so translate them at
 * the provider boundary. The stored session history stays in OpenAI format.
 */
export function anthropicMessages(messages: any[]): any[] {
  const out: any[] = [];
  const merge = (role: 'user' | 'assistant', content: any) => {
    const blocks = Array.isArray(content) ? content : [{ type: 'text', text: String(content ?? '') }];
    const last = out[out.length - 1];
    if (last?.role === role) {
      const previous = Array.isArray(last.content) ? last.content : [{ type: 'text', text: String(last.content ?? '') }];
      last.content = [...previous, ...blocks];
      return;
    }
    out.push({ role, content: blocks });
  };
  for (const message of messages ?? []) {
    if (!message || typeof message !== 'object') continue;
    if (message.role === 'system') {
      out.push({ role: 'system', content: String(message.content ?? '') });
      continue;
    }
    if (message.role === 'tool') {
      const id = String(message.tool_call_id ?? message.toolCallId ?? '');
      const result = typeof message.content === 'string' ? message.content : JSON.stringify(message.content ?? '');
      merge('user', [{ type: 'tool_result', tool_use_id: id, content: result }]);
      continue;
    }
    if (message.role === 'assistant') {
      const blocks: any[] = [];
      if (typeof message.content === 'string' && message.content) blocks.push({ type: 'text', text: message.content });
      for (const call of message.tool_calls ?? []) {
        const id = String(call.id ?? '');
        const name = call.function?.name ?? call.name ?? '';
        if (!id || !name) continue;
        const raw = call.function?.arguments;
        let input: any = {};
        try {
          input = typeof raw === 'string' ? JSON.parse(raw || '{}') : raw ?? {};
        } catch {
          input = {};
        }
        blocks.push({ type: 'tool_use', id, name, input });
      }
      if (blocks.length) merge('assistant', blocks);
      continue;
    }
    merge('user', typeof message.content === 'string' ? message.content : message.content ?? '');
  }
  return out;
}

class MaxxAnthropicAdapter extends AnthropicAdapter {
  buildPayload(request: any) {
    const messages = Array.isArray(request.messages)
      ? request.messages
      : [{ role: 'user', content: String(request.prompt ?? '') }];
    return super.buildPayload({ ...request, messages: anthropicMessages(messages) });
  }
}

// Replace qflow's default Anthropic adapter with the message-compatible one.
registerLLMAdapter('anthropic', MaxxAnthropicAdapter);

export function createLLM(config: AgentConfig): LLMNode {
  if (config.mock) ensureMockAdapter();
  return new LLMNode({
    ...llmOptions(config),
    ...(config.mock ? { provider: 'mock' } : {}),
  });
}

const backoff = (ms: number): Promise<void> => new Promise(resolve => setTimeout(resolve, ms));

export const NEXUS_MCP_EQUIVALENTS: Record<string, string[]> = {
  'builtin-context7': ['web_search'],
  'builtin-serena': ['repo_grep', 'repo_read_file', 'repo_read_many', 'repo_glob'],
  'builtin-rea': ['repo_grep', 'repo_read_file', 'repo_read_many'],
  'builtin-excel': ['spreadsheet'],
};

const safeMcpName = (value: string): string => value.replace(/[^A-Za-z0-9_]/g, '_').replace(/^_+|_+$/g, '') || 'tool';

export function nexusActiveServers(registry: ToolRegistry): string[] {
  const active: string[] = [];
  for (const serverId of Object.keys(NEXUS_MCP_EQUIVALENTS)) {
    const prefix = `mcp_${safeMcpName(serverId)}_`;
    if (registry.definitions().some(def => def.name.startsWith(prefix))) active.push(serverId);
  }
  return active;
}

export function nexusSuppressedTools(registry: ToolRegistry, config: AgentConfig): string[] {
  if (!config.preferMcpTools) return [];
  const suppressed = new Set<string>();
  for (const serverId of nexusActiveServers(registry)) {
    for (const tool of NEXUS_MCP_EQUIVALENTS[serverId] ?? []) suppressed.add(tool);
  }
  return [...suppressed];
}

function nexusTools(registry: ToolRegistry, config: AgentConfig): any[] {
  const tools = registry.llmTools();
  if (!config.preferMcpTools) return tools;
  const activeMcpPrefixes = new Set<string>();
  for (const def of registry.definitions()) {
    if (def.name.startsWith('mcp_')) {
      // name format: mcp_<safeServerId>_<safeTool>
      for (const serverId of Object.keys(NEXUS_MCP_EQUIVALENTS)) {
        if (def.name.startsWith(`mcp_${safeMcpName(serverId)}_`)) activeMcpPrefixes.add(serverId);
      }
    }
  }
  if (activeMcpPrefixes.size === 0) return tools;
  const suppressed = new Set<string>();
  for (const serverId of activeMcpPrefixes) {
    for (const tool of NEXUS_MCP_EQUIVALENTS[serverId] ?? []) suppressed.add(tool);
  }
  return tools.filter(tool => !suppressed.has(tool?.function?.name));
}

export class CodingAgentNode extends AsyncNode {
  readonly controller: AbortController;

  constructor(private readonly deps: AgentDeps) {
    super();
    this.controller = new AbortController();
  }

  cancel(): void {
    this.controller.abort(new Error('Cancelled by user'));
  }

  async execAsync(_prepRes: any, _shared: any, observer: any = {}): Promise<string> {
    const { session, registry, config, emit } = this.deps;
    const signal = this.controller.signal;
    let finalText = '';

    for (let step = 0; step < Math.max(1, config().maxSteps); step += 1) {
      const tools = nexusTools(registry, config());
      if (signal.aborted) throw new Error('Cancelled by user');

      while (session.steerQueue?.length) {
        const steerText = session.steerQueue.shift()!;
        session.llmMessages.push({ role: 'user', content: steerText });
        emit('turn.steer', { sessionId: session.id, text: steerText });
      }

      const messageId = crypto.randomUUID();
      emit('assistant.start', { sessionId: session.id, id: messageId });
      this.deps.llm.setParams({
        messages: session.llmMessages,
        tools,
        // Anthropic Messages API requires tool_choice as an object; OpenAI-compatible providers expect a string.
        toolChoice: config().provider === 'anthropic' ? { type: 'auto' } : 'auto',
        signal,
        onDelta: ({ delta }: { delta: string }) => {
          if (delta) emit('assistant.delta', { sessionId: session.id, id: messageId, delta });
        },
        onReasoning: ({ delta }: { delta: string }) => {
          if (delta) emit('assistant.reasoning', { sessionId: session.id, id: messageId, delta });
        },
      });

      const maxAttempts = Math.max(1, config().maxLlmAttempts);
      let result: any;
      for (let attempt = 1; ; attempt += 1) {
        try {
          result = await this.deps.llm.runAsync({}, observer);
          break;
        } catch (error) {
          if (signal.aborted || !isRetryableTurnError(error) || attempt >= maxAttempts) throw error;
          emit('llm.retry', {
            sessionId: session.id,
            id: messageId,
            attempt,
            maxAttempts,
            kind: errorKind(error),
            error: errorMessage(error),
          });
          await backoff(Math.min(1500, 400 * attempt));
        }
      }
      const text: string = result?.text ?? '';
      finalText = text;
      emit('assistant.end', {
        sessionId: session.id,
        id: messageId,
        text,
        reasoning: result?.reasoning ?? '',
        usage: result?.usage ?? null,
      });

      const toolCalls: any[] = result?.toolCalls ?? [];
      const assistantMessage: any = { role: 'assistant', content: text || null };
      if (toolCalls.length) {
        assistantMessage.tool_calls = toolCalls.map(call => ({
          id: call.id ?? crypto.randomUUID(),
          type: 'function',
          function: { name: call.function.name, arguments: call.function.arguments },
        }));
      }
      session.llmMessages.push(assistantMessage);

      if (!toolCalls.length) break;

      for (const call of toolCalls) {
        if (signal.aborted) throw new Error('Cancelled by user');
        const id = call.id ?? crypto.randomUUID();
        const name: string = call.function.name;
        let args: Record<string, unknown> = {};
        try {
          const raw = call.function.arguments;
          args = typeof raw === 'string' ? JSON.parse(raw || '{}') : raw ?? {};
        } catch (error) {
          args = { _invalidArguments: errorMessage(error) };
        }
        emit('tool.start', { sessionId: session.id, id, name, args });

        try {
          const background = name === 'process_start' || name === 'process_restart';
          const timeoutMs = background
            ? 0
            : name.startsWith('mcp_')
              ? config().timeouts.mcpMs
              : resolveToolTimeout(config(), name, args);
          const outcome = await registry.execute(name, { ...args, sessionId: session.id }, {
            signal,
            shared: { sessionId: session.id },
            timeoutMs,
          });
          const resultValue = outcome.result ?? null;
          emit('tool.end', {
            sessionId: session.id,
            id,
            name,
            result: resultValue,
            diff: resultValue?.diff ?? null,
          });
          session.llmMessages.push({
            role: 'tool',
            tool_call_id: id,
            content: JSON.stringify(resultValue ?? {}).slice(0, 20000),
          });
        } catch (error) {
          const message = errorMessage(error);
          emit('tool.end', { sessionId: session.id, id, name, error: message });
          session.llmMessages.push({ role: 'tool', tool_call_id: id, content: `Error: ${message}` });
        }
      }
    }

    return finalText;
  }
}

export { errorMessage };
