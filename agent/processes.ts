/**
 * First-class lifecycle for semi-perpetual commands (dev servers, watchers, tunnels).
 * A process is owned by the agent between turns, so the UI can always list, tail
 * and stop it instead of losing the handle when a tool call ends.
 */
import path from 'node:path';
import {
  clip,
  isDangerousCommand,
  positiveInt,
  relativePath,
  resolvePath,
  type ToolContext,
} from './tool_support';

export interface ProcessRecord {
  id: string;
  name: string;
  command: string;
  cwd: string;
  sessionId: string;
  pid: number;
  startedAt: number;
  status: 'running' | 'exited' | 'stopped';
  exitCode: number | null;
  url: string;
  output: string;
  env: Record<string, string>;
  proc?: any;
  exited?: Promise<number>;
}

export interface ProcessView {
  id: string;
  name: string;
  command: string;
  cwd: string;
  sessionId: string;
  pid: number;
  startedAt: number;
  elapsedMs: number;
  status: ProcessRecord['status'];
  exitCode: number | null;
  url: string;
  tail: string;
}

export interface ProcessStartInput {
  command: string;
  cwd?: string;
  sessionId?: string;
  name?: string;
  env?: Record<string, unknown>;
  waitForMs?: number;
  /** UI clicks are themselves the approval; model tool calls must leave this false. */
  skipApproval?: boolean;
}

const MAX_OUTPUT = 24_000;
const sleep = (ms: number): Promise<void> => new Promise(resolve => setTimeout(resolve, ms));

function appendOutput(record: ProcessRecord, chunk: string): void {
  if (!chunk) return;
  const combined = `${record.output}${chunk}`;
  record.output = combined.length > MAX_OUTPUT ? combined.slice(combined.length - MAX_OUTPUT) : combined;
}

/** Public binds are a network exposure, not a routine background command. */
export function isPublicBinding(command: string): boolean {
  return /(?:--host(?:=|\s+)|-h(?:=|\s+)|https?:\/\/)(?:0\.0\.0\.0|::|\[::\]|(?:10|172|192\.168)\.)/i.test(command)
    || /(?:^|\s)(?:0\.0\.0\.0|\[::\]):\d{2,5}/i.test(command);
}

