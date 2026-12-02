/**
 * qflow ToolSpec/ToolRegistry for the coding agent. One tool contract drives
 * the LLM tool schemas, the approval policy, and (later) the MCP surface.
 *
 * Tool families live in ./tools/*; this module only composes the registry.
 */
import { ToolRegistry } from '@fractal-solutions/qflow/tool-spec';
import { browserTools } from './tools/browser';
import { databaseTools } from './tools/database';
import { extraTools } from './tools/extras';
import { extractTools } from './tools/extract';
import { httpTools } from './tools/http';
import { pdfTools } from './tools/pdf';
import { processTools } from './tools/processes';
import { repoTools } from './tools/repo';
import { spreadsheetTools } from './tools/spreadsheet';
import { uiTools } from './tools/ui';
import { webTools } from './tools/web';
import { toolContext, type ToolDeps } from './tool_support';

export * from './tool_support';

export function createToolRegistry(deps: ToolDeps): ToolRegistry {
  const context = toolContext(deps);
  const tools = [
    ...repoTools(context),
    ...webTools(context),
    ...httpTools(context),
    ...extractTools(),
    ...spreadsheetTools(context),
    ...pdfTools(context),
    ...databaseTools(context),
    ...browserTools(context),
    ...extraTools(context),
    ...processTools(context),
    ...uiTools(context),
  ];

  return new ToolRegistry({
    tools,
    grantedCapabilities: ['read', 'write', 'execute', 'network', 'browser'],
    grantedPermissions: ['public', 'internal'],
  });
}
