/** Extract structured data from HTML, JSON, or text content. */
import { ToolSpec } from '@fractal-solutions/qflow/tool-spec';
import { clip } from '../tool_support';

function getByPath(obj: unknown, path: string): unknown {
  if (!path) return obj;
  const parts = path.replace(/\[(\d+)\]/g, '.$1').split('.').filter(Boolean);
  let cur: any = obj;
  for (const part of parts) {
    if (cur == null) return undefined;
    cur = cur[part as any];
  }
  return cur;
}

function extractHtml(html: string, selector: string, attribute?: string, all?: boolean): unknown {
  // eslint-disable-next-line @typescript-eslint/no-var-requires
  const cheerio = require('cheerio');
  const $ = cheerio.load(String(html ?? ''));
  const nodes = $(selector);
  const pick = (_: number, el: any) => {
    const node = $(el);
    if (attribute) return node.attr(attribute) ?? '';
    const text = node.text().replace(/\s+/g, ' ').trim();
    return text;
  };
  if (all) return nodes.map(pick).get();
  if (!nodes.length) return null;
  return pick(0, nodes[0]);
}

export function extractTools(): ToolSpec[] {
  return [
    new ToolSpec({
      name: 'data_extract',
      description: 'Extract structured data from HTML, JSON, or plain text. Supports CSS selectors (HTML), dot paths (JSON), and regex with capture groups (text).',
      parameters: {
        type: 'object',
        properties: {
          input: { type: 'string', description: 'Source content to extract from.' },
          type: { type: 'string', enum: ['html', 'json', 'text'], description: 'Input content type.' },
          selector: { type: 'string', description: 'HTML: CSS selector. Text: JavaScript regex string.' },
          attribute: { type: 'string', description: 'HTML: attribute to read instead of text (e.g. href, src).' },
          all: { type: 'boolean', description: 'HTML: return all matches (default false). Text: return all regex matches (default false).' },
          jsonPath: { type: 'string', description: 'JSON: dot/bracket path, e.g. data.items[0].name.' },
          flags: { type: 'string', description: 'Text: regex flags, e.g. "i" or "gm".' },
          maxChars: { type: 'number', description: 'Maximum characters in returned string values (default 12000).' },
        },
        required: ['input', 'type'],
      },
      capabilities: ['read'],
      permissions: ['public'],
      sideEffect: 'read',
      timeoutMs: 30000,
      execute: async ({ input, type, selector, attribute, all, jsonPath, flags, maxChars }) => {
        const src = String(input ?? '');
        const limit = Math.min(60_000, Math.max(500, Number(maxChars) || 12_000));
        if (src.length > 500_000) throw new Error('Input too large for data_extract (max 500000 chars).');
        const kind = String(type);
        if (kind === 'html') {
          if (!selector) throw new Error('selector is required for html extraction.');
          const value = extractHtml(src, String(selector), attribute ? String(attribute) : undefined, Boolean(all));
          return { type: 'html', selector, attribute: attribute ?? null, all: Boolean(all), value: typeof value === 'string' ? clip(value, limit) : value };
        }
        if (kind === 'json') {
          let parsed: unknown;
          try { parsed = JSON.parse(src); } catch (e) { throw new Error(`Invalid JSON input: ${e instanceof Error ? e.message : String(e)}`); }
          const value = getByPath(parsed, String(jsonPath ?? ''));
          return { type: 'json', jsonPath: jsonPath ?? '', value: typeof value === 'string' ? clip(value, limit) : value };
        }
        if (kind === 'text') {
          if (!selector) throw new Error('selector (regex) is required for text extraction.');
          const re = new RegExp(String(selector), String(flags ?? (all ? 'g' : '')));
          if (all) {
            const matches = Array.from(src.matchAll(new RegExp(String(selector), String(flags ?? 'g').includes('g') ? String(flags ?? 'g') : `${String(flags ?? '')}g`))).map(m => m.length > 1 ? m.slice(1) : m[0]);
            return { type: 'text', selector, flags: flags ?? '', all: true, matches: matches.slice(0, 200).map(m => typeof m === 'string' ? clip(m, limit) : m) };
          }
          const m = src.match(re);
          return { type: 'text', selector, flags: flags ?? '', all: false, match: m ? (m.length > 1 ? m.slice(1).map(v => clip(String(v), limit)) : clip(m[0], limit)) : null };
        }
        throw new Error(`Unsupported extraction type: ${kind}`);
      },
    }),
  ];
}
