/** End-to-end protocol smoke test for the runemaxx agent (mock provider, no API key). */
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { mkdir, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { Database } from 'bun:sqlite';
import { contextTitle, sessionTitle } from './titles';
import { DEFAULT_TIMEOUTS } from './config';
import { ProcessRegistry } from './processes';
import { createToolRegistry } from './tools';

const root = new URL('..', import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1');
const tempHome = mkdtempSync(join(tmpdir(), 'runemaxx-selftest-'));
const maxxHome = join(tempHome, 'MAXX');

const child = spawn(
  process.execPath,
  [new URL('./main.ts', import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')],
  {
    cwd: root,
    env: {
      ...process.env,
      HOME: tempHome,
      USERPROFILE: tempHome,
      RUNEMAX_HOME: maxxHome,
      QFLOW_MOCK: '1',
      QFLOW_CWD: root,
      QFLOW_AUTO_APPROVE: '0',
    },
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
      // Destructive commands must be denied so the test proves they never execute.
      const approved = msg.method === 'approval.request' ? !msg.params?.dangerous : true;
      child.stdin.write(`${JSON.stringify({ t: 'res', id: msg.id, ok: true, result: { approved, always: false } })}\n`);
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

async function expectReject(promise: Promise<any>, pattern: RegExp): Promise<void> {
  try {
    await promise;
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    if (!pattern.test(message)) throw new Error(`expected rejection matching ${pattern}, got: ${message}`);
    return;
  }
  throw new Error(`expected rejection matching ${pattern}, but request succeeded`);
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

function waitForWhere(method: string, predicate: (params: any) => boolean, timeoutMs = 15000): Promise<any> {
  const found = events.find(event => event.method === method && predicate(event.params));
  if (found) return Promise.resolve(found.params);
  return new Promise((resolve, reject) => {
    const timer = setInterval(() => {
      const hit = events.find(event => event.method === method && predicate(event.params));
      if (hit) {
        clearInterval(timer);
        clearTimeout(timeout);
        resolve(hit.params);
      }
    }, 25);
    const timeout = setTimeout(() => {
      clearInterval(timer);
      reject(new Error(`Timed out waiting for ${method} matching predicate`));
    }, timeoutMs);
  });
}

function resetLog(): void {
  events.length = 0;
  approvals.length = 0;
}

try {
  for (const [input, expected] of [
    ['Inspect package.json and report back.', 'Inspect package.json'],
    ['Please fix the offline timeout in agent/http.ts and report back.', 'Fix offline timeout'],
    ['the maxx agentic studio and logo should be at the hide sidebar button area', 'Maxx agentic studio'],
    ['permission required card is a bit too offset to the left align it with diagnostics card', 'Permission required card'],
  ]) {
    const actual = sessionTitle(input);
    if (actual !== expected) throw new Error(`session title: expected "${expected}", got "${actual}"`);
  }

  const init = await request('initialize');
  const expectedTools = [
    'repo_read_file', 'repo_list_dir', 'repo_search', 'repo_glob', 'repo_grep', 'repo_read_many',
    'repo_write_file', 'repo_edit_file', 'repo_patch', 'repo_move', 'repo_delete', 'repo_shell',
    'task_run', 'code_diagnostics', 'repo_git_status', 'repo_git_diff', 'git_log', 'plan_update',
    'web_search', 'web_fetch', 'http_request', 'data_extract', 'spreadsheet', 'pdf_extract',
    'db_schema', 'db_query', 'db_explain', 'db_execute', 'db_migrate_status',
    'browser_open', 'browser_snapshot', 'browser_click', 'browser_type', 'browser_screenshot',
    'browser_console', 'browser_network', 'browser_assert', 'browser_close', 'verify_change', 'checkpoint',
    'process_start', 'process_list', 'process_logs', 'process_wait', 'process_stop', 'process_restart',
  ];
  const offered = new Set(init.tools.map((tool: any) => tool.name));
  for (const name of expectedTools) {
    if (!offered.has(name)) throw new Error(`qflow tool missing from initialize: ${name}`);
  }
  if (init.config.maxxHome !== maxxHome) throw new Error('RUNEMAX_HOME was not applied');
  if (!init.config.timeouts || init.config.timeouts.toolDefaultMs !== DEFAULT_TIMEOUTS.toolDefaultMs) {
    throw new Error('default timeout settings were not published');
  }
  const timed = await request('config.set', {
    timeouts: { toolDefaultMs: 240_000, tools: { repo_shell: 300_000 } },
  });
  if (timed.timeouts?.toolDefaultMs !== 240_000 || timed.timeouts?.tools?.repo_shell !== 300_000) {
    throw new Error('timeout settings were not persisted and published');
  }
  const firstWorkspace = await request('workspace.list');
  if (!Array.isArray(firstWorkspace.projects)) throw new Error('workspace.list has no projects');

  // Offline checks for the expanded qflow tool families (no provider, no network).
  const directConfig: any = {
    provider: 'mock', model: 'mock', apiKey: '', baseUrl: '', cwd: root, maxxHome: tempHome,
    autoApprove: true, maxSteps: 40, maxLlmAttempts: 1, mock: true,
    timeouts: { ...DEFAULT_TIMEOUTS, llmIdleMs: 10_000, tools: {} }, mcpServers: [],
  };
  const directApprovals: any[] = [];
  let directApprove = false;
  let directMode: 'ask' | 'auto' | 'locked' = 'auto';
  const directRegistry = createToolRegistry({
    config: () => directConfig,
    policy: () => ({ mode: directMode, allowed: new Set<string>() }),
    requestApproval: async request => {
      directApprovals.push(request);
      return { approved: directApprove, always: false };
    },
    notify: () => {},
    processes: new ProcessRegistry(() => {}),
    snapshotSession: () => ({ llmMessages: [], display: [] }),
    restoreSession: () => {},
  });
  const globbed = await directRegistry.execute('repo_glob', { pattern: 'agent/*.ts', limit: 100 });
  if (!globbed.result?.files?.some((file: string) => file === 'agent/tools.ts')) throw new Error('repo_glob missed agent/tools.ts');
  const grepped = await directRegistry.execute('repo_grep', { pattern: 'ToolSpec', glob: 'agent/*.ts', limit: 20 });
  if (!grepped.result?.count) throw new Error('repo_grep found no matches');
  const many = await directRegistry.execute('repo_read_many', { paths: ['package.json', 'README.md'] });
  if (many.result?.files?.length !== 2) throw new Error('repo_read_many did not read both files');
  await expectReject(directRegistry.execute('db_query', { path: 'missing.db', sql: 'DELETE FROM things' }), /read-only/);

  directConfig.cwd = tempHome;
  writeFileSync(join(tempHome, 'patch.txt'), 'hello\n', 'utf8');
  const patch = await directRegistry.execute('repo_patch', {
    edits: [{ path: 'patch.txt', old_text: 'hello', new_text: 'hi' }],
    dry_run: true,
  });
  if (!patch.result?.dryRun || !patch.result.changes?.[0]?.after?.includes('hi')) throw new Error('repo_patch dry run failed');
  if (readFileSync(join(tempHome, 'patch.txt'), 'utf8') !== 'hello\n') throw new Error('repo_patch dry run wrote to disk');

  await expectReject(directRegistry.execute('repo_delete', { path: '.' }), /workspace root/);
  await expectReject(directRegistry.execute('repo_delete', { path: 'patch.txt' }), /User denied repo_delete/);
  const deleteApproval = directApprovals.find(item => item.tool === 'repo_delete');
  if (!deleteApproval?.dangerous) throw new Error('repo_delete was not marked dangerous');
  if (!existsSync(join(tempHome, 'patch.txt'))) throw new Error('denied repo_delete still deleted the file');

  const dbFile = join(tempHome, 'smoke.db');
  const setupDb = new Database(dbFile);
  setupDb.exec('CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT NOT NULL)');
  setupDb.close();
  await mkdir(join(tempHome, 'migrations'));
  writeFileSync(join(tempHome, 'migrations', '001_init.sql'), 'CREATE TABLE items (id INTEGER PRIMARY KEY);\n', 'utf8');
  const schema = await directRegistry.execute('db_schema', { path: 'smoke.db' });
  if (!schema.result?.tables?.some((table: any) => table.name === 'items')) throw new Error('db_schema missed items table');
  const queried = await directRegistry.execute('db_query', { path: 'smoke.db', sql: 'SELECT * FROM items' });
  if (queried.result?.count !== 0) throw new Error('db_query returned unexpected rows');
  const explained = await directRegistry.execute('db_explain', { path: 'smoke.db', sql: 'SELECT * FROM items' });
  if (!explained.result?.plan?.length) throw new Error('db_explain returned no plan');
  directApprove = true;
  directMode = 'locked';
  const inserted = await directRegistry.execute('db_execute', {
    path: 'smoke.db', sql: 'INSERT INTO items (name) VALUES (?)', params: ['Maxx'],
  });
  if (inserted.result?.changes !== 1) throw new Error('db_execute did not insert a row');
  if (!directApprovals.some(item => item.tool === 'db_execute')) throw new Error('db_execute skipped approval');
  const migrated = await directRegistry.execute('db_migrate_status', { path: 'smoke.db', dir: 'migrations' });
  if (migrated.result?.pending?.length !== 1) throw new Error('db_migrate_status did not report the pending migration');
  directApprove = false;
  directMode = 'auto';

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
  const fallbackTitle = sessionTitle('Inspect package.json and report back.');
  const expectedTitle = contextTitle({
    prompt: 'Inspect package.json and report back.',
    answer: 'Done. I inspected the workspace; the agent bridge and its tool loop are wired correctly.',
    tools: ['repo_read_file'],
  });
  if (expectedTitle === fallbackTitle) throw new Error('context title is still the prompt extract');
  await waitForWhere('session.updated', params => params.id === session.id && params.title === expectedTitle);
  const titled = await request('session.get', { id: session.id });
  if (titled.title !== expectedTitle) throw new Error(`session title was not context-based: ${titled.title}`);
  if (titled.title === fallbackTitle) throw new Error('sidebar still shows the prompt-derived title');
  if (titled.title.length > 28) throw new Error(`session title will not fit: ${titled.title}`);

  resetLog();
  const replay = await request('session.retry', { sessionId: session.id });
  if (!replay.replayed) throw new Error('session.retry did not replay the turn');
  const retryEnd = await waitFor('turn.end');
  if (!retryEnd.ok) throw new Error(`retry turn failed: ${retryEnd.error}`);
  if (!events.some(e => e.method === 'assistant.delta')) throw new Error('retry produced no streamed output');

  resetLog();
  await request('prompt', { sessionId: session.id, text: 'Write the approval-gate note.' });
  const writeEnd = await waitFor('turn.end');
  if (!writeEnd.ok) throw new Error(`write turn failed: ${writeEnd.error}`);
  const approval = approvals.find(a => a.params?.tool === 'repo_write_file');
  if (!approval) throw new Error('no approval.request for repo_write_file');
  if (approval.params.dangerous) throw new Error('file write was marked dangerous');
  if (approval.params.args?.path !== '.selftest-tmp.txt') throw new Error('approval path mismatch');
  const writeToolEnd = events.find(e => e.method === 'tool.end' && e.params.name === 'repo_write_file');
  if (!writeToolEnd?.params.diff) throw new Error('write tool returned no diff');

  // The UI sends display-cased labels ("Auto"); the agent must normalize them.
  const autoSession = await request('session.setApproval', { sessionId: session.id, mode: 'Auto' });
  if (autoSession.approvalMode !== 'auto') throw new Error('session approval mode was not set');
  resetLog();
  await request('prompt', { sessionId: session.id, text: 'Run dangerous rm -rf cleanup.' });
  const dangerousEnd = await waitFor('turn.end');
  if (!dangerousEnd.ok) throw new Error(`dangerous turn failed: ${dangerousEnd.error}`);
  const dangerousApproval = approvals.find(a => a.params?.tool === 'repo_shell');
  if (!dangerousApproval?.params.dangerous) throw new Error('dangerous shell command did not ask');
  const shellEnd = events.find(e => e.method === 'tool.end' && e.params.name === 'repo_shell');
  if (!shellEnd?.params.error) throw new Error('denied dangerous command executed');

  const locked = await request('session.setApproval', { sessionId: session.id, mode: 'locked' });
  if (locked.approvalMode !== 'locked') throw new Error('locked approval mode was not set');

  const created = await request('workspace.create', { name: 'Demo Project' });
  if (created.name !== 'Demo Project' || created.cwd !== created.path) throw new Error('project creation failed');
  const listed = await request('workspace.list');
  if (!listed.projects.some((p: any) => p.name === 'Demo Project')) throw new Error('new project missing from list');

  writeFileSync(join(created.path, 'note.txt'), 'Maxx export smoke test\n', 'utf8');
  const zipPath = join(tempHome, 'demo-project.zip');
  const exported = await request('workspace.export', { path: created.path, outputPath: zipPath });
  if (!exported.ok || exported.fileCount < 1 || exported.bytes < 100) throw new Error('ZIP export failed');
  if (readFileSync(zipPath).subarray(0, 2).toString('latin1') !== 'PK') throw new Error('export is not a ZIP');
  await expectReject(
    request('workspace.export', { path: created.path, outputPath: join(created.path, 'inside.zip') }),
    /outside the project/,
  );

  await expectReject(
    request('workspace.delete', { path: created.path, confirm: 'not-the-name' }),
    /exactly/,
  );
  if (!existsSync(created.path)) throw new Error('wrong confirmation still deleted the project');
  const deleted = await request('workspace.delete', { path: created.path, confirm: created.name });
  if (!deleted.ok || existsSync(created.path)) throw new Error('typed-confirm deletion failed');
  if (deleted.cwd !== maxxHome) throw new Error('deleting the active project did not restore MAXX home');
  await expectReject(request('workspace.delete', { path: root, confirm: 'runemaxx' }), /direct child/);

  const secondHome = join(tempHome, 'MAXX-next');
  const moved = await request('config.set', { maxxHome: secondHome });
  if (moved.maxxHome !== secondHome || moved.cwd !== secondHome) throw new Error('MAXX home was not settable');
  const emptyList = await request('workspace.list');
  if (emptyList.projects.length !== 0) throw new Error('new MAXX home was not empty');

  resetLog();
  const started = await request('process.start', {
    command: 'echo runemaxx-process-ok',
    cwd: '.',
    sessionId: session.id,
    name: 'selftest',
    waitForMs: 1000,
  });
  if (!started.id || !started.pid) throw new Error('process.start did not return a process id');
  const processList = await request('process.list', { sessionId: session.id });
  if (!processList.processes?.some((process: any) => process.id === started.id)) {
    throw new Error('process.list did not include the started process');
  }
  const logs = await request('process.logs', { processId: started.id, lines: 20 });
  if (!logs.tail.includes('runemaxx-process-ok')) throw new Error('process.logs did not capture output');
  const stopped = await request('process.stop', { processId: started.id });
  if (stopped.id !== started.id) throw new Error('process.stop returned the wrong process');
  await expectReject(
    request('process.start', {
      command: 'echo listening on http://0.0.0.0:5199',
      cwd: '.',
      sessionId: session.id,
    }),
    /denied process_start|denied/,
  );
  if (!approvals.some(a => a.params?.tool === 'process_start' && a.params.dangerous)) {
    throw new Error('public 0.0.0.0 bind did not open a mandatory approval gate');
  }

  console.log(
    `PASS: ${expectedTools.length} qflow tools, mock turn (${deltas.length} deltas), retry=ok, ` +
    `approval gate=${approval.params.tool}, dangerous gate=${dangerousApproval.params.tool}, mode=locked, ` +
    `SQLite tools, ZIP export + typed delete, project + MAXX home settable, ` +
    `process lifecycle + public-bind gate`,
  );
} catch (error) {
  failed = true;
  console.error('FAIL:', error instanceof Error ? error.message : error);
} finally {
  try {
    await request('shutdown');
  } catch {}
  child.kill();
  await rm(root + '/.selftest-tmp.txt', { force: true });
  await rm(tempHome, { recursive: true, force: true });
}

process.exit(failed ? 1 : 0);
