/**
 * Loads tools from settings-managed MCP servers into the same qflow ToolRegistry
 * as Maxx's built-ins. Transport is newline-delimited JSON-RPC 2.0 over stdio,
 * which is what qflow's MCP bridge and most MCP servers speak.
 */
import { ToolSpec, type ToolRegistry } from '@fractal-solutions/qflow/tool-spec';
import type { AgentConfig, McpServerConfig } from './config';
import { isDangerousCommand, resolvePath, type ToolContext, type ToolDeps } from './tool_support';

interface McpTool {
  name: string;
  description?: string;
  inputSchema?: any;
}

interface Pending {
  resolve: (value: any) => void;
  reject: (error: Error) => void;
  timer: ReturnType<typeof setTimeout>;
}

const safeName = (value: string): string => value.replace(/[^A-Za-z0-9_]/g, '_').replace(/^_+|_+$/g, '') || 'tool';

/**
 * The agent injects `sessionId` into every tool call for approval tracking.
 * MCP servers validate their arguments strictly, so never forward harness-only
 * keys unless the server explicitly declares them in its input schema.
 */
export function forwardToolArgs(args: Record<string, unknown>, declared?: Set<string>): Record<string, unknown> {
  const forwarded: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(args)) {
    if (key === 'sessionId' && !declared?.has(key)) continue;
    forwarded[key] = value;
  }
  return forwarded;
}

function mcpToolName(serverId: string, tool: string): string {
  const full = `mcp_${safeName(serverId)}_${safeName(tool)}`;
  return full.length <= 120 ? full : `${full.slice(0, 110)}_${full.slice(-9)}`;
}

class McpConnection {
  private nextId = 1;
  private readonly pending = new Map<number, Pending>();
  private buffer = '';
  private stderr = '';
  private readonly child: any;
  private readonly decoder = new TextDecoder();

  private constructor(
    readonly server: McpServerConfig,
    private readonly cwd: string,
    private readonly env: Record<string, string>,
    private readonly timeoutMs: number,
    private readonly notify: (method: string, params: Record<string, unknown>) => void,
  ) {
    this.child = Bun.spawn([server.command, ...server.args], {
      cwd,
      stdout: 'pipe',
      stderr: 'pipe',
      stdin: 'pipe',
      env,
      windowsHide: true,
    });
    void this.readLoop();
    void this.readErrors();
  }

  static create(
    server: McpServerConfig,
    config: AgentConfig,
    notify: (method: string, params: Record<string, unknown>) => void,
  ): McpConnection {
    const cwd = server.cwd ? resolvePath(config.cwd, server.cwd) : config.cwd;
    const env: Record<string, string> = { ...Bun.env } as Record<string, string>;
    for (const [name, secretRef] of Object.entries(server.envRefs)) {
      if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(name)) continue;
      const value = Bun.env[secretRef] ?? '';
      if (!value) throw new Error(`MCP server ${server.id} needs the ${secretRef} environment variable.`);
      env[name] = value;
    }
    return new McpConnection(server, cwd, env, config.timeouts.mcpMs, notify);
  }

  private async readLoop(): Promise<void> {
    try {
      const reader = this.child.stdout.getReader();
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        this.buffer += this.decoder.decode(value, { stream: true });
        let index: number;
        while ((index = this.buffer.indexOf('\n')) !== -1) {
          const line = this.buffer.slice(0, index).trim();
          this.buffer = this.buffer.slice(index + 1);
          if (!line) continue;
          this.handle(JSON.parse(line));
        }
      }
    } catch {
      // A closed pipe means the server exited; pending calls reject below.
    } finally {
      this.rejectAll(new Error(`MCP server ${this.server.id} closed the connection. ${this.stderr.slice(-400)}`));
    }
  }

  private async readErrors(): Promise<void> {
    try {
      const reader = this.child.stderr.getReader();
      const decoder = new TextDecoder();
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        this.stderr = `${this.stderr}${decoder.decode(value, { stream: true })}`.slice(-4_000);
      }
    } catch { /* stderr closed */ }
  }

  private handle(message: any): void {
    if (message.id === undefined || message.id === null) return;
    const pending = this.pending.get(Number(message.id));
    if (!pending) return;
    this.pending.delete(Number(message.id));
    clearTimeout(pending.timer);
    if (message.error) pending.reject(new Error(message.error.message ?? JSON.stringify(message.error)));
    else pending.resolve(message.result);
  }

  private rejectAll(error: Error): void {
    for (const pending of this.pending.values()) {
      clearTimeout(pending.timer);
      pending.reject(error);
    }
    this.pending.clear();
  }

  send(method: string, params: Record<string, unknown> = {}): Promise<any> {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`MCP ${method} timed out after ${this.timeoutMs}ms on ${this.server.id}.`));
      }, this.timeoutMs);
      this.pending.set(id, { resolve, reject, timer });
      try {
        this.child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`);
      } catch (error) {
        clearTimeout(timer);
        this.pending.delete(id);
        reject(error instanceof Error ? error : new Error(String(error)));
      }
    });
  }

  async initialize(): Promise<void> {
    await this.send('initialize', {
      protocolVersion: '2024-11-05',
      capabilities: {},
      clientInfo: { name: 'runemaxx', version: '0.1.0' },
    });
    this.child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized', params: {} })}\n`);
  }

  async listTools(): Promise<McpTool[]> {
    const result = await this.send('tools/list', {});
    return Array.isArray(result?.tools) ? result.tools : [];
  }

  async callTool(name: string, args: Record<string, unknown>): Promise<any> {
    const result = await this.send('tools/call', { name, arguments: args });
    const content = Array.isArray(result?.content) ? result.content : [];
    const text = content
      .filter((item: any) => item?.type === 'text')
      .map((item: any) => String(item.text ?? ''))
      .join('\n');
    if (result?.isError) throw new Error(text || `MCP tool ${name} failed.`);
    let data: unknown = text;
    try { data = JSON.parse(text); } catch { /* plain text is valid MCP output */ }
    return { content, text, data };
  }

  close(): void {
    this.rejectAll(new Error(`MCP server ${this.server.id} stopped.`));
    try { this.child.stdin.end(); } catch { /* already closed */ }
    try { this.child.kill(); } catch { /* already gone */ }
  }
}

