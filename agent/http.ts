/**
 * qflow's adapters call the global `fetch` but do not expose Bun's socket-idle
 * deadline. Wrap it once in the agent process so a slow provider cannot fail
 * just because no bytes arrived for five minutes while the user was away.
 *
 * `timeout` is Bun-specific (milliseconds) and resets on every byte, so it is
 * the right knob for streaming LLM responses. It is not a whole-request limit.
 * The active deadline is mutable so Settings → Timeouts can change it without
 * nesting another fetch wrapper.
 */
let idleMs = 1_800_000;
let installed = false;

export function setHttpIdleTimeout(ms: number): void {
  idleMs = Number.isFinite(ms) && ms > 0 ? Math.floor(ms) : 0;
  Bun.env.BUN_CONFIG_HTTP_IDLE_TIMEOUT = String(Math.ceil(idleMs / 1000));
}

export function installHttpIdleTimeout(ms: number): void {
  setHttpIdleTimeout(ms);
  if (installed) return;
  installed = true;
  const original = globalThis.fetch;
  globalThis.fetch = ((input: RequestInfo | URL, init?: RequestInit) => {
    const options = { ...(init ?? {}) } as RequestInit & { timeout?: number };
    if (options.timeout === undefined) options.timeout = idleMs;
    return original(input, options);
  }) as typeof fetch;
}
