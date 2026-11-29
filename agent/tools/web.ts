/** Keyless web search and bounded page fetch tools (qflow ToolSpecs). */
import { ToolSpec } from '@fractal-solutions/qflow/tool-spec';
import { clip, decodeEntities, stripTags, type ToolContext } from '../tool_support';

const USER_AGENT = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 MaxxAgent/1.0';
let webTimeoutMs = 30_000;

export function setWebTimeout(ms: number): void {
  webTimeoutMs = Number.isFinite(ms) && ms > 0 ? Math.floor(ms) : 30_000;
}

interface SearchHit {
  title: string;
  url: string;
  snippet: string;
  source: string;
}

interface PageOutcome {
  blocked?: string;
  noResults?: boolean;
  hits: SearchHit[];
}

async function requestText(url: string, init: RequestInit = {}, timeoutMs = webTimeoutMs): Promise<string> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    const response = await fetch(url, {
      ...init,
      signal: controller.signal,
      headers: {
        'User-Agent': USER_AGENT,
        'Accept-Language': 'en-US,en;q=0.9',
        ...(init.headers ?? {}),
      },
    });
    if (!response.ok) throw new Error(`${response.status} ${response.statusText}`);
    return await response.text();
  } finally {
    clearTimeout(timer);
  }
}

function isBlocked(statusText: string, body: string): string | undefined {
  const lower = body.toLowerCase();
  if (/anomaly-modal|captcha|unusual traffic|verify you are human|automated queries/.test(lower)) {
    return 'bot challenge';
  }
  if (/429|403/.test(statusText)) return `HTTP ${statusText}`;
  return undefined;
}

function attr(tag: string, name: string): string {
  const match = tag.match(new RegExp(`${name}\\s*=\\s*["']([^"']*)["']`, 'i'));
  return match ? decodeEntities(match[1]) : '';
}

function cleanUrl(raw: string): string {
  let value = decodeEntities(raw).trim();
  if (value.startsWith('//')) value = `https:${value}`;
  const wrapped = value.match(/[?&]uddg=([^&]+)/);
  if (wrapped) {
    try {
      value = decodeURIComponent(wrapped[1]);
    } catch {
      value = wrapped[1];
    }
  }
  return value;
}

