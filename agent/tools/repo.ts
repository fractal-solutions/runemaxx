/** Repository inspection, editing, git, task and planning tools (qflow ToolSpecs). */
import { promises as fs } from 'node:fs';
import path from 'node:path';
import { ToolSpec } from '@fractal-solutions/qflow/tool-spec';
import {
  clip,
  commandTimeout,
  countDiagnostics,
  isDangerousCommand,
  matchesGlob,
  positiveInt,
  readMaybe,
  relativePath,
  resolvePath,
  runCommand,
  shellQuote,
  walkFiles,
  type ToolContext,
} from '../tool_support';

const MAX_SEARCH_RESULTS = 200;
const MAX_FILE_BYTES = 400_000;

function exitCode(output: string): number {
  const match = output.match(/\[exit (\d+)\]\s*$/);
  return match ? Number(match[1]) : 0;
}

async function statKind(target: string): Promise<'file' | 'directory' | 'symlink' | 'missing'> {
  try {
    const stat = await fs.lstat(target);
    if (stat.isSymbolicLink()) return 'symlink';
    return stat.isDirectory() ? 'directory' : 'file';
  } catch {
    return 'missing';
  }
}

async function packageScripts(cwd: string): Promise<Record<string, string>> {
  try {
    const parsed = JSON.parse(await fs.readFile(path.join(cwd, 'package.json'), 'utf8'));
    return parsed?.scripts && typeof parsed.scripts === 'object' ? parsed.scripts : {};
  } catch {
    return {};
  }
}

async function projectManager(cwd: string): Promise<string> {
  for (const file of ['bun.lockb', 'bun.lock']) {
    if (await statKind(path.join(cwd, file)) !== 'missing') return 'bun';
  }
  return 'npm';
}

function planPath(context: ToolContext, sessionId: string): string {
  const safe = sessionId.replace(/[^a-zA-Z0-9_-]/g, '_') || 'default';
  return path.join(context.config().maxxHome, '.runemaxx', 'plans', `${safe}.md`);
}

