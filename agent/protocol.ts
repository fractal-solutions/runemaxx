/**
 * Wire protocol between the Rune UI and the runemaxx agent.
 *
 * One JSON object per line on stdin/stdout. Three shapes:
 *   { t: "req", id, method, params }   request (expects a "res")
 *   { t: "res", id, ok, result?, error? }
 *   { t: "evt", method, params }       one-way event/notification
 *
 * Both ends can send requests. The UI uses them for prompts/approval answers;
 * the agent uses them to ask the UI for approval while a tool is blocked.
 */

export type Request = { t: 'req'; id: number; method: string; params: Record<string, unknown> };
export type Response = {
  t: 'res';
  id: number;
  ok: boolean;
  result?: unknown;
  error?: string;
};
export type Event = { t: 'evt'; method: string; params: Record<string, unknown> };
export type Wire = Request | Response | Event;

type Waiter = {
  resolve: (value: any) => void;
  reject: (error: Error) => void;
  timer?: ReturnType<typeof setTimeout>;
};

/** Small NDJSON client/server helper used by both processes. */
export class Channel {
  private nextId = 1;
  private waiters = new Map<number, Waiter>();
  private handlers = new Map<string, (params: any, req?: Request) => any>();

  constructor(private readonly writeLine: (line: string) => void) {}

  on(method: string, handler: (params: any, req?: Request) => any): this {
    this.handlers.set(method, handler);
    return this;
  }

  send(message: Wire): void {
    this.writeLine(JSON.stringify(message));
  }

  event(method: string, params: Record<string, unknown> = {}): void {
    this.send({ t: 'evt', method, params });
  }

  /**
   * Fire a request. The returned promise settles when the peer responds or,
   * if `timeoutMs` is supplied, rejects when the deadline passes.
   */
  request<T = any>(method: string, params: Record<string, unknown> = {}, timeoutMs?: number): Promise<T> {
    const id = this.nextId++;
    return new Promise<T>((resolve, reject) => {
      let timer: ReturnType<typeof setTimeout> | undefined;
      const clear = () => { if (timer) clearTimeout(timer); };
      this.waiters.set(id, {
        resolve: value => { clear(); resolve(value); },
        reject: error => { clear(); reject(error); },
      });
      if (timeoutMs && timeoutMs > 0) {
        timer = setTimeout(() => {
          this.waiters.delete(id);
          reject(new Error(`${method} timed out after ${timeoutMs}ms.`));
        }, timeoutMs);
      }
      this.send({ t: 'req', id, method, params });
    });
  }

  respond(id: number, ok: boolean, result?: unknown, error?: string): void {
    this.send({ t: 'res', id, ok, result: ok ? result ?? null : undefined, error: ok ? undefined : error });
  }

  /** Feed one incoming line. Returns true if it was valid JSON with a known shape. */
  receive(line: string): boolean {
    let message: Wire;
    try {
      message = JSON.parse(line) as Wire;
    } catch {
      return false;
    }
    if (!message || typeof message !== 'object') return false;

    if (message.t === 'res') {
      const waiter = this.waiters.get(message.id);
      if (!waiter) return true;
      this.waiters.delete(message.id);
      if (message.ok) waiter.resolve(message.result ?? null);
      else waiter.reject(new Error(message.error ?? 'peer returned an error'));
      return true;
    }

    if (message.t === 'req') {
      const handler = this.handlers.get(message.method);
      if (!handler) {
        this.respond(message.id, false, undefined, `Unknown method: ${message.method}`);
        return true;
      }
      void Promise.resolve()
        .then(() => handler(message.params, message))
        .then(result => this.respond(message.id, true, result ?? null))
        .catch(error => this.respond(message.id, false, undefined, errorMessage(error)));
      return true;
    }

    if (message.t === 'evt') {
      const handler = this.handlers.get(message.method);
      if (handler) void Promise.resolve().then(() => handler(message.params));
      return true;
    }
    return false;
  }

  /** Reject every in-flight outbound request (used on shutdown). */
  cancelAll(reason: string): void {
    for (const waiter of this.waiters.values()) waiter.reject(new Error(reason));
    this.waiters.clear();
  }
}

export function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export type TurnErrorKind = 'timeout' | 'connection' | 'cancelled' | 'other';

/** Classify network failures so the UI can say whether a retry makes sense. */
export function errorKind(error: unknown): TurnErrorKind {
  const text = errorMessage(error).toLowerCase();
  if (/cancelled by user|abort(ed)? by user/.test(text)) return 'cancelled';
  if (/etimedout|timed? ?out|timeout|idle deadline/.test(text)) return 'timeout';
  if (/econnreset|econnrefused|enotfound|ehostunreach|enetunreach|fetch failed|unable to connect|network/.test(text)) return 'connection';
  return 'other';
}

/** A stalled connection is safe to retry; a cancellation or bad request is not. */
export function isRetryableTurnError(error: unknown): boolean {
  const kind = errorKind(error);
  return kind === 'timeout' || kind === 'connection';
}
