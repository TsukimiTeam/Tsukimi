import type { Event, StreamMessage } from "@tsukimi/types";
import { eventTypes } from "./event-types.js";
import { requireActiveSignal, serviceOrigin } from "./transport.js";
import type { RequestOptions } from "./transport.js";

const durableTypes: ReadonlySet<string> = new Set(eventTypes);
const remoteTypes: ReadonlySet<string> = new Set([
  "instance.registered", "instance.imported", "instance.forgotten", "instance.starting",
  "instance.started", "instance.startFailed", "instance.exited", "instance.stopped",
  "instance.ownerInterrupted", "instance.stopRequested", "instance.bridgeConnectivity",
]);
const remoteId = (value: unknown): value is string => typeof value === "string" && /^[a-f0-9]{32}$/.test(value);
const count = (value: unknown, min = 0): value is number => typeof value === "number" && Number.isSafeInteger(value) && value >= min;
const object = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const identifier = (value: unknown): boolean => value === null || typeof value === "string";
const exact = (value: Record<string, unknown>, keys: string[]): boolean => Object.keys(value).length === keys.length && keys.every((key) => Object.hasOwn(value, key));

export function isDurableEvent(event: unknown, expectedHostId: string): event is Event {
  const remote = expectedHostId !== "local";
  return object(event) && exact(event, ["seq", "timestamp", "type", "hostId", "instanceId", "taskId", "data"])
    && count(event.seq, 1) && count(event.timestamp) && typeof event.type === "string" && durableTypes.has(event.type)
    && event.hostId === expectedHostId && identifier(event.instanceId) && identifier(event.taskId) && object(event.data)
    && (!remote || remoteId(expectedHostId) && remoteTypes.has(event.type) && remoteId(event.instanceId) && event.taskId === null && exact(event.data, []));
}

export function eventStreamUrl(baseUrl: string, after = 0): string {
  if (!count(after)) throw new TypeError("Expected a nonnegative safe event cursor");
  const url = new URL("/api/v1/events/ws", serviceOrigin(baseUrl));
  url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
  url.searchParams.set("after", String(after));
  return url.href;
}

export function remoteEventStreamUrl(baseUrl: string, hostId: string, after = 0): string {
  if (!remoteId(hostId)) throw new TypeError("Expected a negotiated remote host identity");
  if (!count(after)) throw new TypeError("Expected a nonnegative safe event cursor");
  const url = new URL("/api/v1/remote/events/ws", serviceOrigin(baseUrl));
  if (url.protocol !== "https:") throw new TypeError("Remote events require HTTPS");
  url.protocol = "wss:";
  url.searchParams.set("hostId", hostId);
  url.searchParams.set("after", String(after));
  return url.href;
}

export function parseStreamFrame(text: string, expectedHostId = "local"): StreamMessage {
  const remote = expectedHostId !== "local";
  if (remote && !remoteId(expectedHostId)) throw new TypeError("Expected a negotiated remote host identity");
  if (typeof text !== "string" || !text.length || text.length > 256 * 1024) throw new TypeError("Invalid event frame size or encoding");
  const frame: unknown = JSON.parse(text);
  if (object(frame)) {
    switch (frame.kind) {
      case "resync":
        if (exact(frame, ["kind", "reason"]) && typeof frame.reason === "string" && /^[a-z0-9_]{1,80}$/.test(frame.reason)) return frame as StreamMessage;
        break;
      case "telemetry":
        if (!remote && exact(frame, ["kind", "uptimeMs", "activeSessions"]) && count(frame.uptimeMs) && count(frame.activeSessions)) return frame as StreamMessage;
        break;
      case "log":
        if (!remote && exact(frame, ["kind", "level", "message"]) && frame.level === "info" && typeof frame.message === "string") return frame as StreamMessage;
        break;
      case "event":
        if (exact(frame, ["kind", "event"]) && isDurableEvent(frame.event, expectedHostId)) return { kind: "event", event: frame.event };
        break;
    }
  }
  throw new TypeError("Unrecognized event frame for protocol v1");
}

function openStream(url: string, expectedHostId: string, after: number, receive: (message: StreamMessage) => void, options?: RequestOptions): WebSocket {
  const signal = options?.signal;
  requireActiveSignal(signal);
  const socket = new WebSocket(url);
  let last = after;
  let stopped = false;
  const stop = (code: number, reason: string) => {
    stopped = true;
    socket.close(code, reason);
  };
  const abort = () => stop(1000, "Client stopped");
  signal?.addEventListener("abort", abort, { once: true });
  socket.addEventListener("close", () => {
    stopped = true;
    signal?.removeEventListener("abort", abort);
  }, { once: true });
  socket.addEventListener("message", ({ data }: MessageEvent<unknown>) => {
    if (stopped) return;
    let frame: StreamMessage;
    try {
      if (typeof data !== "string") throw new TypeError();
      frame = parseStreamFrame(data, expectedHostId);
      if (frame.kind === "event") {
        if (frame.event.seq <= last) throw new TypeError();
        last = frame.event.seq;
      }
    } catch {
      stop(4002, "Invalid v1 frame");
      return;
    }
    if (frame.kind === "resync") stop(1000, "Snapshot required");
    receive(frame);
  });
  return socket;
}

export function openEventStream(after: number, receive: (message: StreamMessage) => void, options?: RequestOptions): WebSocket {
  if (!globalThis.location) throw new Error("Browser origin required to open a cookie-authenticated WebSocket");
  return openStream(eventStreamUrl(globalThis.location.origin, after), "local", after, receive, options);
}

export function openRemoteEventStream(hostId: string, after: number, receive: (message: StreamMessage) => void, options?: RequestOptions): WebSocket {
  if (!globalThis.location) throw new Error("Browser origin required to open a cookie-authenticated WebSocket");
  return openStream(remoteEventStreamUrl(globalThis.location.origin, hostId, after), hostId, after, receive, options);
}
