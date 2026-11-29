/** Favorite meta tools: verify_change and checkpoint. */
import { promises as fs } from 'node:fs';
import path from 'node:path';
import { ToolSpec } from '@fractal-solutions/qflow/tool-spec';
import {
  clip,
  commandTimeout,
  countDiagnostics,
  isDangerousCommand,
  positiveInt,
  relativePath,
  resolvePath,
  runCommand,
  shellQuote,
  type ToolContext,
} from '../tool_support';

function exitCode(output: string): number {
  const match = output.match(/\[exit (\d+)\]\s*$/);
  return match ? Number(match[1]) : 0;
}

async function checkCommands(context: ToolContext, workdir: string, task?: string): Promise<string[]> {
  const commands: string[] = [];
  let manager = 'npm';
  for (const file of ['bun.lockb', 'bun.lock']) {
    try {
      await fs.stat(path.join(workdir, file));
      manager = 'bun';
      break;
    } catch { /* keep looking */ }
  }
  if (task) commands.push(`${manager} run ${shellQuote(task)}`);
  let scripts: Record<string, string> = {};
  try {
    const parsed = JSON.parse(await fs.readFile(path.join(workdir, 'package.json'), 'utf8'));
    scripts = parsed?.scripts ?? {};
  } catch { /* no package.json */ }
  if (!task) {
    for (const name of ['typecheck', 'check', 'lint']) {
      if (scripts[name]) commands.push(`${manager} run ${shellQuote(name)}`);
    }
  }
  commands.push('git diff --check');
  commands.push('git status --short');
  return commands;
}

export function extraTools(context: ToolContext): ToolSpec[] {
  return [
    new ToolSpec({
      name: 'verify_change',
      description: 'Verify current work: diff check, git status, project checks and an optional task, with a compact verdict.',
      parameters: {
        type: 'object',
        properties: {
          task: { type: 'string', description: 'Optional package script to run as the final check.' },
          cwd: { type: 'string', description: 'Optional workspace subdirectory.' },
          timeoutMs: { type: 'number', description: 'Per-command timeout (default 120000).' },
        },
        required: [],
      },
      capabilities: ['execute'],
      permissions: ['internal'],
      sideEffect: 'write',
      timeoutMs: 300000,
      execute: async ({ task, cwd: input, timeoutMs }, ctx: any) => {
        const root = context.config().cwd;
        const workdir = resolvePath(root, String(input ?? '.'));
        const commands = await checkCommands(context, workdir, task ? String(task) : undefined);
        const preview = commands.join('\n');
        const dangerous = commands.some(command => isDangerousCommand(command));
        await context.approve('verify_change', { task: task ?? null }, 'Verify current changes', preview, {
          dangerous,
          key: `${relativePath(root, workdir)}:${preview.toLowerCase()}`,
        });
        const results: any[] = [];
        let ok = true;
        for (const command of commands) {
          const output = await runCommand(command, workdir, commandTimeout(context, timeoutMs), ctx?.signal);
          const code = exitCode(output);
          if (code !== 0) ok = false;
          results.push({ command, exitCode: code, ok: code === 0, output: clip(output, 4000) });
        }
        const combined = results.map(result => result.output).join('\n');
        return {
          ok,
          verdict: ok ? 'Verified: all configured checks passed.' : 'Not verified: at least one check failed.',
          cwd: relativePath(root, workdir),
          checks: results,
          ...countDiagnostics(combined),
        };
      },
    }),

    new ToolSpec({
      name: 'checkpoint',
      description: 'Save, list, load or restore a named snapshot of the current session transcript and git state.',
      parameters: {
        type: 'object',
        properties: {
          action: { type: 'string', enum: ['save', 'list', 'load', 'restore'], description: 'Checkpoint action (default save).' },
          name: { type: 'string', description: 'Checkpoint name; auto-generated when omitted.' },
          note: { type: 'string', description: 'Optional note stored with the checkpoint.' },
        },
        required: [],
      },
      capabilities: ['write'],
      permissions: ['internal'],
      sideEffect: 'write',
      execute: async (args: any) => {
        const action = String(args.action ?? 'save');
        const sessionId = String(args.sessionId ?? '');
        const directory = path.join(context.config().maxxHome, '.runemaxx', 'checkpoints', sessionId.replace(/[^a-zA-Z0-9_-]/g, '_') || 'default');
        const cleanName = (String(args.name ?? '').trim().replace(/[^a-zA-Z0-9._-]/g, '-') || `checkpoint-${Date.now()}`).slice(0, 80);
        const target = path.join(directory, `${cleanName}.json`);

        if (action === 'list') {
          let files: string[] = [];
          try {
            files = (await fs.readdir(directory)).filter(file => file.endsWith('.json')).sort();
          } catch { /* none yet */ }
          const items = [];
          for (const file of files) {
            try {
              const parsed = JSON.parse(await fs.readFile(path.join(directory, file), 'utf8'));
              items.push({ name: parsed.name ?? file.replace(/\.json$/, ''), createdAt: parsed.createdAt, note: parsed.note ?? '' });
            } catch { items.push({ name: file.replace(/\.json$/, ''), note: '' }); }
          }
          return { ok: true, action, count: items.length, checkpoints: items };
        }

        if (action === 'load') {
          const raw = await fs.readFile(target, 'utf8').catch(() => '');
          if (!raw) throw new Error(`Checkpoint not found: ${cleanName}`);
          const parsed = JSON.parse(raw);
          return {
            ok: true,
            action,
            name: parsed.name ?? cleanName,
            createdAt: parsed.createdAt,
            note: parsed.note ?? '',
            messages: parsed.snapshot?.display?.length ?? 0,
            llmMessages: parsed.snapshot?.llmMessages?.length ?? 0,
            preview: clip(String(parsed.snapshot?.display?.at(-1)?.text ?? ''), 1000),
          };
        }

        if (action === 'restore') {
          const raw = await fs.readFile(target, 'utf8').catch(() => '');
          if (!raw) throw new Error(`Checkpoint not found: ${cleanName}`);
          const parsed = JSON.parse(raw);
          if (!context.restoreSession) throw new Error('This agent build cannot restore checkpoints.');
          context.restoreSession(sessionId, {
            llmMessages: parsed.snapshot?.llmMessages ?? [],
            display: parsed.snapshot?.display ?? [],
          });
          context.notify('checkpoint.restored', { sessionId, name: cleanName });
          return { ok: true, action, name: cleanName, restored: true };
        }

        if (action !== 'save') throw new Error(`Unknown checkpoint action: ${action}`);
        const snapshot = context.snapshotSession?.(sessionId) ?? { llmMessages: [], display: [] };
        const cwd = context.config().cwd;
        const payload = {
          name: cleanName,
          note: String(args.note ?? ''),
          createdAt: new Date().toISOString(),
          cwd: relativePath(context.config().maxxHome, cwd),
          snapshot,
          git: {
            status: await runCommand('git status --short', cwd, 10_000),
            diff: await runCommand('git diff --stat', cwd, 10_000),
          },
        };
        await fs.mkdir(directory, { recursive: true });
        await fs.writeFile(target, `${JSON.stringify(payload, null, 2)}\n`, 'utf8');
        context.notify('checkpoint.saved', { sessionId, name: cleanName });
        return {
          ok: true,
          action,
          name: cleanName,
          messages: snapshot.display.length,
          llmMessages: snapshot.llmMessages.length,
          path: path.join('.runemaxx', 'checkpoints', path.basename(directory), `${cleanName}.json`),
        };
      },
    }),
  ];
}
