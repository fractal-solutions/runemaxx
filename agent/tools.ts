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
import { processTools } from './tools/processes';
import { repoTools } from './tools/repo';
import { webTools } from './tools/web';
import { toolContext, type ToolDeps } from './tool_support';

export * from './tool_support';

export function createToolRegistry(deps: ToolDeps): ToolRegistry {
  const context = toolContext(deps);
  const tools = [
    ...repoTools(context),
    ...webTools(context),
    ...databaseTools(context),
    ...browserTools(context),
    ...extraTools(context),
    ...processTools(context),
  ];

  return new ToolRegistry({
    tools,
    grantedCapabilities: ['read', 'write', 'execute', 'network', 'browser'],
    grantedPermissions: ['public', 'internal'],
  });
}
