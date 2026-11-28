/**
 * qflow ToolSpec/ToolRegistry for the coding agent. One tool contract drives
 * the LLM tool schemas, the approval policy, and (later) the MCP surface.
 */
import { promises as fs } from 'node:fs';
import path from 'node:path';
import { ToolSpec, ToolRegistry } from '@fractal-solutions/qflow/tool-spec';
import type { AgentConfig } from './config';
import { errorMessage } from './protocol';

/** Ask every time, auto-approve routine actions, or lock every action behind a prompt. */
export type ApprovalMode = 'ask' | 'auto' | 'locked';

export interface ApprovalPolicy {
  mode: ApprovalMode;
  allowed: Set<string>;
}

export interface ApprovalRequest {
  id: string;
  sessionId: string;
  tool: string;
  args: Record<string, unknown>;
  reason: string;
  preview: string;
  dangerous: boolean;
}

export interface ApprovalResponse {
  approved: boolean;
  always: boolean;
}

export interface ToolDeps {
  config: () => AgentConfig;
  policy: (sessionId: string) => ApprovalPolicy;
  requestApproval: (request: ApprovalRequest) => Promise<ApprovalResponse>;
  notify: (method: string, params: Record<string, unknown>) => void;
}

const IGNORED_DIRS = new Set([
  '.git', 'node_modules', 'target', 'dist', 'vendor', '.idea', '.vscode', '__pycache__', '.next', 'build',
]);
const MAX_OUTPUT = 12000;
const MAX_SEARCH_RESULTS = 200;

function clip(text: string, limit = MAX_OUTPUT): string {
  return text.length > limit ? `${text.slice(0, limit)}\n… [truncated ${text.length - limit} chars]` : text;
}

/** Resolve a model-supplied path inside the workspace only. */
export function resolvePath(cwd: string, input: string): string {
  const target = path.resolve(cwd, input || '.');
  const root = path.resolve(cwd);
  const targetKey = target.toLowerCase();
  const rootKey = root.toLowerCase();
  if (targetKey !== rootKey && !targetKey.startsWith(`${rootKey}${path.sep}`)) {
    throw new Error(`Path escapes the workspace: ${input}`);
  }
  return target;
}

export function relativePath(cwd: string, absolute: string): string {
  const rel = path.relative(path.resolve(cwd), absolute).replace(/\\/g, '/');
  return rel || '.';
}