export function repoTools(context: ToolContext): ToolSpec[] {
  const config = context.config;

  return [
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
          entries: entries.map(entry => `${entry.isDirectory() ? 'dir ' : 'file'} ${entry.name}`).slice(0, 300),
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
          for (let i = 0; i < lines.length && hits.length < MAX_SEARCH_RESULTS; i += 1) {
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
      name: 'repo_glob',
      description: 'Find files by glob pattern (*, **, ?, [abc], {ts,tsx}) inside the workspace.',
      parameters: {
        type: 'object',
        properties: {
          pattern: { type: 'string', description: 'Forward-slash glob, for example "agent/**/*.ts".' },
          path: { type: 'string', description: 'Optional subdirectory to search.' },
          limit: { type: 'number', description: 'Maximum paths returned (default 300).' },
        },
        required: ['pattern'],
      },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async ({ pattern, path: input, limit }) => {
        const cwd = config().cwd;
        const target = resolvePath(cwd, String(input ?? '.'));
        const cap = positiveInt(limit, 300, 2000);
        const files = await walkFiles(target);
        const matches: string[] = [];
        for (const file of files) {
          const within = relativePath(target, file);
          if (!matchesGlob(within, String(pattern))) continue;
          matches.push(relativePath(cwd, file));
          if (matches.length >= cap) break;
        }
        return { pattern, path: relativePath(cwd, target), count: matches.length, files: matches };
      },
    }),

    new ToolSpec({
      name: 'repo_grep',
      description: 'Regex or literal content search with file glob, line context and bounded results.',
      parameters: {
        type: 'object',
        properties: {
          pattern: { type: 'string', description: 'Text or regular expression to find.' },
          regex: { type: 'boolean', description: 'Treat pattern as a regular expression (default true).' },
          path: { type: 'string', description: 'Optional subdirectory to search.' },
          glob: { type: 'string', description: 'Optional file glob such as "*.ts" or "**/*.rs".' },
          context: { type: 'number', description: 'Context lines before and after each hit (default 0).' },
          limit: { type: 'number', description: 'Maximum hits (default 100).' },
        },
        required: ['pattern'],
      },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async ({ pattern, regex, path: input, glob, context, limit }) => {
        const cwd = config().cwd;
        const target = resolvePath(cwd, String(input ?? '.'));
        const text = String(pattern);
        if (!text) throw new Error('Grep pattern cannot be empty.');
        const useRegex = regex !== false;
        let matcher: (line: string) => boolean;
        try {
          const expression = new RegExp(text, useRegex ? 'i' : '');
          matcher = line => expression.test(line);
        } catch (error) {
          throw new Error(`Invalid grep pattern: ${error instanceof Error ? error.message : String(error)}`);
        }
        const before = Math.min(10, positiveInt(context ?? 0, 0, 10));
        const cap = positiveInt(limit, 100, MAX_SEARCH_RESULTS);
        const hits: any[] = [];
        for (const file of await walkFiles(target)) {
          const rel = relativePath(target, file);
          if (glob && !matchesGlob(rel, String(glob))) continue;
          const content = await readMaybe(file);
          if (content.includes('\0')) continue;
          const lines = content.split(/\r?\n/);
          for (let i = 0; i < lines.length && hits.length < cap; i += 1) {
            if (!matcher(lines[i])) continue;
            hits.push({
              path: relativePath(cwd, file),
              line: i + 1,
              text: lines[i].trim().slice(0, 240),
              context: before
                ? lines.slice(Math.max(0, i - before), i + before + 1).map((value, offset) => `${Math.max(1, i - before + offset + 1)}: ${value.trim().slice(0, 200)}`)
                : undefined,
            });
          }
          if (hits.length >= cap) break;
        }
        return { pattern: text, regex: useRegex, count: hits.length, hits };
      },
    }),

    new ToolSpec({
      name: 'repo_read_many',
      description: 'Read several workspace files in one call with a total byte cap.',
      parameters: {
        type: 'object',
        properties: {
          paths: { type: 'array', description: 'Relative paths to read.' },
          maxBytes: { type: 'number', description: 'Total output cap (default 400000).' },
        },
        required: ['paths'],
      },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async ({ paths, maxBytes }) => {
        if (!Array.isArray(paths) || !paths.length) throw new Error('paths must be a non-empty array.');
        const cwd = config().cwd;
        const cap = positiveInt(maxBytes, MAX_FILE_BYTES, 2_000_000);
        const files: any[] = [];
        let used = 0;
        let omitted = 0;
        for (const item of paths.slice(0, 100)) {
          const input = String(item);
          const target = resolvePath(cwd, input);
          const rel = relativePath(cwd, target);
          const content = await readMaybe(target);
          const bytes = Buffer.byteLength(content);
          if (bytes === 0 && await statKind(target) === 'missing') {
            files.push({ path: rel, error: 'File not found' });
            continue;
          }
          if (used + bytes > cap) {
            omitted += 1;
            continue;
          }
          used += bytes;
          files.push({ path: rel, bytes, content: clip(content, Math.min(bytes, 60_000)) });
        }
        return { count: files.length, omitted, bytes: used, files };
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
        await context.approve('repo_write_file', { path: String(input) }, `Write ${relativePath(cwd, target)}`,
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
        await context.approve('repo_edit_file', { path: String(input) }, `Edit ${relativePath(cwd, target)}`,
          `${relativePath(cwd, target)} — replace ${from.length} chars with ${to.length}`);
        await fs.writeFile(target, after, 'utf8');
        return { ok: true, path: relativePath(cwd, target), diff: { path: relativePath(cwd, target), before, after } };
      },
    }),

    new ToolSpec({
      name: 'repo_patch',
      description: 'Apply several exact text replacements atomically, or preview them with dry_run.',
      parameters: {
        type: 'object',
        properties: {
          edits: {
            type: 'array',
            description: 'Array of { path, old_text, new_text } objects.',
          },
          dry_run: { type: 'boolean', description: 'Preview without writing (default false).' },
        },
        required: ['edits'],
      },
      capabilities: ['write'],
      permissions: ['internal'],
      sideEffect: 'write',
      execute: async ({ edits, dry_run }) => {
        if (!Array.isArray(edits) || !edits.length) throw new Error('edits must be a non-empty array.');
        const cwd = config().cwd;
        const changes: any[] = [];
        for (const raw of edits.slice(0, 100)) {
          const item = raw as any;
          const input = String(item.path ?? '');
          const target = resolvePath(cwd, input);
          const rel = relativePath(cwd, target);
          const before = await readMaybe(target);
          const from = String(item.old_text ?? '');
          const to = String(item.new_text ?? '');
          if (!from) throw new Error(`Empty old_text for ${rel}.`);
          if (!before.includes(from)) throw new Error(`old_text not found in ${rel}.`);
          const after = before.replace(from, to);
          changes.push({ path: rel, target, before, after });
        }
        const preview = changes.map(change => `${change.path} (−${change.before.length} +${change.after.length})`).join('\n');
        if (dry_run === true) {
          return {
            ok: true,
            dryRun: true,
            count: changes.length,
            changes: changes.map(({ path: rel, before, after }) => ({ path: rel, before: clip(before, 4000), after: clip(after, 4000) })),
          };
        }
        await context.approve('repo_patch', { edits }, `Patch ${changes.length} file${changes.length === 1 ? '' : 's'}`, preview, {
          key: changes.map(change => change.path).join(','),
        });
        for (const change of changes) await fs.writeFile(change.target, change.after, 'utf8');
        return {
          ok: true,
          count: changes.length,
          paths: changes.map(change => change.path),
          diff: { path: changes[0].path, before: changes[0].before, after: changes[0].after },
          changes: changes.map(({ path: rel, before, after }) => ({ path: rel, before: clip(before, 4000), after: clip(after, 4000) })),
        };
      },
    }),

    new ToolSpec({
      name: 'repo_move',
      description: 'Move or rename a file or directory inside the workspace. Requires approval.',
      parameters: {
        type: 'object',
        properties: {
          from: { type: 'string', description: 'Relative source path.' },
          to: { type: 'string', description: 'Relative destination path.' },
          overwrite: { type: 'boolean', description: 'Allow replacing an existing destination (default false).' },
        },
        required: ['from', 'to'],
      },
      capabilities: ['write'],
      permissions: ['internal'],
      sideEffect: 'write',
      execute: async ({ from, to, overwrite }) => {
        const cwd = config().cwd;
        const source = resolvePath(cwd, String(from));
        const destination = resolvePath(cwd, String(to));
        if (source === destination) throw new Error('Source and destination are the same path.');
        if (await statKind(source) === 'missing') throw new Error(`Source not found: ${relativePath(cwd, source)}`);
        const existing = await statKind(destination);
        if (existing !== 'missing' && overwrite !== true) throw new Error(`Destination already exists: ${relativePath(cwd, destination)}`);
        await context.approve('repo_move', { path: String(from), to: String(to) }, `Move ${relativePath(cwd, source)}`,
          `${relativePath(cwd, source)} → ${relativePath(cwd, destination)}${existing !== 'missing' ? ' (replace)' : ''}`);
        await fs.mkdir(path.dirname(destination), { recursive: true });
        if (existing !== 'missing') await fs.rm(destination, { recursive: true, force: true });
        await fs.rename(source, destination);
        return { ok: true, from: relativePath(cwd, source), to: relativePath(cwd, destination), replaced: existing !== 'missing' };
      },
    }),

    new ToolSpec({
      name: 'repo_delete',
      description: 'Delete a file or directory inside the workspace. Always requires approval; the workspace root cannot be deleted.',
      parameters: {
        type: 'object',
        properties: {
          path: { type: 'string', description: 'Relative path to delete.' },
          recursive: { type: 'boolean', description: 'Required for directories (default false).' },
        },
        required: ['path'],
      },
      capabilities: ['write'],
      permissions: ['internal'],
      sideEffect: 'write',
      timeoutMs: 15000,
      execute: async ({ path: input, recursive }) => {
        const cwd = config().cwd;
        const target = resolvePath(cwd, String(input));
        const rel = relativePath(cwd, target);
        if (target === path.resolve(cwd)) throw new Error('Cannot delete the workspace root.');
        const kind = await statKind(target);
        if (kind === 'missing') throw new Error(`Path not found: ${rel}`);
        if (kind === 'directory' && recursive !== true) throw new Error(`${rel} is a directory; set recursive: true.`);
        let detail = `${kind} ${rel}`;
        if (kind === 'directory') detail += ` (${(await walkFiles(target, 5000)).length} files)`;
        await context.approve('repo_delete', { path: String(input), recursive }, `Delete ${rel}`, detail, {
          dangerous: true,
          key: `${rel}:${kind}:${recursive === true}`,
        });
        await fs.rm(target, { recursive: kind === 'directory', force: true });
        return { ok: true, deleted: rel, kind };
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
      execute: async ({ command }, ctx: any) => {
        const value = String(command);
        const dangerous = isDangerousCommand(value);
        await context.approve('repo_shell', { command: value }, dangerous ? 'Dangerous shell command' : 'Run shell command', value, {
          dangerous,
        });
        return { command: value, output: await runCommand(value, config().cwd, commandTimeout(context, undefined), ctx?.signal) };
      },
    }),

    new ToolSpec({
      name: 'task_run',
      description: 'Run a package script by name (for example test, check, lint or build) with optional arguments.',
      parameters: {
        type: 'object',
        properties: {
          task: { type: 'string', description: 'package.json script name.' },
          args: { type: 'array', description: 'Arguments appended to the script.' },
          cwd: { type: 'string', description: 'Optional subdirectory containing package.json.' },
          timeoutMs: { type: 'number', description: 'Command timeout in milliseconds (default 120000).' },
        },
        required: ['task'],
      },
      capabilities: ['execute'],
      permissions: ['internal'],
      sideEffect: 'write',
      timeoutMs: 130000,
      execute: async ({ task, args, cwd: input, timeoutMs }, ctx: any) => {
        const root = config().cwd;
        const workdir = resolvePath(root, String(input ?? '.'));
        const name = String(task).trim();
        if (!name) throw new Error('task cannot be empty.');
        const manager = await projectManager(workdir);
        const extra = Array.isArray(args) ? args.map(value => shellQuote(String(value))).join(' ') : '';
        const command = `${manager} run ${shellQuote(name)}${extra ? ` ${extra}` : ''}`;
        const dangerous = isDangerousCommand(command);
        await context.approve('task_run', { task: name, args: args ?? [] }, `Run task ${name}`, `${command} (in ${relativePath(root, workdir)})`, {
          dangerous,
          key: `${relativePath(root, workdir)}:${command.toLowerCase()}`,
        });
        const output = await runCommand(command, workdir, commandTimeout(context, timeoutMs), ctx?.signal);
        return { task: name, command, cwd: relativePath(root, workdir), output, exitCode: exitCode(output), ok: exitCode(output) === 0 };
      },
    }),

    new ToolSpec({
      name: 'code_diagnostics',
      description: 'Run typecheck/lint scripts (or a custom command) and count errors and warnings.',
      parameters: {
        type: 'object',
        properties: {
          command: { type: 'string', description: 'Optional command to run instead of inferred project checks.' },
          cwd: { type: 'string', description: 'Optional subdirectory to check.' },
          timeoutMs: { type: 'number', description: 'Command timeout in milliseconds (default 120000).' },
        },
        required: [],
      },
      capabilities: ['execute'],
      permissions: ['internal'],
      sideEffect: 'write',
      timeoutMs: 130000,
      execute: async ({ command, cwd: input, timeoutMs }, ctx: any) => {
        const root = config().cwd;
        const workdir = resolvePath(root, String(input ?? '.'));
        const scripts = await packageScripts(workdir);
        const manager = await projectManager(workdir);
        const commands = command
          ? [String(command)]
          : ['typecheck', 'check', 'lint'].filter(name => scripts[name]).map(name => `${manager} run ${shellQuote(name)}`);
        if (!commands.length) commands.push('git diff --check');
        const preview = commands.join('\n');
        const dangerous = commands.some(value => isDangerousCommand(value));
        await context.approve('code_diagnostics', { command: command ?? commands }, `Run diagnostics`, preview, {
          dangerous,
          key: `${relativePath(root, workdir)}:${preview.toLowerCase()}`,
        });
        const outputs: string[] = [];
        let ok = true;
        for (const value of commands) {
          const output = await runCommand(value, workdir, commandTimeout(context, timeoutMs), ctx?.signal);
          outputs.push(`$ ${value}\n${output}`);
          if (exitCode(output) !== 0) ok = false;
        }
        const combined = outputs.join('\n\n');
        return { commands, output: clip(combined), ...countDiagnostics(combined), ok };
      },
    }),

    new ToolSpec({
      name: 'repo_git_status',
      description: 'Show git status --short for the workspace.',
      parameters: { type: 'object', properties: {}, required: [] },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async () => ({ output: await runCommand('git status --short', config().cwd, commandTimeout(context, undefined)) }),
    }),

    new ToolSpec({
      name: 'repo_git_diff',
      description: 'Show git diff for tracked and untracked files.',
      parameters: { type: 'object', properties: {}, required: [] },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async () => ({ output: await runCommand('git diff --stat && git diff', config().cwd, commandTimeout(context, undefined)) }),
    }),

    new ToolSpec({
      name: 'git_log',
      description: 'Show a bounded recent git log, optionally for a branch or path.',
      parameters: {
        type: 'object',
        properties: {
          limit: { type: 'number', description: 'Number of commits (default 20).' },
          branch: { type: 'string', description: 'Optional branch or revision.' },
          path: { type: 'string', description: 'Optional workspace-relative path filter.' },
        },
        required: [],
      },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async ({ limit, branch, path: input }) => {
        const cwd = config().cwd;
        const count = positiveInt(limit, 20, 200);
        const parts = ['git', 'log', '--oneline', '--decorate', `--max-count=${count}`];
        if (branch) parts.push(shellQuote(String(branch)));
        if (input) {
          resolvePath(cwd, String(input));
          parts.push('--', shellQuote(relativePath(cwd, resolvePath(cwd, String(input)))));
        }
        const command = parts.join(' ');
        return { command, output: await runCommand(command, cwd, commandTimeout(context, undefined)) };
      },
    }),

    new ToolSpec({
      name: 'plan_update',
      description: 'Save or inspect the current session plan in the MAXX home folder.',
      parameters: {
        type: 'object',
        properties: {
          action: { type: 'string', enum: ['save', 'load', 'clear'], description: 'Save, load or clear the plan (default save).' },
          title: { type: 'string', description: 'Short plan title.' },
          steps: { type: 'array', description: 'Steps as strings or { text, status } objects.' },
          markdown: { type: 'string', description: 'Optional full markdown body instead of steps.' },
        },
        required: [],
      },
      capabilities: ['write'],
      permissions: ['internal'],
      sideEffect: 'write',
      execute: async (args: any, ctx: any) => {
        const { action, title, steps, markdown } = args;
        const sessionId = String(args.sessionId ?? ctx?.shared?.sessionId ?? '');
        const target = planPath(context, sessionId);
        const verb = String(action ?? 'save');
        if (verb === 'load') {
          const content = await readMaybe(target);
          return { ok: true, action: 'load', plan: content || '(no saved plan)', path: path.basename(target) };
        }
        if (verb === 'clear') {
          await fs.rm(target, { force: true });
          context.notify('plan.updated', { sessionId, cleared: true });
          return { ok: true, action: 'clear', path: path.basename(target) };
        }
        let body = String(markdown ?? '').trim();
        if (!body) {
          const lines = ['# ' + (String(title ?? 'Plan').trim() || 'Plan'), ''];
          for (const raw of Array.isArray(steps) ? steps : []) {
            const item = raw as any;
            const text = typeof item === 'string' ? item : String(item?.text ?? '');
            const status = typeof item === 'object' && item?.status ? String(item.status) : 'todo';
            if (text) lines.push(`- [${status === 'done' ? 'x' : ' '}] ${text}${status && status !== 'done' ? ` (${status})` : ''}`);
          }
          if (lines.length === 2) lines.push('- [ ] (no steps yet)');
          body = lines.join('\n');
        }
        await fs.mkdir(path.dirname(target), { recursive: true });
        await fs.writeFile(target, `${body}\n`, 'utf8');
        context.notify('plan.updated', { sessionId, path: path.basename(target) });
        return { ok: true, action: 'save', path: path.basename(target), plan: body };
      },
    }),
  ];
}
