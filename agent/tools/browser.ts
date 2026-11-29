/** Minimal CDP browser/UI testing tools. Uses an installed Chrome/Edge; no npm driver needed. */
import { existsSync } from 'node:fs';
import { promises as fs } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { ToolSpec } from '@fractal-solutions/qflow/tool-spec';
import { clip, positiveInt, relativePath, resolvePath, type ToolContext } from '../tool_support';

const sleep = (ms: number): Promise<void> => new Promise(resolve => setTimeout(resolve, ms));
let browserTimeoutMs = 60_000;

export function setBrowserTimeout(ms: number): void {
  browserTimeoutMs = Number.isFinite(ms) && ms > 0 ? Math.floor(ms) : 60_000;
}

interface CdpEvent {
  method: string;
  params: any;
  sessionId?: string;
}

class CdpClient {
  private nextId = 1;
  private pending = new Map<number, { resolve: (value: any) => void; reject: (error: Error) => void; timer: any }>();
  readonly events: CdpEvent[] = [];
  closed = false;

  private constructor(private readonly ws: WebSocket) {
    ws.onmessage = event => {
      try {
        this.handle(JSON.parse(String(event.data)));
      } catch {
        // Ignore malformed debugger events rather than taking down the agent.
      }
    };
  }

  static connect(url: string, timeoutMs = browserTimeoutMs): Promise<CdpClient> {
    return new Promise((resolve, reject) => {
      const ws = new WebSocket(url);
      const client = new CdpClient(ws);
      let settled = false;
      const timer = setTimeout(() => {
        if (settled) return;
        settled = true;
        reject(new Error('Timed out connecting to the browser debugger.'));
      }, timeoutMs);
      ws.onopen = () => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        resolve(client);
      };
      ws.onerror = () => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        reject(new Error(`Could not connect to browser debugger: ${url}`));
      };
    });
  }

  private handle(message: any): void {
    if (message.id && this.pending.has(message.id)) {
      const waiter = this.pending.get(message.id)!;
      this.pending.delete(message.id);
      clearTimeout(waiter.timer);
      if (message.error) waiter.reject(new Error(message.error.message ?? JSON.stringify(message.error)));
      else waiter.resolve(message.result);
      return;
    }
    if (message.method) {
      this.events.push({ method: message.method, params: message.params ?? {}, sessionId: message.sessionId });
      if (this.events.length > 4000) this.events.splice(0, this.events.length - 4000);
    }
  }

  send<T = any>(method: string, params: Record<string, unknown> = {}, sessionId?: string, timeoutMs = browserTimeoutMs): Promise<T> {
    if (this.closed) return Promise.reject(new Error('Browser debugger is closed.'));
    return new Promise<T>((resolve, reject) => {
      const id = this.nextId++;
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`Browser command timed out: ${method}`));
      }, timeoutMs);
      this.pending.set(id, { resolve, reject, timer });
      this.ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
    });
  }

  close(): void {
    this.closed = true;
    for (const waiter of this.pending.values()) {
      clearTimeout(waiter.timer);
      waiter.reject(new Error('Browser debugger closed'));
    }
    this.pending.clear();
    try { this.ws.close(); } catch { /* already gone */ }
  }
}

interface BrowserState {
  proc?: any;
  port?: number;
  cdp: CdpClient;
  targetId: string;
  sessionId: string;
}

let state: BrowserState | undefined;
let starting: Promise<BrowserState> | undefined;

function executables(): string[] {
  const envPaths = [Bun.env.CHROME_PATH, Bun.env.CHROME_BIN, Bun.env.MAXX_BROWSER].filter(Boolean) as string[];
  if (process.platform === 'win32') {
    const pf = process.env.PROGRAMFILES ?? 'C:\\Program Files';
    const pf86 = process.env['PROGRAMFILES(X86)'] ?? 'C:\\Program Files (x86)';
    return [
      ...envPaths,
      path.join(pf, 'Google', 'Chrome', 'Application', 'chrome.exe'),
      path.join(pf86, 'Google', 'Chrome', 'Application', 'chrome.exe'),
      path.join(pf86, 'Microsoft', 'Edge', 'Application', 'msedge.exe'),
      path.join(pf, 'Microsoft', 'Edge', 'Application', 'msedge.exe'),
    ];
  }
  if (process.platform === 'darwin') {
    return [
      ...envPaths,
      '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
      '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge',
      '/Applications/Chromium.app/Contents/MacOS/Chromium',
    ];
  }
  return [...envPaths, '/usr/bin/google-chrome', '/usr/bin/chromium', '/usr/bin/chromium-browser', '/usr/bin/microsoft-edge'];
}