/** One connection per configured server, reused across turns. */
export class McpManager {
  private readonly connections = new Map<string, McpConnection>();
  private readonly registered = new Map<string, string[]>();
  private signature = '';
  private readonly statuses = new Map<string, { ok: boolean; toolCount: number; error?: string; enabled: boolean }>();

  constructor(
    private readonly registry: ToolRegistry,
    private readonly deps: ToolDeps,
    private readonly notify: (method: string, params: Record<string, unknown>) => void,
  ) {}

  listStatuses(config: AgentConfig): Array<{ serverId: string; ok: boolean; toolCount: number; error?: string; enabled: boolean }> {
    return config.mcpServers.map(server => {
      const live = this.statuses.get(server.id);
      if (!server.enabled) return { serverId: server.id, ok: false, toolCount: 0, enabled: false };
      if (live) return { serverId: server.id, ...live, enabled: server.enabled };
      return { serverId: server.id, ok: false, toolCount: 0, enabled: server.enabled, error: 'Not connected yet.' };
    });
  }

  emitStatuses(config: AgentConfig): void {
    for (const status of this.listStatuses(config)) {
      this.notify('mcp.status', { serverId: status.serverId, ok: status.ok, toolCount: status.toolCount, error: status.error, enabled: status.enabled });
    }
  }

  private unregisterServer(serverId: string): void {
    for (const name of this.registered.get(serverId) ?? []) this.registry.unregister(name);
    this.registered.delete(serverId);
    this.connections.get(serverId)?.close();
    this.connections.delete(serverId);
  }

