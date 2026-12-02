/** MaxxUI surface tools: render, update and delete inline agent-generated UI. */
import { ToolSpec } from '@fractal-solutions/qflow/tool-spec';
import { errorMessage } from '../protocol';
import type { ToolContext } from '../tool_support';
import { MAXXUI_CATALOG_ID, MAXXUI_VERSION, UiValidationError, parseUiMessage } from '../ui';

const COMPONENT_HINT = 'Card, Column, Row, Divider, Text, Badge, Stat, KeyValue, Table, Progress, Callout, Chart (line/area/bar/column/donut/sparkline), Tabs, Display, Keypad (number/calculator/letters/direction), Button, TextField, Checkbox, Select, Slider';

function invalid(error: unknown): Error {
  if (error instanceof UiValidationError) {
    return new Error(`Invalid MaxxUI payload: ${error.message}`);
  }
  return new Error(errorMessage(error));
}

function requireRuntime(context: ToolContext): void {
  if (!context.uiMessage) throw new Error('MaxxUI is not available in this runtime.');
}

function sessionIdOf(args: any): string {
  return String(args.sessionId ?? '');
}

function surfaceExists(context: ToolContext, sessionId: string, surfaceId: string): { surfaceId: string; title: string; revision: number } | undefined {
  return context.uiSurface?.(sessionId, surfaceId);
}

