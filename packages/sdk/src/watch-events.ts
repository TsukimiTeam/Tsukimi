import type { Event, EventPage, RemoteEvent, RemoteEventPage, RemoteHost, RemoteSnapshot, Snapshot } from "@tsukimi/types";
import { DesktopRemoteError } from "./desktop-remote.js";
import { isDurableEvent } from "./stream.js";
import { ApiError, RequestAbortedError, TransportError, requireActiveSignal, withQuery } from "./transport.js";
import type { RequestOptions, Transport } from "./transport.js";

export type LocalEventTarget = { readonly kind: "local" };
export type RemoteEventTarget = { readonly kind: "remote"; readonly hostId: string };
export type EventTarget = LocalEventTarget | RemoteEventTarget;

export interface EventSyncOptions extends RequestOptions {
  readonly pageSize?: number;
  readonly pollIntervalMs?: number;
  readonly maxRetries?: number;
}

export interface EventSyncCursor {
  readonly hostId: string;
  readonly position: number;
}

export type EventSyncUpdate<State, Item> =
  | { kind: "snapshot"; snapshot: State; cursor: EventSyncCursor }
  | { kind: "events"; items: Item[]; cursor: EventSyncCursor; hasMore: boolean }
  | { kind: "reconnecting"; attempt: number; retryInMs: number }
  | { kind: "resync"; reason: "cursorInvalid" };

export class EventSyncError extends Error {
  constructor(readonly code: "EVENT_HOST_MISMATCH" | "EVENT_SCOPE_CHANGED" | "EVENT_INVALID_RESPONSE", message: string) {
    super(message);
    this.name = "EventSyncError";
  }
}

const record = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const position = (value: unknown): value is number => typeof value === "number" && Number.isSafeInteger(value) && value >= 0;

function bounded(value: number, min: number, max: number): number {
  if (!Number.isSafeInteger(value) || value < min || value > max) throw new TypeError("Event synchronization options are outside their bounds");
  return value;
}

function invalid(): EventSyncError {
  return new EventSyncError("EVENT_INVALID_RESPONSE", "Invalid event snapshot or page");
}

function requireHost(actual: unknown, expected: string): void {
  if (actual !== expected) throw new EventSyncError("EVENT_HOST_MISMATCH", "The event source did not match the selected host");
}

function checkSnapshot(snapshot: unknown, hostId: string): asserts snapshot is Snapshot | RemoteSnapshot {
  if (!record(snapshot) || !position(snapshot.cursor)) throw invalid();
  if (hostId === "local") {
    if (Object.hasOwn(snapshot, "hostId")) throw new EventSyncError("EVENT_HOST_MISMATCH", "Expected a local event snapshot");
    if (!Array.isArray(snapshot.instances) || !Array.isArray(snapshot.tasks) || !(snapshot.settings === null || record(snapshot.settings))) throw invalid();
  } else {
    requireHost(snapshot.hostId, hostId);
    if (!Array.isArray(snapshot.items) || snapshot.items.length > 256) throw invalid();
  }
}

function checkPage(page: unknown, hostId: string, after: number, limit: number): asserts page is EventPage | RemoteEventPage {
  if (!record(page) || !position(page.cursor) || page.cursor < after || typeof page.hasMore !== "boolean"
    || page.hasMore && page.cursor === after || !Array.isArray(page.items) || page.items.length > limit) throw invalid();
  if (hostId !== "local") requireHost(page.hostId, hostId);
  else if (Object.hasOwn(page, "hostId")) throw new EventSyncError("EVENT_HOST_MISMATCH", "Expected a local event page");
  let last = after;
  for (const item of page.items as unknown[]) {
    if (record(item)) requireHost(item.hostId, hostId);
    if (!isDurableEvent(item, hostId) || item.seq <= last || item.seq > page.cursor) throw invalid();
    last = item.seq;
  }
}

function needsSnapshot(error: unknown): boolean {
  return error instanceof ApiError && error.status === 409 && error.body.code === "RESYNC_REQUIRED"
    || error instanceof DesktopRemoteError && error.code === "REMOTE_RESYNC_REQUIRED";
}