function detectUrl(record: ProcessRecord): boolean {
  if (record.url) return false;
  const source = `${record.command}\n${record.output}`;
  const http = source.match(/https?:\/\/(?:localhost|127\.0\.0\.1|\[::1\]|:{3}1)[^\s'"<>]*/i);
  if (http) {
    record.url = http[0].replace(/[.,;]+$/, '');
    return true;
  }
  const port = source.match(/(?:--port(?:=|\s+)|PORT\s*=\s*|--listen\s+)(?::)?(\d{2,5})\b/i)
    ?? source.match(/(?:localhost|127\.0\.0\.1|\[::1\]):(\d{2,5})/i);
  if (port) {
    record.url = `http://localhost:${port[1]}`;
    return true;
  }
  return false;
}

function toView(record: ProcessRecord): ProcessView {
  return {
    id: record.id,
    name: record.name,
    command: record.command,
    cwd: record.cwd,
    sessionId: record.sessionId,
    pid: record.pid,
    startedAt: record.startedAt,
    elapsedMs: Math.max(0, Date.now() - record.startedAt),
    status: record.status,
    exitCode: record.exitCode,
    url: record.url,
    tail: record.output.slice(-4_000),
  };
}

export class ProcessRegistry {
  private readonly records = new Map<string, ProcessRecord>();

  constructor(private readonly notify: (method: string, params: Record<string, unknown>) => void) {}

  private emit(method: string, record: ProcessRecord, extra: Record<string, unknown> = {}): void {
    this.notify(method, { process: toView(record), ...extra });
  }

  private async terminate(record: ProcessRecord): Promise<void> {
    if (!record.proc || record.status !== 'running') return;
    const proc = record.proc;
    try { proc.kill(); } catch { /* already gone */ }
    if (process.platform === 'win32') {
      // cmd.exe is only the shell; /T also terminates the server it started.
      try {
        const killer = Bun.spawn(['taskkill', '/PID', String(proc.pid), '/T', '/F'], {
          stdout: 'ignore',
          stderr: 'ignore',
          windowsHide: true,
        });
        await Promise.race([killer.exited, sleep(3_000)]);
      } catch { /* best effort */ }
    } else {
      try { process.kill(-proc.pid, 'SIGTERM'); } catch { /* proc.kill() already tried */ }
    }
    await Promise.race([proc.exited.catch(() => 0), sleep(2_000)]);
    if (record.status === 'running') record.status = 'stopped';
  }

  async start(input: ProcessStartInput, context: ToolContext): Promise<ProcessView> {
    const command = String(input.command ?? '').trim();
    if (!command) throw new Error('process_start needs a command.');
    const root = context.config().cwd;
    const workdir = resolvePath(root, String(input.cwd ?? '.'));
    const sessionId = String(input.sessionId ?? '');
    const dangerous = isDangerousCommand(command) || isPublicBinding(command);
    // A UI click approves routine starts, but destructive commands and public
    // binds still need the explicit gate in every approval mode.
    if (!input.skipApproval || dangerous) {
      await context.approve(
        'process_start',
        { command, cwd: relativePath(root, workdir), sessionId },
        dangerous ? 'Dangerous or network-exposed background command' : 'Start background process',
        `${command}\n(in ${relativePath(root, workdir)})`,
        { dangerous, key: `${relativePath(root, workdir)}:${command.toLowerCase()}` },
      );
    }

    const env: Record<string, string> = { ...Bun.env } as Record<string, string>;
    for (const [key, value] of Object.entries(input.env ?? {})) {
      if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(key)) env[key] = String(value);
    }
    const argv = process.platform === 'win32'
      ? ['cmd.exe', '/d', '/c', command]
      : ['/bin/sh', '-c', command];
    const proc = Bun.spawn(argv, {
      cwd: workdir,
      stdout: 'pipe',
      stderr: 'pipe',
      env,
      windowsHide: true,
    });
    const exited = proc.exited as Promise<number>;
    const record: ProcessRecord = {
      id: crypto.randomUUID(),
      name: String(input.name ?? command).slice(0, 80),
      command,
      cwd: workdir,
      sessionId,
      pid: Number(proc.pid ?? 0),
      startedAt: Date.now(),
      status: 'running',
      exitCode: null,
      url: '',
      output: '',
      env: Object.fromEntries(Object.entries(input.env ?? {}).map(([key, value]) => [key, String(value)])),
      proc,
      exited,
    };
    this.records.set(record.id, record);
    this.emit('process.started', record, { stream: 'system' });
    if (detectUrl(record)) this.emit('process.port_opened', record);

    const pump = async (stream: any, source: 'stdout' | 'stderr') => {
      try {
        const reader = stream.getReader();
        const decoder = new TextDecoder();
        while (true) {
          const { done, value } = await reader.read();
          if (done) break;
          const chunk = decoder.decode(value, { stream: true });
          appendOutput(record, chunk);
          this.emit('process.output', record, { stream: source, chunk: clip(chunk, 2_000) });
          if (detectUrl(record)) this.emit('process.port_opened', record);
        }
      } catch {
        // The process exited while its pipe was being read.
      }
    };
    void pump(proc.stdout, 'stdout');
    void pump(proc.stderr, 'stderr');
    void exited.then(code => {
      record.exitCode = Number(code ?? 0);
      if (record.status === 'running') record.status = 'exited';
      detectUrl(record);
      appendOutput(record, `\n[exit ${record.exitCode}]`);
      this.emit('process.exited', record, { exitCode: record.exitCode });
    }).catch(error => {
      record.status = 'exited';
      appendOutput(record, `\n[process error: ${error instanceof Error ? error.message : String(error)}]`);
      this.emit('process.exited', record, { exitCode: null });
    });

    const waitMs = positiveInt(input.waitForMs, 0, 30_000);
    if (waitMs > 0) {
      await Promise.race([exited.then(() => undefined), sleep(waitMs)]);
    }
    return toView(record);
  }

  list(sessionId?: string): ProcessView[] {
    return [...this.records.values()]
      .filter(record => !sessionId || !record.sessionId || record.sessionId === sessionId)
      .sort((a, b) => b.startedAt - a.startedAt)
      .map(toView);
  }

  get(id: string): ProcessRecord {
    const record = this.records.get(id);
    if (!record) throw new Error(`Unknown process: ${id}`);
    return record;
  }

  logs(id: string, lines = 120): { id: string; tail: string; lines: string[] } {
    const record = this.get(id);
    const all = record.output.split(/\r?\n/).filter(line => line.trim());
    const count = positiveInt(lines, 120, 1_000);
    return { id: record.id, tail: all.slice(-count).join('\n'), lines: all.slice(-count) };
  }

  async wait(id: string, timeoutMs: number, signal?: AbortSignal): Promise<ProcessView> {
    const record = this.get(id);
    if (record.status !== 'running') return toView(record);
    const deadline = positiveInt(timeoutMs, 30_000, 3_600_000);
    await new Promise<void>((resolve, reject) => {
      let timer: ReturnType<typeof setTimeout> | undefined;
      const finish = () => { if (timer) clearTimeout(timer); signal?.removeEventListener('abort', onAbort); resolve(); };
      const onAbort = () => { if (timer) clearTimeout(timer); reject(new Error('Cancelled by user')); };
      signal?.addEventListener('abort', onAbort, { once: true });
      if (signal?.aborted) { onAbort(); return; }
     timer = setTimeout(() => {
        signal?.removeEventListener('abort', onAbort);
        reject(new Error(`Process ${id} is still running after ${deadline}ms.`));
      }, deadline);
      void record.exited?.then(finish).catch(finish);
    });
    return toView(record);
  }

  async stop(id: string): Promise<ProcessView> {
    const record = this.get(id);
    await this.terminate(record);
    this.emit('process.exited', record, { exitCode: record.exitCode });
    return toView(record);
  }

  async restart(id: string, context: ToolContext, skipApproval = false): Promise<ProcessView> {
    const old = this.get(id);
    const command = old.command;
    const cwd = relativePath(context.config().cwd, old.cwd) || '.';
    await this.stop(id);
    return this.start({
      command,
      cwd,
      sessionId: old.sessionId,
      name: old.name,
      env: old.env,
      skipApproval,
    }, context);
  }

  remove(id: string): { id: string; removed: boolean } {
    const record = this.get(id);
    if (record.status === 'running') {
      throw new Error(`Process ${id} is still running. Stop it before removing.`);
    }
    this.records.delete(id);
    this.emit('process.removed', record);
    return { id, removed: true };
  }

  async closeAll(): Promise<void> {
    await Promise.all([...this.records.values()].map(record => this.terminate(record)));
  }
}
