/** Shared helpers for every qflow tool family. */
import { promises as fs } from 'node:fs';
import path from 'node:path';
import type { AgentConfig } from './config';
import { errorMessage } from './protocol';
import type { ProcessRegistry } from './processes';

/** Ask every time, auto-approve routine actions, lock everything, or allow everything (dangerous). */
export type ApprovalMode = 'ask' | 'auto' | 'locked' | 'full';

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

export interface SessionSnapshot {
  llmMessages: any[];
  display: any[];
}

export interface ToolDeps {
  config: () => AgentConfig;
  policy: (sessionId: string) => ApprovalPolicy;
  requestApproval: (request: ApprovalRequest) => Promise<ApprovalResponse>;
  notify: (method: string, params: Record<string, unknown>) => void;
  /** Optional hooks used by the checkpoint tool to capture and rewind a session transcript. */
  snapshotSession?: (sessionId: string) => SessionSnapshot;
  restoreSession?: (sessionId: string, payload: SessionSnapshot) => void;
  /** Owns dev servers/watchers across turns. Required by the process tools. */
  processes: ProcessRegistry;
  /** Emit and record a validated MaxxUI message for a session. */
  uiMessage?: (sessionId: string, message: Record<string, unknown>) => void;
  /** Current surface revision/title, used by ui_update/ui_delete results. */
  uiSurface?: (sessionId: string, surfaceId: string) => { surfaceId: string; title: string; revision: number } | undefined;
}

export interface ApprovalOptions {
  dangerous?: boolean;
  key?: string;
}

export interface ToolContext extends ToolDeps {
  approve: (
    tool: string,
    args: Record<string, unknown>,
    reason: string,
    preview: string,
    options?: ApprovalOptions,
  ) => Promise<void>;
}

export const IGNORED_DIRS = new Set([
  '.git', 'node_modules', 'target', 'dist', 'vendor', '.idea', '.vscode', '__pycache__', '.next', 'build',
]);
export const MAX_OUTPUT = 12000;
export const MAX_SEARCH_RESULTS = 200;

export function clip(text: string, limit = MAX_OUTPUT): string {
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

function approvalKey(tool: string, args: Record<string, unknown>, options: ApprovalOptions = {}): string {
  if (options.key) return `${tool}:${options.key}`;
  if (tool === 'repo_shell' || tool === 'task_run') {
    const command = String(args.command ?? '');
    return `${tool}:${(command || String(args.task ?? '')).trim().replace(/\s+/g, ' ').toLowerCase()}`;
  }
  const target = String(args.path ?? '').toLowerCase().replace(/\\/g, '/');
  const extra = args.edits ? `:${(args.edits as any[]).length}` : '';
  return `${tool}:${target}${extra}`;
}

export function toolContext(deps: ToolDeps): ToolContext {
  const approve = async (
    tool: string,
    args: Record<string, unknown>,
    reason: string,
    preview: string,
    options: ApprovalOptions = {},
  ) => {
    const sessionId = String(args.sessionId ?? '');
    const policy = deps.policy(sessionId);
    const dangerous = options.dangerous === true;
    // Full mode allows everything with no prompts (explicitly unsafe, user-enabled).
    if (policy.mode === 'full') return;
    const key = approvalKey(tool, args, options);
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
    // "Always" is per session and per action. Destructive actions never join the allow set.
    if (response.always && !dangerous && policy.mode !== 'locked') policy.allowed.add(key);
  };
  return { ...deps, approve };
}

/** One-shot commands use the user's default unless the model asks for less. */
export function commandTimeout(context: ToolContext, requested: unknown, cap = 600_000): number {
  return positiveInt(requested ?? context.config().timeouts.toolDefaultMs, context.config().timeouts.toolDefaultMs, cap);
}

export async function readMaybe(file: string): Promise<string> {
  try {
    return await fs.readFile(file, 'utf8');
  } catch {
    return '';
  }
}

export async function runCommand(
  command: string,
  cwd: string,
  timeoutMs = 20000,
  signal?: AbortSignal,
): Promise<string> {
  const isWindows = process.platform === 'win32';
  const argv = isWindows
    ? ['cmd.exe', '/d', '/c', command]
    : ['/bin/sh', '-c', command];
  const proc = Bun.spawn(argv, {
    cwd,
    stdout: 'pipe',
    stderr: 'pipe',
    env: { ...Bun.env },
    windowsHide: true,
  });
  const onAbort = () => proc.kill();
  signal?.addEventListener('abort', onAbort, { once: true });
  const kill = setTimeout(() => proc.kill(), Math.max(1000, timeoutMs));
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
    signal?.removeEventListener('abort', onAbort);
  }
}