function retryable(error: unknown): boolean {
  if (error instanceof RequestAbortedError) return error.reason === "timeout";
  if (error instanceof ApiError) return error.status === 408 || error.status === 429 || error.status >= 500 && error.body.retryable;
  if (error instanceof DesktopRemoteError) {
    return error.retryable && error.status !== 401 && error.status !== 403 && ["REMOTE_TIMEOUT", "REMOTE_CONNECTION_FAILED",
      "REMOTE_RATE_LIMITED", "REMOTE_HTTP_FAILED", "REMOTE_HOST_BUSY"].includes(error.code);
  }
  return error instanceof TransportError && error.retryable;
}

async function pause(delay: number, signal: AbortSignal | undefined): Promise<void> {
  if (signal?.aborted) return;
  await new Promise<void>((resolve) => {
    const done = () => {
      clearTimeout(timer);
      signal?.removeEventListener("abort", done);
      resolve();
    };
    const timer = setTimeout(done, delay);
    signal?.addEventListener("abort", done, { once: true });
  });
}

export function watchEvents(transport: Transport, target: LocalEventTarget, options?: EventSyncOptions): AsyncGenerator<EventSyncUpdate<Snapshot, Event>>;
export function watchEvents(transport: Transport, target: RemoteEventTarget, options?: EventSyncOptions): AsyncGenerator<EventSyncUpdate<RemoteSnapshot, RemoteEvent>>;
export function watchEvents(transport: Transport, target: EventTarget, options?: EventSyncOptions): AsyncGenerator<EventSyncUpdate<Snapshot | RemoteSnapshot, Event | RemoteEvent>>;
export async function* watchEvents(transport: Transport, target: EventTarget, options: EventSyncOptions = {}): AsyncGenerator<EventSyncUpdate<Snapshot | RemoteSnapshot, Event | RemoteEvent>> {
  const remote = target.kind === "remote";
  const hostId = remote ? target.hostId : "local";
  if (remote && !/^[a-f0-9]{32}$/.test(hostId)) throw new TypeError("Expected a negotiated remote host identity");
  const pageSize = bounded(options.pageSize ?? 100, 1, 100);
  const interval = bounded(options.pollIntervalMs ?? 1000, 50, 60000);
  const retries = bounded(options.maxRetries ?? 6, 0, 16);
  const signal = options.signal;
  const revision = transport.sessionRevision;
  const get = async <Response>(path: string): Promise<Response> => {
    const requireScope = () => {
      requireActiveSignal(signal);
      if (transport.sessionRevision !== revision) throw new EventSyncError("EVENT_SCOPE_CHANGED", "Start a new snapshot after the authentication context changed");
    };
    requireScope();
    const value = await transport.request<Response>({ method: "GET", path }, signal ? { signal } : undefined);
    requireScope();
    return value;
  };
  const cursorFor = (next: number) => Object.freeze({ hostId, position: next });
  const prefix = remote ? "/api/v1/remote" : "/api/v1";
  let cursor: number | undefined;
  let attempt = 0;
  let resets = 0;
  while (!signal?.aborted) {
    let update: EventSyncUpdate<Snapshot | RemoteSnapshot, Event | RemoteEvent> | undefined;
    let delay = 0;
    try {
      if (cursor === undefined) {
        if (remote) {
          const host = await get<RemoteHost>(`${prefix}/host`);
          requireHost(host?.hostId, hostId);
          if (host.protocolVersion !== 1) throw invalid();
        }
        const snapshot = await get<unknown>(`${prefix}/snapshot`);
        checkSnapshot(snapshot, hostId);
        cursor = snapshot.cursor;
        update = { kind: "snapshot", snapshot, cursor: cursorFor(cursor) };
      } else {
        const after = cursor;
        const page = await get<unknown>(withQuery(`${prefix}/events`, { after, limit: pageSize }));
        checkPage(page, hostId, after, pageSize);
        cursor = page.cursor;
        resets = 0;
        if (cursor > after || attempt > 0) update = { kind: "events", items: page.items, cursor: cursorFor(cursor), hasMore: page.hasMore };
        if (!page.hasMore) delay = interval;
      }
      attempt = 0;
    } catch (error) {
      if (signal?.aborted) return;
      if (cursor !== undefined && needsSnapshot(error) && ++resets <= 3) {
        cursor = undefined;
        update = { kind: "resync", reason: "cursorInvalid" };
      } else if (retryable(error) && attempt < retries) {
        delay = Math.min(4000, 125 * 2 ** attempt++);
        update = { kind: "reconnecting", attempt, retryInMs: delay };
      } else {
        throw error;
      }
    }
    if (signal?.aborted) return;
    if (update) yield update;
    if (delay) await pause(delay, signal);
  }
}