const DANGEROUS_SHELL = [
  /\brm\s+-[a-z]*[rf][a-z]*/i,
  /\b(?:rmdir|rd)\s+\/[sq]\b/i,
  /\bdel\s+\/[fq]\b/i,
  /\bRemove-Item\b.*-(?:Recurse|Force)\b/i,
  /\bgit\s+clean\s+-[a-z]*[fdx]/i,
  /\bgit\s+(?:reset\s+--hard|push\s+.*--force|checkout\s+--\s*\.|restore\s+\.)/i,
  /\b(?:mkfs|format|diskpart|shutdown|taskkill\s+\/f)\b/i,
  /\bsudo\b/i,
  /:\(\)\s*\{|\{\s*:\s*\|/,
  /(?:curl|wget|iwr|iex).*(?:\|\s*(?:sh|bash|pwsh|iex))/i,
];

/** Even Auto / Always cannot bypass these. A human must see them every time. */
export function isDangerousCommand(command: string): boolean {
  return DANGEROUS_SHELL.some(pattern => pattern.test(command));
}

function approvalKey(tool: string, args: Record<string, unknown>): string {
  if (tool === 'repo_shell') {
    return `${tool}:${String(args.command ?? '').trim().replace(/\s+/g, ' ').toLowerCase()}`;
  }
  const target = String(args.path ?? '').toLowerCase().replace(/\\/g, '/');
  return `${tool}:${target}`;
}

async function readMaybe(file: string): Promise<string> {
  try {
    return await fs.readFile(file, 'utf8');
  } catch {
    return '';
  }
}

async function runCommand(command: string, cwd: string, timeoutMs = 20000): Promise<string> {
  const isWindows = process.platform === 'win32';
  const argv = isWindows
    ? ['cmd.exe', '/d', '/c', command]
    : ['/bin/sh', '-c', command];
  const proc = Bun.spawn(argv, {
    cwd,
    stdout: 'pipe',
    stderr: 'pipe',
    env: { ...Bun.env },
  });
  const kill = setTimeout(() => proc.kill(), timeoutMs);
  try {
    const [stdout, stderr, code] = await Promise.all([
      new Response(proc.stdout).text(),
      new Response(proc.stderr).text(),
      proc.exited,
    ]);
    const output = [stdout, stderr].filter(Boolean).join('\n').trimEnd();
    return clip(`${output || '(no output)'}\n[exit ${code}]`);
  } finally {
    clearTimeout(kill);
  }
}

async function walkFiles(root: string): Promise<string[]> {
  const found: string[] = [];
  async function visit(dir: string): Promise<void> {
    let entries;
    try {
      entries = await fs.readdir(dir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const entry of entries) {
      if (IGNORED_DIRS.has(entry.name)) continue;
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) await visit(full);
      else if (entry.isFile()) found.push(full);
    }
  }
  await visit(root);
  return found;
}

export function createToolRegistry(deps: ToolDeps): ToolRegistry {
  const config = deps.config;
  const approve = async (tool: string, args: Record<string, unknown>, reason: string, preview: string) => {
    const sessionId = String(args.sessionId ?? '');
    const policy = deps.policy(sessionId);
    const dangerous = tool === 'repo_shell' && isDangerousCommand(String(args.command ?? ''));
    const key = approvalKey(tool, args);
    const forced = dangerous || policy.mode === 'locked';

    if (!forced && (policy.mode === 'auto' || policy.allowed.has(key))) return;
    const response = await deps.requestApproval({
      id: crypto.randomUUID(),
      sessionId,
      tool,
      args,
      reason,
      preview,
      dangerous,
    });
    if (!response.approved) throw new Error(`User denied ${tool}.`);
    // "Always" is per session and per action. Destructive shell commands never join the allow set.
    if (response.always && !dangerous && policy.mode !== 'locked') policy.allowed.add(key);
  };

  const tools: ToolSpec[] = [
    new ToolSpec({
      name: 'repo_read_file',
      description: 'Read a UTF-8 file inside the workspace. Use relative paths.',
      parameters: {
        type: 'object',
        properties: { path: { type: 'string', description: 'Relative path to read.' } },
        required: ['path'],
      },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async ({ path: input }) => {
        const cwd = config().cwd;
        const target = resolvePath(cwd, String(input));
        const content = await readMaybe(target);
        return { path: relativePath(cwd, target), content: clip(content), bytes: Buffer.byteLength(content) };
      },
    }),

    new ToolSpec({
      name: 'repo_list_dir',
      description: 'List files and directories under a workspace path.',
      parameters: {
        type: 'object',
        properties: { path: { type: 'string', description: 'Relative directory (default: workspace root).' } },
        required: [],
      },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async ({ path: input }) => {
        const cwd = config().cwd;
        const target = resolvePath(cwd, String(input ?? '.'));
        const entries = await fs.readdir(target, { withFileTypes: true });
        return {
          path: relativePath(cwd, target),
          entries: entries.map(e => `${e.isDirectory() ? 'dir ' : 'file'} ${e.name}`).slice(0, 300),
        };
      },
    }),

    new ToolSpec({
      name: 'repo_search',
      description: 'Search file contents for a case-insensitive substring. Skips node_modules, .git, target and dist.',
      parameters: {
        type: 'object',
        properties: {
          query: { type: 'string', description: 'Text to find.' },
          path: { type: 'string', description: 'Optional subdirectory to search.' },
        },
        required: ['query'],
      },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async ({ query, path: input }) => {
        const cwd = config().cwd;
        const target = resolvePath(cwd, String(input ?? '.'));
        const needle = String(query).toLowerCase();
        const hits: string[] = [];
        for (const file of await walkFiles(target)) {
          const text = await readMaybe(file);
          const lines = text.split(/\r?\n/);
          for (let i = 0; i < lines.length && hits.length < MAX_SEARCH_RESULTS; i++) {
            if (lines[i].toLowerCase().includes(needle)) {
              hits.push(`${relativePath(cwd, file)}:${i + 1}: ${lines[i].trim().slice(0, 220)}`);
            }
          }
          if (hits.length >= MAX_SEARCH_RESULTS) break;
        }
        return { query, count: hits.length, hits };
      },
    }),

    new ToolSpec({
      name: 'repo_write_file',
      description: 'Create or overwrite a file inside the workspace. Requires approval.',
      parameters: {
        type: 'object',
        properties: {
          path: { type: 'string', description: 'Relative path to write.' },
          content: { type: 'string', description: 'Full new file contents.' },
        },
        required: ['path', 'content'],
      },
      capabilities: ['write'],
      permissions: ['internal'],
      sideEffect: 'write',
      execute: async ({ path: input, content }) => {
        const cwd = config().cwd;
        const target = resolvePath(cwd, String(input));
        const next = String(content);
        const before = await readMaybe(target);
        await approve('repo_write_file', { path: String(input) }, `Write ${relativePath(cwd, target)}`,
          `${relativePath(cwd, target)} — ${Buffer.byteLength(before)} → ${Buffer.byteLength(next)} bytes`);
        await fs.mkdir(path.dirname(target), { recursive: true });
        await fs.writeFile(target, next, 'utf8');
        return {
          ok: true,
          path: relativePath(cwd, target),
          diff: { path: relativePath(cwd, target), before, after: next },
        };
      },
    }),

    new ToolSpec({
      name: 'repo_edit_file',
      description: 'Replace an exact text fragment in a file. Requires approval. Use read_file first to get exact text.',
      parameters: {
        type: 'object',
        properties: {
          path: { type: 'string', description: 'Relative path to edit.' },
          old_text: { type: 'string', description: 'Exact text to replace.' },
          new_text: { type: 'string', description: 'Replacement text.' },
        },
        required: ['path', 'old_text', 'new_text'],
      },
      capabilities: ['write'],
      permissions: ['internal'],
      sideEffect: 'write',
      execute: async ({ path: input, old_text, new_text }) => {
        const cwd = config().cwd;
        const target = resolvePath(cwd, String(input));
        const before = await readMaybe(target);
        const from = String(old_text);
        const to = String(new_text);
        if (!from || !before.includes(from)) throw new Error(`old_text not found in ${relativePath(cwd, target)}.`);
        const after = before.replace(from, to);
        await approve('repo_edit_file', { path: String(input) }, `Edit ${relativePath(cwd, target)}`,
          `${relativePath(cwd, target)} — replace ${from.length} chars with ${to.length}`);
        await fs.writeFile(target, after, 'utf8');
        return {
          ok: true,
          path: relativePath(cwd, target),
          diff: { path: relativePath(cwd, target), before, after },
        };
      },
    }),

    new ToolSpec({
      name: 'repo_shell',
      description: 'Run a shell command in the workspace (cmd.exe on Windows, sh elsewhere). Requires approval.',
      parameters: {
        type: 'object',
        properties: { command: { type: 'string', description: 'Command to execute.' } },
        required: ['command'],
      },
      capabilities: ['execute'],
      permissions: ['internal'],
      sideEffect: 'write',
      timeoutMs: 25000,
      execute: async ({ command }) => {
        const value = String(command);
        const dangerous = isDangerousCommand(value);
        await approve(
          'repo_shell',
          { command: value },
          dangerous ? 'Dangerous shell command' : 'Run shell command',
          value,
        );
        return { command: value, output: await runCommand(value, config().cwd) };
      },
    }),

    new ToolSpec({
      name: 'repo_git_status',
      description: 'Show git status --short for the workspace.',
      parameters: { type: 'object', properties: {}, required: [] },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async () => ({ output: await runCommand('git status --short', config().cwd) }),
    }),

    new ToolSpec({
      name: 'repo_git_diff',
      description: 'Show git diff for tracked and untracked files.',
      parameters: { type: 'object', properties: {}, required: [] },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async () => ({ output: await runCommand('git diff --stat && git diff', config().cwd) }),
    }),
  ];

  return new ToolRegistry({
    tools,
    grantedCapabilities: ['read', 'write', 'execute'],
    grantedPermissions: ['public', 'internal'],
  });
}

export function toolError(error: unknown): string {
  return errorMessage(error);
}