  async refresh(config: AgentConfig): Promise<void> {
    const signature = JSON.stringify({ servers: config.mcpServers, timeout: config.timeouts.mcpMs });
    if (signature === this.signature) {
      this.emitStatuses(config);
      return;
    }
    this.signature = signature;
    for (const serverId of [...this.registered.keys(), ...this.connections.keys()]) {
      if (!config.mcpServers.some(server => server.id === serverId && server.enabled)) this.unregisterServer(serverId);
    }
    for (const server of config.mcpServers) {
      if (!server.enabled) {
        this.unregisterServer(server.id);
        this.statuses.set(server.id, { ok: false, toolCount: 0, enabled: false });
        this.notify('mcp.status', { serverId: server.id, ok: false, toolCount: 0, enabled: false });
        continue;
      }
      this.unregisterServer(server.id);
      try {
        const connection = McpConnection.create(server, config, this.notify);
        await connection.initialize();
        const tools = await connection.listTools();
        this.connections.set(server.id, connection);
        const names: string[] = [];
        for (const tool of tools) {
          if (!tool?.name) continue;
          const name = mcpToolName(server.id, tool.name);
          const sideEffect = /^(?:get|list|read|search|describe|inspect|query|fetch)/i.test(tool.name) ? 'read' : 'write';
          names.push(name);
          const schema = tool.inputSchema && typeof tool.inputSchema === 'object'
            ? tool.inputSchema
            : { type: 'object', properties: {} };
          const declared = new Set<string>(Object.keys(schema.properties ?? {}));
          this.registry.register(new ToolSpec({
            name,
            description: `[${server.id}] ${tool.description || tool.name}`,
            parameters: schema,
            capabilities: sideEffect === 'read' ? ['read'] : ['write'],
            permissions: ['internal'],
            sideEffect,
            timeoutMs: config.timeouts.mcpMs,
            metadata: { mcpServer: server.id, mcpTool: tool.name, permissions: server.permissions },
            execute: async (args: Record<string, unknown>, ctx: any) => this.call(server.id, tool.name, name, args, sideEffect, ctx?.signal, declared),
          }));
        }
        this.registered.set(server.id, names);
        this.statuses.set(server.id, { ok: true, toolCount: names.length, enabled: true });
        this.notify('mcp.status', { serverId: server.id, ok: true, toolCount: names.length, enabled: true });
      } catch (error) {
        this.unregisterServer(server.id);
        const raw = error instanceof Error ? error.message : String(error);
        const hint = /ENOENT|Executable not found|not found in \$PATH/i.test(raw)
          ? `Command "${server.command}" not found. Install it or update the MCP server command in Controls.`
          : '';
        const message = hint ? `${hint} (${raw})` : raw;
        this.statuses.set(server.id, { ok: false, toolCount: 0, error: message, enabled: true });
        this.notify('mcp.status', {
          serverId: server.id,
          ok: false,
          toolCount: 0,
          error: message,
          enabled: true,
        });
      }
    }
  }

  private async call(
    serverId: string,
    tool: string,
    name: string,
    args: Record<string, unknown>,
    sideEffect: 'read' | 'write',
    signal?: AbortSignal,
    declared?: Set<string>,
  ): Promise<any> {
    const connection = this.connections.get(serverId);
    if (!connection) throw new Error(`MCP server ${serverId} is not connected.`);
    if (signal?.aborted) throw new Error('Cancelled by user');
    const scopes = connection.server.permissions;
    const allowed = sideEffect === 'read'
      ? ['repo:read', 'network', 'browser']
      : ['repo:write', 'shell', 'network'];
    if (!scopes.some(scope => allowed.includes(scope))) {
      throw new Error(`MCP server ${serverId} lacks a scope for ${sideEffect} tools (needs ${allowed.join(' or ')}).`);
    }
    const dangerous = sideEffect === 'write' && isDangerousCommand(JSON.stringify(args));
    const context: ToolContext = {
      ...this.deps,
      approve: async (toolName, approvalArgs, reason, preview, options) => {
        const policy = this.deps.policy(String(approvalArgs.sessionId ?? ''));
        if (policy.mode === 'full') return;
        const force = dangerous || policy.mode === 'locked';
        if (!force && (policy.mode === 'auto' || policy.allowed.has(`${toolName}:${serverId}:${tool}`))) return;
        const response = await this.deps.requestApproval({
          id: crypto.randomUUID(),
          sessionId: String(approvalArgs.sessionId ?? ''),
          tool: toolName,
          args: approvalArgs,
          reason,
          preview,
          dangerous,
        });
        if (!response.approved) throw new Error(`User denied ${toolName}.`);
        if (response.always && !dangerous && policy.mode !== 'locked') policy.allowed.add(`${toolName}:${serverId}:${tool}`);
      },
    };
    await context.approve(
      name,
      args,
      sideEffect === 'read' ? `Call ${serverId} tool` : `Call mutating ${serverId} tool`,
      `${tool}\n${JSON.stringify(args).slice(0, 400)}`,
      { dangerous, key: `${serverId}:${tool}` },
    );
    return connection.callTool(tool, forwardToolArgs(args, declared));
  }

  closeAll(): void {
    for (const serverId of [...this.connections.keys()]) this.unregisterServer(serverId);
    this.signature = '';
  }
}
