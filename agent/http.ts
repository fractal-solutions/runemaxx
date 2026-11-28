/**
 * qflow's adapters call the global `fetch` but do not expose Bun's socket-idle
 * deadline. Wrap it once in the agent process so a slow provider cannot fail
 * just because no bytes arrived for five minutes while the user was away.
 *
 * `timeout` is Bun-specific (milliseconds) and resets on every byte, so it is
 * the right knob for streaming LLM responses. It is not a whole-request limit.
 */
export function installHttpIdleTimeout(ms: number): void {
  const original = globalThis.fetch;
  const timeout = Math.max(0, Math.floor(ms));

  // Also covers any code path that bypasses the wrapper. Bun reads this per request.
  Bun.env.BUN_CONFIG_HTTP_IDLE_TIMEOUT = String(Math.ceil(timeout / 1000));

  globalThis.fetch = ((input: RequestInfo | URL, init?: RequestInit) => {
    const options = { ...(init ?? {}) } as RequestInit & { timeout?: number };
    if (options.timeout === undefined) options.timeout = timeout;
    return original(input, options);
  }) as typeof fetch;
}