export async function walkFiles(root: string, maxFiles = 10000): Promise<string[]> {
  const found: string[] = [];
  async function visit(dir: string): Promise<void> {
    if (found.length >= maxFiles) return;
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
      if (found.length >= maxFiles) return;
    }
  }
  await visit(root);
  return found;
}

export function globToRegExp(pattern: string): RegExp {
  let source = '^';
  const value = pattern.replace(/\\/g, '/');
  for (let i = 0; i < value.length; i += 1) {
    const char = value[i]!;
    if (char === '*' && value[i + 1] === '*') {
      i += 1;
      if (value[i + 1] === '/') {
        i += 1;
        source += '(?:.*/)?';
      } else {
        source += '.*';
      }
    } else if (char === '*') {
      source += '[^/]*';
    } else if (char === '?') {
      source += '[^/]';
    } else if (char === '[') {
      const end = value.indexOf(']', i + 1);
      if (end === -1) {
        source += '\\[';
      } else {
        const body = value.slice(i + 1, end);
        source += body.startsWith('!') ? `[^${escapeClass(body.slice(1))}]` : `[${escapeClass(body)}]`;
        i = end;
      }
    } else if (char === '{') {
      const end = value.indexOf('}', i + 1);
      if (end === -1) {
        source += '\\{';
      } else {
        const parts = value.slice(i + 1, end).split(',').map(part => escapeRegExp(part));
        source += `(?:${parts.join('|')})`;
        i = end;
      }
    } else {
      source += escapeRegExp(char);
    }
  }
  return new RegExp(`${source}$`, 'i');
}

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function escapeClass(value: string): string {
  return value.replace(/[\]\\]/g, '\\$&');
}

export function matchesGlob(relative: string, patterns: string | string[] | undefined): boolean {
  if (!patterns) return true;
  const list = Array.isArray(patterns) ? patterns : [patterns];
  if (!list.length) return true;
  return list.some(pattern => globToRegExp(pattern).test(relative.replace(/\\/g, '/')));
}

export function positiveInt(value: unknown, fallback: number, max = Number.MAX_SAFE_INTEGER): number {
  const parsed = typeof value === 'number' ? value : Number(value);
  return Number.isFinite(parsed) && parsed > 0 ? Math.min(max, Math.floor(parsed)) : fallback;
}

export function decodeEntities(value: string): string {
  return value
    .replace(/&(#x[0-9a-f]+|#\d+|amp|lt|gt|quot|apos|nbsp|#39)/gi, (_match, entity: string) => {
      const lower = entity.toLowerCase();
      if (lower === 'amp') return '&';
      if (lower === 'lt') return '<';
      if (lower === 'gt') return '>';
      if (lower === 'quot') return '"';
      if (lower === 'apos' || lower === '#39') return "'";
      if (lower === 'nbsp') return ' ';
      const code = lower.startsWith('#x') ? parseInt(lower.slice(2), 16) : parseInt(lower.slice(1), 10);
      return Number.isFinite(code) ? String.fromCodePoint(code) : _match;
    })
    .replace(/\s+/g, ' ')
    .trim();
}

export function stripTags(value: string): string {
  return decodeEntities(value.replace(/<script[\s\S]*?<\/script>/gi, ' ').replace(/<style[\s\S]*?<\/style>/gi, ' ').replace(/<[^>]+>/g, ' '));
}

export function countDiagnostics(text: string): { errors: number; warnings: number } {
  const errors = (text.match(/\b(?:error|fatal|failed|ERR!|E[0-9]{4})\b/gi) ?? []).length;
  const warnings = (text.match(/\b(?:warning|warn|deprecated)\b/gi) ?? []).length;
  return { errors, warnings };
}

/** Shell quoting for task commands assembled from a script name plus arguments. */
export function shellQuote(value: string): string {
  if (/^[a-zA-Z0-9._:/-]+$/.test(value)) return value;
  return `"${value.replace(/"/g, process.platform === 'win32' ? '""' : '\\"')}"`;
}

export function toolError(error: unknown): string {
  return errorMessage(error);
}