async function version(port: number): Promise<any> {
  const response = await fetch(`http://127.0.0.1:${port}/json/version`, { signal: AbortSignal.timeout(Math.min(browserTimeoutMs, 5_000)) });
  if (!response.ok) throw new Error(`debugger returned ${response.status}`);
  return await response.json();
}

async function waitForVersion(port: number): Promise<any> {
  let lastError: unknown;
  for (let attempt = 0; attempt < 80; attempt += 1) {
    try {
      return await version(port);
    } catch (error) {
      lastError = error;
      await sleep(125);
    }
  }
  throw new Error(`Browser debugger did not start on port ${port}${lastError ? `: ${String(lastError)}` : ''}.`);
}

async function ensureBrowser(): Promise<BrowserState> {
  if (state && !state.cdp.closed) return state;
  if (starting) return starting;
  starting = (async () => {
    const external = Bun.env.MAXX_CDP_URL?.trim();
    let proc: any;
    let port: number | undefined;
    let debuggerUrl = external;
    if (!debuggerUrl) {
      const binary = executables().find(candidate => existsSync(candidate));
      if (!binary) {
        throw new Error('No Chrome or Edge found. Install one or set MAXX_BROWSER / CHROME_PATH to its executable.');
      }
      port = positiveInt(Bun.env.MAXX_CDP_PORT, 9300 + (process.pid % 500), 65535);
      const profile = path.join(os.tmpdir(), `runemaxx-browser-${crypto.randomUUID()}`);
      proc = Bun.spawn([
        binary,
        '--headless=new',
        '--disable-gpu',
        '--no-first-run',
        '--no-default-browser-check',
        '--disable-background-networking',
        `--remote-debugging-port=${port}`,
        `--user-data-dir=${profile}`,
        'about:blank',
      ], { stdout: 'ignore', stderr: 'ignore', windowsHide: true });
      try { proc.unref?.(); } catch { /* not supported everywhere */ }
      const info = await waitForVersion(port);
      debuggerUrl = info.webSocketDebuggerUrl;
    }
    if (!debuggerUrl) throw new Error('Browser debugger did not provide a WebSocket URL.');
    const cdp = await CdpClient.connect(debuggerUrl);
    let targets: any[] = [];
    if (port) {
      try {
        const response = await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(Math.min(browserTimeoutMs, 5_000)) });
        targets = await response.json() as any[];
      } catch { /* fall through to create a target */ }
    }
    let targetId = targets.find(target => target.type === 'page')?.id;
    if (!targetId) {
      const created = await cdp.send<{ targetId: string }>('Target.createTarget', { url: 'about:blank' });
      targetId = created.targetId;
    }
    const attached = await cdp.send<{ sessionId: string }>('Target.attachToTarget', { targetId, flatten: true });
    const sessionId = attached.sessionId;
    await Promise.all([
      cdp.send('Page.enable', {}, sessionId),
      cdp.send('Runtime.enable', {}, sessionId),
      cdp.send('Network.enable', {}, sessionId),
      cdp.send('Log.enable', {}, sessionId),
    ]);
    state = { proc, port, cdp, targetId, sessionId };
    return state;
  })().catch(error => {
    state = undefined;
    throw error;
  }).finally(() => {
    starting = undefined;
  });
  return starting;
}

async function evaluate(browser: BrowserState, expression: string): Promise<any> {
  const result = await browser.cdp.send<{ result: any; exceptionDetails?: any }>('Runtime.evaluate', {
    expression,
    returnByValue: true,
    awaitPromise: true,
  }, browser.sessionId);
  if (result.exceptionDetails) {
    const detail = result.exceptionDetails.exception?.description
      ?? result.exceptionDetails.text
      ?? 'JavaScript evaluation failed.';
    throw new Error(detail);
  }
  return result.result?.value;
}

function json(value: unknown): string {
  return JSON.stringify(value ?? null);
}