export function uiTools(context: ToolContext): ToolSpec[] {
  return [
    new ToolSpec({
      name: 'ui_render',
      description: `Render an inline, interactive MaxxUI surface in the transcript. Use this proactively for procedures, checklists, comparisons, dashboards, data tables, forms, calculators, keypads, and multi-step controls; do not wait for the user to ask for a surface. Components: ${COMPONENT_HINT}. Components may be nested or flat; each needs an id and component (type/kind are accepted and normalized). Use one root component with id "root" or let Maxx wrap the top-level components. Bind values with {"@path":"/key"} into dataModel. Buttons and inputs use {"event":{"name":"action_name","context":{...},"userMessage":"..."}} or a top-level label + action. No HTML, CSS, JavaScript, images, or functions. Tabs items may carry a \"child\" panel id so switching is local; omit the Tabs action when panels exist. Calculator example: [{"id":"display","component":"Display","value":{"@path":"/calc"}},{"id":"pad","component":"Keypad","mode":"calculator","value":{"@path":"/calc"},"action":{"event":{"name":"submit_calc"}}}]. Dashboard example: [{"id":"root","component":"Card","children":[{"id":"title","component":"Text","text":"Verification"},{"id":"trend","component":"Chart","chartType":"area","labels":["Mon","Tue","Wed"],"values":[12,19,15],"height":160},{"id":"run","component":"Button","label":"Run again","action":{"event":{"name":"run_checks"}}}]}]`,
      parameters: {
        type: 'object',
        properties: {
          surfaceId: { type: 'string', description: 'Optional stable id. Generated when omitted.' },
          title: { type: 'string', description: 'Short surface title shown above the result.' },
          components: { type: 'array', items: { type: 'object' }, description: 'Component tree or flat list; nested children are flattened automatically.' },
          dataModel: { type: 'object', description: 'JSON data addressed by @path bindings.' },
        },
        required: ['components'],
      },
      capabilities: ['write'],
      permissions: ['internal'],
      sideEffect: 'write',
      timeoutMs: 15_000,
      execute: async (args: any) => {
        requireRuntime(context);
        const sessionId = sessionIdOf(args);
        const surfaceId = String(args.surfaceId ?? `ui-${crypto.randomUUID().slice(0, 8)}`);
        if (surfaceExists(context, sessionId, surfaceId)) {
          throw new Error(`Surface ${surfaceId} already exists. Use ui_update instead.`);
        }
        const title = typeof args.title === 'string' && args.title.trim() ? args.title.trim() : 'Interactive result';
        const message = {
          version: MAXXUI_VERSION,
          createSurface: {
            surfaceId,
            catalogId: MAXXUI_CATALOG_ID,
            title,
            components: args.components,
            dataModel: args.dataModel ?? args.data ?? {},
          },
        };
        let normalized;
        try {
          normalized = parseUiMessage(message);
        } catch (error) {
          throw invalid(error);
        }
        context.uiMessage!(sessionId, normalized as unknown as Record<string, unknown>);
        const surface = surfaceExists(context, sessionId, surfaceId);
        return {
          ok: true,
          surfaceId,
          revision: surface?.revision ?? 1,
          title: surface?.title ?? title,
        };
      },
    }),

    new ToolSpec({
      name: 'ui_update',
      description: 'Update a live MaxxUI surface. Pass components to replace the component tree, dataModel to replace the data, or dataPath + value to patch one JSON pointer. Use after a tool run changes what a dashboard shows.',
      parameters: {
        type: 'object',
        properties: {
          surfaceId: { type: 'string', description: 'Surface to update.' },
          components: { type: 'array', items: { type: 'object' }, description: 'Replacement component tree or flat list; nested children are flattened automatically.' },
          dataModel: { type: 'object', description: 'Replacement data model.' },
          dataPath: { type: 'string', description: 'JSON pointer such as /checks/0/status.' },
          value: { description: 'Value to set at dataPath.' },
        },
        required: ['surfaceId'],
      },
      capabilities: ['write'],
      permissions: ['internal'],
      sideEffect: 'write',
      timeoutMs: 15_000,
      execute: async (args: any) => {
        requireRuntime(context);
        const sessionId = sessionIdOf(args);
        const surfaceId = String(args.surfaceId ?? '');
        if (!surfaceExists(context, sessionId, surfaceId)) {
          throw new Error(`Unknown surface: ${surfaceId}`);
        }
        const messages: Record<string, unknown>[] = [];
        if (args.components !== undefined) {
          messages.push({ version: MAXXUI_VERSION, updateComponents: { surfaceId, components: args.components } });
        }
        if (args.dataModel !== undefined) {
          messages.push({ version: MAXXUI_VERSION, updateDataModel: { surfaceId, data: args.dataModel } });
        }
        if (args.dataPath !== undefined) {
          if (!Object.prototype.hasOwnProperty.call(args, 'value')) {
            throw new Error('ui_update needs a value alongside dataPath.');
          }
          messages.push({ version: MAXXUI_VERSION, updateDataModel: { surfaceId, path: args.dataPath, value: args.value } });
        }
        if (!messages.length) {
          throw new Error('ui_update needs components, dataModel, or dataPath + value.');
        }
        let normalized: any[];
        try {
          normalized = messages.map(message => parseUiMessage(message));
        } catch (error) {
          throw invalid(error);
        }
        for (const message of normalized) context.uiMessage!(sessionId, message);
        const surface = surfaceExists(context, sessionId, surfaceId);
        return {
          ok: true,
          surfaceId,
          revision: surface?.revision ?? 0,
          updated: messages.length,
        };
      },
    }),

    new ToolSpec({
      name: 'ui_delete',
      description: 'Remove a MaxxUI surface from the transcript when it is no longer useful.',
      parameters: {
        type: 'object',
        properties: {
          surfaceId: { type: 'string', description: 'Surface to remove.' },
        },
        required: ['surfaceId'],
      },
      capabilities: ['write'],
      permissions: ['internal'],
      sideEffect: 'write',
      timeoutMs: 15_000,
      execute: async (args: any) => {
        requireRuntime(context);
        const sessionId = sessionIdOf(args);
        const surfaceId = String(args.surfaceId ?? '');
        if (!surfaceExists(context, sessionId, surfaceId)) {
          throw new Error(`Unknown surface: ${surfaceId}`);
        }
        const message = { version: MAXXUI_VERSION, deleteSurface: { surfaceId } };
        let normalized;
        try {
          normalized = parseUiMessage(message);
        } catch (error) {
          throw invalid(error);
        }
        context.uiMessage!(sessionId, normalized as unknown as Record<string, unknown>);
        return { ok: true, surfaceId, deleted: true };
      },
    }),
  ];
}
