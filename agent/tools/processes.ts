/** qflow tools for long-running commands the agent still owns after the turn ends. */
import { ToolSpec } from '@fractal-solutions/qflow/tool-spec';
import { positiveInt, type ToolContext } from '../tool_support';

export function processTools(context: ToolContext): ToolSpec[] {
  return [
    new ToolSpec({
      name: 'process_start',
      description: 'Start a background process (dev server, watcher, tunnel) and return a processId immediately. Output and detected URLs arrive as events.',
      parameters: {
        type: 'object',
        properties: {
          command: { type: 'string', description: 'Command to start in the background.' },
          cwd: { type: 'string', description: 'Workspace-relative directory (default project root).' },
          name: { type: 'string', description: 'Short label for the running processes panel.' },
          env: { type: 'object', description: 'Extra environment variables for this process.' },
          waitForMs: { type: 'number', description: 'Optional 0–30000 ms to capture early output before returning.' },
        },
        required: ['command'],
      },
      capabilities: ['execute'],
      permissions: ['internal'],
      sideEffect: 'write',
      timeoutMs: 0,
      execute: async args => context.processes.start({
        command: String(args.command ?? ''),
        cwd: String(args.cwd ?? '.'),
        sessionId: String(args.sessionId ?? ''),
        name: args.name === undefined ? undefined : String(args.name),
        env: args.env && typeof args.env === 'object' ? args.env as Record<string, unknown> : {},
        waitForMs: args.waitForMs === undefined ? undefined : positiveInt(args.waitForMs, 0, 30_000),
      }, context),
    }),

    new ToolSpec({
      name: 'process_list',
      description: 'List background processes owned by this session, including ports/URLs, PIDs and status.',
      parameters: {
        type: 'object',
        properties: {
          all: { type: 'boolean', description: 'Include processes started by other sessions (default false).' },
        },
        required: [],
      },
      capabilities: ['read'],
      sideEffect: 'read',
      timeoutMs: 30_000,
      execute: async args => ({
        count: context.processes.list(args.all === true ? undefined : String(args.sessionId ?? '')).length,
        processes: context.processes.list(args.all === true ? undefined : String(args.sessionId ?? '')),
      }),
    }),

    new ToolSpec({
      name: 'process_logs',
      description: 'Read the recent output tail of a background process.',
      parameters: {
        type: 'object',
        properties: {
          processId: { type: 'string', description: 'Process id from process_start or process_list.' },
          lines: { type: 'number', description: 'Number of lines to return (default 120, max 1000).' },
        },
        required: ['processId'],
      },
      capabilities: ['read'],
      sideEffect: 'read',
      timeoutMs: 30_000,
      execute: async args => context.processes.logs(String(args.processId ?? ''), Number(args.lines ?? 120)),
    }),

    new ToolSpec({
      name: 'process_wait',
      description: 'Wait for a background process to exit, up to a bounded timeout.',
      parameters: {
        type: 'object',
        properties: {
          processId: { type: 'string', description: 'Process id to wait for.' },
          timeoutMs: { type: 'number', description: 'Maximum wait in milliseconds (default 30000).' },
        },
        required: ['processId'],
      },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async (args, ctx) => context.processes.wait(
        String(args.processId ?? ''),
        Number(args.timeoutMs ?? 30_000),
        ctx?.signal,
      ),
    }),

    new ToolSpec({
      name: 'process_stop',
      description: 'Stop a background process and its child processes.',
      parameters: {
        type: 'object',
        properties: {
          processId: { type: 'string', description: 'Process id to stop.' },
        },
        required: ['processId'],
      },
      capabilities: ['execute'],
      permissions: ['internal'],
      sideEffect: 'write',
      timeoutMs: 30_000,
      execute: async args => {
        const id = String(args.processId ?? '');
        const process = context.processes.get(id);
        const preview = `Stop ${process.command}\nPID ${process.pid}`;
        await context.approve('process_stop', { processId: id }, 'Stop background process', preview, {
          key: id,
        });
        return context.processes.stop(id);
      },
    }),

    new ToolSpec({
      name: 'process_restart',
      description: 'Stop and start a background process again with its original command and environment.',
      parameters: {
        type: 'object',
        properties: {
          processId: { type: 'string', description: 'Process id to restart.' },
        },
        required: ['processId'],
      },
      capabilities: ['execute'],
      permissions: ['internal'],
      sideEffect: 'write',
      timeoutMs: 0,
      execute: async args => {
        const id = String(args.processId ?? '');
        const process = context.processes.get(id);
        const preview = `Restart ${process.command}\nPID ${process.pid}`;
        await context.approve('process_restart', { processId: id }, 'Restart background process', preview, {
          key: id,
        });
        return context.processes.restart(id, context);
      },
    }),
  ];
}