function parseDuckHtml(body: string): PageOutcome {
  const blocked = isBlocked('200', body);
  if (blocked) return { blocked, hits: [] };
  const hits: SearchHit[] = [];
  const anchor = /<a\b[^>]*class=["'][^"']*result__a[^"']*["'][^>]*>[\s\S]*?<\/a>/gi;
  let match: RegExpExecArray | null;
  while ((match = anchor.exec(body)) && hits.length < 20) {
    const tag = match[0];
    const url = cleanUrl(attr(tag, 'href'));
    const title = stripTags(tag);
    const tail = body.slice(match.index, match.index + 3000);
    const snippetMatch = tail.match(/<a\b[^>]*class=["'][^"']*result__snippet[^"']*["'][^>]*>([\s\S]*?)<\/a>/i)
      ?? tail.match(/<div\b[^>]*class=["'][^"']*result__snippet[^"']*["'][^>]*>([\s\S]*?)<\/div>/i);
    const snippet = snippetMatch ? stripTags(snippetMatch[1]) : '';
    if (url.startsWith('http') && title) hits.push({ title, url, snippet, source: 'duckduckgo' });
  }
  if (!hits.length && /no results|did not match any documents/i.test(body)) return { noResults: true, hits };
  return hits.length ? { hits } : { blocked: 'HTML had no parseable results', hits };
}

function parseDuckLite(body: string): PageOutcome {
  const blocked = isBlocked('200', body);
  if (blocked) return { blocked, hits: [] };
  const hits: SearchHit[] = [];
  const anchor = /<a\b[^>]*class=["'][^"']*result-link[^"']*["'][^>]*>([\s\S]*?)<\/a>/gi;
  let match: RegExpExecArray | null;
  while ((match = anchor.exec(body)) && hits.length < 20) {
    const url = cleanUrl(attr(match[0], 'href'));
    const title = stripTags(match[1]);
    const tail = body.slice(match.index, match.index + 2500);
    const snippetMatch = tail.match(/class=["']result-snippet["'][^>]*>([\s\S]*?)<\/td>/i);
    const snippet = snippetMatch ? stripTags(snippetMatch[1]) : '';
    if (url.startsWith('http') && title) hits.push({ title, url, snippet, source: 'duckduckgo-lite' });
  }
  return hits.length ? { hits } : { blocked: 'Lite page had no parseable results', hits };
}

function parseMojeek(body: string): PageOutcome {
  const blocked = isBlocked('200', body);
  if (blocked) return { blocked, hits: [] };
  const hits: SearchHit[] = [];
  const anchor = /<a\b[^>]*class=["'][^"']*title[^"']*["'][^>]*href=["']([^"']+)["'][^>]*>([\s\S]*?)<\/a>/gi;
  let match: RegExpExecArray | null;
  while ((match = anchor.exec(body)) && hits.length < 20) {
    const url = cleanUrl(match[1]);
    const title = stripTags(match[2]);
    const tail = body.slice(match.index, match.index + 2500);
    const snippetMatch = tail.match(/<p\b[^>]*class=["']s["'][^>]*>([\s\S]*?)<\/p>/i);
    const snippet = snippetMatch ? stripTags(snippetMatch[1]) : '';
    if (url.startsWith('http') && title) hits.push({ title, url, snippet, source: 'mojeek' });
  }
  if (!hits.length && /no pages found/i.test(body)) return { noResults: true, hits };
  return hits.length ? { hits } : { blocked: 'Mojeek page had no parseable results', hits };
}

function parseWikipedia(body: string): PageOutcome {
  try {
    const parsed = JSON.parse(body);
    const rows = parsed?.query?.search ?? [];
    const hits: SearchHit[] = rows.map((row: any) => ({
      title: String(row.title ?? ''),
      url: `https://en.wikipedia.org/wiki/${encodeURIComponent(String(row.title ?? '').replace(/ /g, '_'))}`,
      snippet: stripTags(String(row.snippet ?? '')),
      source: 'wikipedia',
    })).filter((hit: SearchHit) => hit.title);
    return hits.length ? { hits } : { noResults: true, hits };
  } catch {
    return { blocked: 'Wikipedia returned invalid JSON', hits: [] };
  }
}

async function searchSource(
  engine: string,
  query: string,
  limit: number,
  region: string,
): Promise<PageOutcome> {
  const encoded = encodeURIComponent(query);
  if (engine === 'duckduckgo' || engine === 'duckduckgo-lite') {
    if (engine === 'duckduckgo') {
      const body = await requestText('https://html.duckduckgo.com/html/', {
        method: 'POST',
        headers: {
          'Content-Type': 'application/x-www-form-urlencoded',
          'Referer': 'https://html.duckduckgo.com/',
          'Sec-Fetch-Mode': 'navigate',
        },
        body: new URLSearchParams({ q: query, b: '', l: region || 'us-en', kl: region || 'us-en' }).toString(),
      });
      return parseDuckHtml(body);
    }
    return parseDuckLite(await requestText(`https://lite.duckduckgo.com/lite/?q=${encoded}`));
  }
  if (engine === 'mojeek') {
    return parseMojeek(await requestText(`https://www.mojeek.com/search?q=${encoded}`));
  }
  return parseWikipedia(await requestText(
    `https://en.wikipedia.org/w/api.php?action=query&list=search&format=json&utf8=1&srlimit=${Math.min(limit, 10)}&srsearch=${encoded}`,
  ));
}

export function webTools(context: ToolContext): ToolSpec[] {
  return [
    new ToolSpec({
      name: 'web_search',
      description: 'Search the web with no API key. Tries DuckDuckGo HTML, DDG Lite, Mojeek and Wikipedia in order.',
      parameters: {
        type: 'object',
        properties: {
          query: { type: 'string', description: 'Search query.' },
          limit: { type: 'number', description: 'Maximum results (default 8, max 20).' },
          engine: {
            type: 'string',
            enum: ['auto', 'duckduckgo', 'duckduckgo-lite', 'mojeek', 'wikipedia'],
            description: 'Search engine; auto falls back when a source is blocked.',
          },
          region: { type: 'string', description: 'DuckDuckGo region code such as us-en (default us-en).' },
        },
        required: ['query'],
      },
      capabilities: ['network'],
      permissions: ['public'],
      sideEffect: 'read',
      timeoutMs: 60000,
      execute: async ({ query, limit, engine, region }, ctx: any) => {
        const text = String(query ?? '').trim();
        if (!text) throw new Error('Search query cannot be empty.');
        const cap = Math.min(20, Math.max(1, Number(limit) || 8));
        const chosen = String(engine ?? 'auto');
        const chain = chosen === 'auto'
          ? ['duckduckgo', 'duckduckgo-lite', 'mojeek', 'wikipedia']
          : [chosen];
        const attempted: string[] = [];
        const failures: string[] = [];
        for (const source of chain) {
          if (ctx?.signal?.aborted) throw new Error('Cancelled by user');
          attempted.push(source);
          try {
            const outcome = await searchSource(source, text, cap, String(region ?? 'us-en'));
            if (outcome.hits.length) {
              return {
                ok: true,
                query: text,
                engine: source,
                attempted,
                count: Math.min(cap, outcome.hits.length),
                results: outcome.hits.slice(0, cap),
              };
            }
            failures.push(`${source}: ${outcome.noResults ? 'no results' : outcome.blocked ?? 'no results'}`);
          } catch (error) {
            failures.push(`${source}: ${error instanceof Error ? error.message : String(error)}`);
          }
        }
        throw new Error(`Web search failed (${failures.join('; ')}).`);
      },
    }),

    new ToolSpec({
      name: 'web_fetch',
      description: 'Fetch a public http(s) page and return readable text. Requires approval in Ask mode.',
      parameters: {
        type: 'object',
        properties: {
          url: { type: 'string', description: 'Absolute http(s) URL.' },
          maxChars: { type: 'number', description: 'Maximum characters returned (default 12000).' },
        },
        required: ['url'],
      },
      capabilities: ['network'],
      permissions: ['public'],
      sideEffect: 'read',
      timeoutMs: 20000,
      execute: async ({ url, maxChars }) => {
        const value = String(url ?? '').trim();
        let parsed: URL;
        try {
          parsed = new URL(value);
        } catch {
          throw new Error('web_fetch needs an absolute URL.');
        }
        if (!['http:', 'https:'].includes(parsed.protocol)) throw new Error('Only http(s) URLs are allowed.');
        await context.approve('web_fetch', { url: value }, `Fetch ${parsed.host}`, value, { key: value });
        const body = await requestText(value, {}, webTimeoutMs);
        const text = stripTags(body);
        return { url: value, title: (body.match(/<title[^>]*>([\s\S]*?)<\/title>/i)?.[1] ?? '').trim(), text: clip(text, Math.min(60_000, Number(maxChars) || 12_000)) };
      },
    }),
  ];
}
