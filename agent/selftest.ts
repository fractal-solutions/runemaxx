/** End-to-end protocol smoke test for the runemaxx agent (mock provider, no API key). */
import { spawn } from 'node:child_process';
import { rm } from 'node:fs/promises';

const child = spawn(
  process.execPath,
  [new URL('./main.ts', import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')],
  {
    cwd: new URL('..', import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'),
    env: { ...process.env, QFLOW_MOCK: '1', QFLOW_CWD: process.cwd() },
    stdio: ['pipe', 'pipe', 'pipe'],
  },
);

let nextId = 1;
const pending = new Map<number, { resolve: (v: any) => void; reject: (e: Error) => void }>();
const events: { method: string; params: any }[] = [];
const approvals: { method: string; params: any }[] = [];
let buffer = '';
let failed = false;

child.stderr.on('data', chunk => process.stderr.write(`[agent] ${chunk}`));
child.stdout.on('data', chunk => {
  buffer += chunk.toString();
  let newline: number;
  while ((newline = buffer.indexOf('\n')) !== -1) {
    const line = buffer.slice(0, newline).trim();
    buffer = buffer.slice(newline + 1);
    if (!line) continue;
    const msg = JSON.parse(line);
    if (msg.t === 'res') {
      const waiter = pending.get(msg.id);
      if (waiter) {
        pending.delete(msg.id);
        msg.ok ? waiter.resolve(msg.result) : waiter.reject(new Error(msg.error));
      }
    } else if (msg.t === 'evt') {
      events.push({ method: msg.method, params: msg.params });
    } else if (msg.t === 'req') {
      if (msg.method === 'approval.request') approvals.push({ method: msg.method, params: msg.params });
      child.stdin.write(`${JSON.stringify({ t: 'res', id: msg.id, ok: true, result: { approved: true, always: false } })}\n`);
    }
  }
});

function request(method: string, params: any = {}): Promise<any> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    child.stdin.write(`${JSON.stringify({ t: 'req', id, method, params })}\n`);
  });
}

function waitFor(method: string, timeoutMs = 15000): Promise<any> {
  return new Promise((resolve, reject) => {
    const found = events.find(e => e.method === method);
    if (found) return resolve(found.params);
    const timer = setInterval(() => {
      const hit = events.find(e => e.method === method);
      if (hit) {
        clearInterval(timer);
        clearTimeout(timeout);
        resolve(hit.params);
      }
    }, 25);
    const timeout = setTimeout(() => {
      clearInterval(timer);
      reject(new Error(`Timed out waiting for ${method}`));
    }, timeoutMs);
  });
}

try {
  const init = await request('initialize');
  if (!init.tools.some((t: any) => t.name === 'repo_read_file')) throw new Error('repo_read_file tool missing');
  const session = await request('session.new');
  await request('prompt', { sessionId: session.id, text: 'Inspect package.json and report back.' });
  const end = await waitFor('turn.end');
  if (!end.ok) throw new Error(`turn failed: ${end.error}`);
  const deltas = events.filter(e => e.method === 'assistant.delta');
  const toolStart = events.find(e => e.method === 'tool.start');
  if (!deltas.length) throw new Error('no streamed assistant deltas');
  if (toolStart?.params.name !== 'repo_read_file') throw new Error('expected repo_read_file tool call');
  const readToolEnd = events.find(e => e.method === 'tool.end' && e.params.name === 'repo_read_file');
  if (!readToolEnd || readToolEnd.params.error) throw new Error('repo_read_file did not execute');
  if (readToolEnd.params.result?.path !== 'package.json') throw new Error('unexpected read_file result');

  events.length = 0;
  await request('prompt', { sessionId: session.id, text: 'Write the approval-gate note.' });
  const writeEnd = await waitFor('turn.end');
  if (!writeEnd.ok) throw new Error(`write turn failed: ${writeEnd.error}`);
  const approval = approvals.find(a => a.params?.tool === 'repo_write_file');
  if (!approval) throw new Error('no approval.request for repo.write_file');
  if (approval.params.args?.path !== '.selftest-tmp.txt') throw new Error('approval path mismatch');
  const writeToolEnd = events.find(e => e.method === 'tool.end' && e.params.name === 'repo_write_file');
  if (!writeToolEnd?.params.diff) throw new Error('write tool returned no diff');

  console.log(
    `PASS: mock turn completed (${deltas.length} deltas, tool=${toolStart.params.name}); ` +
    `approval.gate=${approval.params.tool}, diff=${writeToolEnd.params.diff.path}`,
  );
} catch (error) {
  failed = true;
  console.error('FAIL:', error instanceof Error ? error.message : error);
} finally {
  try {
    await request('shutdown');
  } catch {}
  child.kill();
  await rm(new URL('..', import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1') + '/.selftest-tmp.txt', {
    force: true,
  });
}

process.exit(failed ? 1 : 0);