export function browserTools(context: ToolContext): ToolSpec[] {
  return [
    new ToolSpec({
      name: 'browser_open',
      description: 'Open or navigate a headless Chrome/Edge page for UI testing.',
      parameters: {
        type: 'object',
        properties: {
          url: { type: 'string', description: 'http(s), file or about URL to open.' },
          width: { type: 'number', description: 'Viewport width (default 1280).' },
          height: { type: 'number', description: 'Viewport height (default 800).' },
        },
        required: ['url'],
      },
      capabilities: ['browser'],
      permissions: ['internal'],
      sideEffect: 'write',
      timeoutMs: 60000,
      execute: async ({ url, width, height }, ctx: any) => {
        const value = String(url ?? '');
        let parsed: URL;
        try { parsed = new URL(value); } catch { throw new Error('browser_open needs an absolute URL.'); }
        if (!['http:', 'https:', 'file:', 'about:'].includes(parsed.protocol)) throw new Error('Unsupported browser URL scheme.');
        const browser = await ensureBrowser();
        await browser.cdp.send('Emulation.setDeviceMetricsOverride', {
          width: positiveInt(width, 1280, 4000),
          height: positiveInt(height, 800, 4000),
          deviceScaleFactor: 1,
          mobile: false,
        }, browser.sessionId);
        await browser.cdp.send('Page.navigate', { url: value }, browser.sessionId);
        let ready = '';
        for (let attempt = 0; attempt < 30 && !ctx?.signal?.aborted; attempt += 1) {
          ready = String(await evaluate(browser, 'document.readyState') ?? '');
          if (ready === 'complete' || ready === 'interactive') break;
          await sleep(100);
        }
        const title = String(await evaluate(browser, 'document.title') ?? '');
        return { ok: true, url: await evaluate(browser, 'location.href'), title, readyState: ready };
      },
    }),

    new ToolSpec({
      name: 'browser_snapshot',
      description: 'Read the page text plus interactive elements (buttons, links, inputs, headings) as a UI snapshot.',
      parameters: {
        type: 'object',
        properties: {
          selector: { type: 'string', description: 'Optional CSS selector to scope the snapshot.' },
          maxChars: { type: 'number', description: 'Maximum text characters (default 12000).' },
        },
        required: [],
      },
      capabilities: ['browser'],
      permissions: ['internal'],
      sideEffect: 'read',
      execute: async ({ selector, maxChars }) => {
        const browser = await ensureBrowser();
        const expression = `(() => {
          const scope = ${json(selector ? String(selector) : null)} ? document.querySelector(${json(selector ? String(selector) : null)}) : document.body;
          if (!scope) throw new Error('Snapshot selector not found: ' + ${json(selector ?? '')});
          const nodes = [...scope.querySelectorAll('a,button,input,textarea,select,h1,h2,h3,[role=button],[role=link]')].slice(0, 200);
          return JSON.stringify({
            url: location.href,
            title: document.title,
            text: (scope.innerText || scope.textContent || '').slice(0, ${positiveInt(maxChars, 12000, 60000)}),
            elements: nodes.map((el, index) => ({
              index,
              tag: el.tagName.toLowerCase(),
              text: (el.innerText || el.value || el.getAttribute('aria-label') || '').trim().slice(0, 180),
              type: el.getAttribute('type') || '',
              placeholder: el.getAttribute('placeholder') || '',
              href: el.getAttribute('href') || '',
              disabled: Boolean(el.disabled || el.getAttribute('aria-disabled') === 'true'),
            })),
          });
        })()`;
        const raw = await evaluate(browser, expression);
        return JSON.parse(String(raw));
      },
    }),

    new ToolSpec({
      name: 'browser_click',
      description: 'Click an element by CSS selector or by visible button/link text.',
      parameters: {
        type: 'object',
        properties: {
          selector: { type: 'string', description: 'CSS selector for the element.' },
          text: { type: 'string', description: 'Visible text or aria-label to match when no selector is given.' },
        },
        required: [],
      },
      capabilities: ['browser'],
      permissions: ['internal'],
      sideEffect: 'write',
      execute: async ({ selector, text }) => {
        const css = String(selector ?? '').trim();
        const label = String(text ?? '').trim();
        if (!css && !label) throw new Error('browser_click needs a selector or text.');
        const browser = await ensureBrowser();
        const expression = `(() => {
          const css = ${json(css)};
          const label = ${json(label)}.toLowerCase();
          let el = css ? document.querySelector(css) : null;
          if (!el && label) {
            el = [...document.querySelectorAll('button,a,[role=button],input[type=button],input[type=submit]')]
              .find(node => ((node.innerText || node.value || node.getAttribute('aria-label') || '')).toLowerCase().includes(label));
          }
          if (!el) throw new Error('Click target not found: ' + (css || label));
          el.scrollIntoView({ block: 'center' });
          el.click();
          return JSON.stringify({ tag: el.tagName.toLowerCase(), text: (el.innerText || el.value || '').trim().slice(0, 180) });
        })()`;
        return { ok: true, clicked: JSON.parse(String(await evaluate(browser, expression))) };
      },
    }),

    new ToolSpec({
      name: 'browser_type',
      description: 'Type text into an input, textarea or contenteditable element, optionally clearing it first.',
      parameters: {
        type: 'object',
        properties: {
          selector: { type: 'string', description: 'CSS selector for the input.' },
          text: { type: 'string', description: 'Text to type.' },
          clear: { type: 'boolean', description: 'Clear the field first (default true).' },
        },
        required: ['selector', 'text'],
      },
      capabilities: ['browser'],
      permissions: ['internal'],
      sideEffect: 'write',
      execute: async ({ selector, text, clear }) => {
        const browser = await ensureBrowser();
        const expression = `(() => {
          const el = document.querySelector(${json(String(selector ?? ''))});
          if (!el) throw new Error('Input not found: ' + ${json(String(selector ?? ''))});
          el.focus();
          const value = ${json(String(text ?? ''))};
          if (${clear === false ? 'false' : 'true'}) {
            if ('value' in el) el.value = '';
            else el.textContent = '';
          }
          if ('value' in el) {
            const proto = Object.getPrototypeOf(el);
            const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
            setter ? setter.call(el, value) : (el.value = value);
            el.dispatchEvent(new Event('input', { bubbles: true }));
            el.dispatchEvent(new Event('change', { bubbles: true }));
          } else if (el.isContentEditable) {
            el.textContent = value;
            el.dispatchEvent(new InputEvent('input', { bubbles: true, data: value }));
          } else {
            throw new Error('Element is not editable.');
          }
          return JSON.stringify({ value: 'value' in el ? el.value : el.textContent, length: value.length });
        })()`;
        return { ok: true, typed: JSON.parse(String(await evaluate(browser, expression))) };
      },
    }),

    new ToolSpec({
      name: 'browser_screenshot',
      description: 'Capture the current page and save a PNG under the project .runemaxx/screenshots folder.',
      parameters: {
        type: 'object',
        properties: {
          path: { type: 'string', description: 'Optional workspace-relative output path.' },
          inline: { type: 'boolean', description: 'Also return a base64 preview (default false).' },
        },
        required: [],
      },
      capabilities: ['browser'],
      permissions: ['internal'],
      sideEffect: 'write',
      execute: async ({ path: input, inline }) => {
        const browser = await ensureBrowser();
        const shot = await browser.cdp.send<{ data: string }>('Page.captureScreenshot', {
          format: 'png',
          captureBeyondViewport: false,
        }, browser.sessionId);
        const cwd = context.config().cwd;
        const output = input
          ? resolvePath(cwd, String(input))
          : path.join(cwd, '.runemaxx', 'screenshots', `ui-${Date.now()}.png`);
        await fs.mkdir(path.dirname(output), { recursive: true });
        const data = Buffer.from(shot.data, 'base64');
        await fs.writeFile(output, data);
        return {
          ok: true,
          path: relativePath(cwd, output),
          bytes: data.length,
          ...(inline === true ? { base64: shot.data } : {}),
        };
      },
    }),

    new ToolSpec({
      name: 'browser_console',
      description: 'Show captured browser console messages and uncaught exceptions.',
      parameters: {
        type: 'object',
        properties: { limit: { type: 'number', description: 'Number of recent entries (default 50).' } },
        required: [],
      },
      capabilities: ['browser'],
      permissions: ['internal'],
      sideEffect: 'read',
      execute: async ({ limit }) => {
        const browser = await ensureBrowser();
        const cap = positiveInt(limit, 50, 300);
        const entries: any[] = [];
        for (const event of browser.cdp.events) {
          if (event.method === 'Runtime.consoleAPICalled') {
            entries.push({
              type: 'console:' + String(event.params.type ?? 'log'),
              text: (event.params.args ?? []).map((arg: any) => arg.value ?? arg.description ?? '').join(' '),
            });
          } else if (event.method === 'Runtime.exceptionThrown') {
            entries.push({ type: 'exception', text: event.params.exceptionDetails?.exception?.description ?? event.params.exceptionDetails?.text ?? '' });
          } else if (event.method === 'Log.entryAdded') {
            entries.push({ type: 'log:' + String(event.params.entry?.level ?? 'info'), text: String(event.params.entry?.text ?? '') });
          }
        }
        const recent = entries.slice(-cap);
        return { count: recent.length, entries: recent.map(entry => ({ ...entry, text: clip(String(entry.text), 1000) })) };
      },
    }),

    new ToolSpec({
      name: 'browser_network',
      description: 'Show captured network requests and response statuses.',
      parameters: {
        type: 'object',
        properties: { limit: { type: 'number', description: 'Number of recent requests (default 50).' } },
        required: [],
      },
      capabilities: ['browser'],
      permissions: ['internal'],
      sideEffect: 'read',
      execute: async ({ limit }) => {
        const browser = await ensureBrowser();
        const cap = positiveInt(limit, 50, 300);
        const requests = new Map<string, any>();
        for (const event of browser.cdp.events) {
          if (event.method === 'Network.requestWillBeSent') {
            requests.set(event.params.requestId, {
              method: event.params.request?.method ?? '',
              url: event.params.request?.url ?? '',
              status: 0,
              type: event.params.type ?? '',
            });
          } else if (event.method === 'Network.responseReceived' && requests.has(event.params.requestId)) {
            requests.get(event.params.requestId).status = event.params.response?.status ?? 0;
            requests.get(event.params.requestId).mimeType = event.params.response?.mimeType ?? '';
          } else if (event.method === 'Network.loadingFailed' && requests.has(event.params.requestId)) {
            requests.get(event.params.requestId).error = event.params.errorText ?? 'failed';
          }
        }
        const recent = [...requests.values()].slice(-cap);
        return { count: recent.length, requests: recent };
      },
    }),

    new ToolSpec({
      name: 'browser_assert',
      description: 'Assert page URL, text, element text/value, visibility or disabled state.',
      parameters: {
        type: 'object',
        properties: {
          selector: { type: 'string', description: 'Element selector for element checks.' },
          text: { type: 'string', description: 'Text expected on the page or in the element.' },
          value: { type: 'string', description: 'Expected input value.' },
          visible: { type: 'boolean', description: 'Whether the element must be visible.' },
          disabled: { type: 'boolean', description: 'Whether the element must be disabled.' },
          url: { type: 'string', description: 'Expected URL substring.' },
        },
        required: [],
      },
      capabilities: ['browser'],
      permissions: ['internal'],
      sideEffect: 'read',
      execute: async (args) => {
        const browser = await ensureBrowser();
        const expression = `(() => {
          const args = ${json(args)};
          const checks = [];
          const bodyText = document.body.innerText || '';
          if (args.url) checks.push({ name: 'url', pass: location.href.includes(args.url), expected: args.url, actual: location.href });
          if (args.text && !args.selector) checks.push({ name: 'pageText', pass: bodyText.includes(args.text), expected: args.text, actual: bodyText.slice(0, 400) });
          if (args.selector) {
            const el = document.querySelector(args.selector);
            checks.push({ name: 'exists', pass: Boolean(el), expected: args.selector, actual: el ? el.tagName.toLowerCase() : null });
            if (el) {
              const text = (el.innerText || el.value || el.getAttribute('aria-label') || '').trim();
              if (args.text) checks.push({ name: 'elementText', pass: text.includes(args.text), expected: args.text, actual: text.slice(0, 400) });
              if (args.value !== undefined) checks.push({ name: 'value', pass: String(el.value ?? '') === String(args.value), expected: args.value, actual: String(el.value ?? '').slice(0, 400) });
              if (args.visible !== undefined) {
                const style = getComputedStyle(el);
                const visible = Boolean(el.getClientRects().length && style.visibility !== 'hidden' && style.display !== 'none');
                checks.push({ name: 'visible', pass: visible === args.visible, expected: args.visible, actual: visible });
              }
              if (args.disabled !== undefined) {
                const disabled = Boolean(el.disabled || el.getAttribute('aria-disabled') === 'true');
                checks.push({ name: 'disabled', pass: disabled === args.disabled, expected: args.disabled, actual: disabled });
              }
            }
          }
          return JSON.stringify({ pass: checks.length > 0 && checks.every(check => check.pass), checks });
        })()`;
        return JSON.parse(String(await evaluate(browser, expression)));
      },
    }),

    new ToolSpec({
      name: 'browser_close',
      description: 'Close the agent-controlled browser session.',
      parameters: { type: 'object', properties: {}, required: [] },
      capabilities: ['browser'],
      permissions: ['internal'],
      sideEffect: 'write',
      execute: async () => {
        if (!state) return { ok: true, closed: false, note: 'No browser session was open.' };
        const closing = state;
        state = undefined;
        closing.cdp.close();
        if (closing.proc) {
          try { closing.proc.kill(); } catch { /* already exited */ }
        }
        return { ok: true, closed: true };
      },
    }),
  ];
}
