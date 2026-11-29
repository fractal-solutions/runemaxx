/** Structured HTTP/API requests with Maxx approvals and bounded output. */
import { ToolSpec } from '@fractal-solutions/qflow/tool-spec';
import { clip, type ToolContext } from '../tool_support';

function normalizeHeaders(input: unknown): Record<string, string> {
  if (!input || typeof input !== 'object' || Array.isArray(input)) return {};
  const headers: Record<string, string> = {};
  for (const [k, v] of Object.entries(input as Record<string, unknown>)) {
    if (v === undefined || v === null) continue;
    headers[String(k)] = String(v);
  }
  return headers;
}

async function readBody(response: Response, maxChars: number): Promise<{ body: unknown; text: string; truncated: boolean }> {
  const contentType = response.headers.get('content-type') || '';
  const raw = await response.text();
  const truncated = raw.length > maxChars;
  const text = clip(raw, maxChars);
  if (contentType.includes('json')) {
    try { return { body: JSON.parse(raw), text, truncated }; } catch { /* fall through */ }
  }
  return { body: text, text, truncated };
}

export function httpTools(context: ToolContext): ToolSpec[] {
  return [
    new ToolSpec({
      name: 'http_request',
      description: 'Make a structured HTTP request (GET/POST/PUT/PATCH/DELETE) with headers, auth, JSON/body, timeout, and bounded response. Use for API calls; prefer web_fetch for simple page reads.',
      parameters: {
        type: 'object',
        properties: {
          url: { type: 'string', description: 'Absolute http(s) URL.' },
          method: { type: 'string', enum: ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS'], description: 'HTTP method (default GET).' },
          headers: { type: 'object', description: 'Request headers as key/value strings.' },
          body: { description: 'Request body. Objects are sent as JSON; strings sent as-is.' },
          json: { description: 'JSON body (convenience). Sets Content-Type to application/json unless provided.' },
          auth: {
            type: 'object',
            properties: {
              type: { type: 'string', enum: ['bearer', 'basic'] },
              token: { type: 'string' },
              username: { type: 'string' },
              password: { type: 'string' },
            },
            description: 'Optional auth helper.',
          },
          timeoutMs: { type: 'number', description: 'Request timeout in ms (default from web timeout setting).' },
          maxChars: { type: 'number', description: 'Max response characters returned (default 12000, max 60000).' },
        },
        required: ['url'],
      },
      capabilities: ['network'],
      permissions: ['public'],
      sideEffect: 'write',
      timeoutMs: 120000,
      execute: async ({ url, method, headers, body, json, auth, timeoutMs, maxChars }, ctx: any) => {
        const value = String(url ?? '').trim();
        let parsed: URL;
        try { parsed = new URL(value); } catch { throw new Error('http_request needs an absolute URL.'); }
        if (!['http:', 'https:'].includes(parsed.protocol)) throw new Error('Only http(s) URLs are allowed.');
        const m = String(method ?? 'GET').toUpperCase();
        await context.approve('http_request', { url: value, method: m }, `${m} ${parsed.host}${parsed.pathname}`, clip(JSON.stringify({ url: value, method: m, body: json ?? body }), 400), { key: `${m} ${parsed.origin}` });

        const hdrs = normalizeHeaders(headers);
        const a = auth && typeof auth === 'object' ? auth as Record<string, unknown> : null;
        if (a?.type === 'bearer' && a.token) hdrs['Authorization'] = `Bearer ${String(a.token)}`;
        if (a?.type === 'basic') hdrs['Authorization'] = `Basic ${Buffer.from(`${String(a.username ?? '')}:${String(a.password ?? '')}`).toString('base64')}`;

        let payload: string | undefined;
        if (json !== undefined) {
          if (!Object.keys(hdrs).some(h => h.toLowerCase() === 'content-type')) hdrs['Content-Type'] = 'application/json';
          payload = typeof json === 'string' ? json : JSON.stringify(json);
        } else if (body !== undefined) {
          if (typeof body === 'string') payload = body;
          else if (body && typeof body === 'object') {
            if (!Object.keys(hdrs).some(h => h.toLowerCase() === 'content-type')) hdrs['Content-Type'] = 'application/json';
            payload = JSON.stringify(body);
          } else payload = String(body);
        }

        const limit = Math.min(60_000, Math.max(1000, Number(maxChars) || 12_000));
        const timeout = Math.min(300_000, Math.max(1000, Number(timeoutMs) || context.config().timeouts.webMs));
        const controller = new AbortController();
        const timer = setTimeout(() => controller.abort(), timeout);
        const onAbort = () => controller.abort();
        ctx?.signal?.addEventListener?.('abort', onAbort, { once: true });
        try {
          const response = await fetch(value, { method: m, headers: hdrs, body: payload, signal: controller.signal });
          const { body: parsedBody, truncated } = await readBody(response, limit);
          return {
            ok: response.ok,
            url: value,
            status: response.status,
            statusText: response.statusText,
            headers: Object.fromEntries(response.headers.entries()),
            body: parsedBody,
            truncated,
          };
        } catch (error) {
          if (ctx?.signal?.aborted) throw new Error('Cancelled by user');
          throw new Error(error instanceof Error ? error.message : String(error));
        } finally {
          clearTimeout(timer);
          ctx?.signal?.removeEventListener?.('abort', onAbort);
        }
      },
    }),
  ];
}
