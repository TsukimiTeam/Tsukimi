import assert from "node:assert/strict";
import test from "node:test";
import { ApiError, DesktopRemoteTransport, EventSyncError, TransportError, watchEvents } from "../../packages/sdk/dist/index.js";

const firstHost = "a".repeat(32);
const secondHost = "b".repeat(32);
const snapshot = (cursor) => ({ cursor, instances: [], tasks: [], settings: null });
const event = (seq, hostId = "local") => ({ seq, hostId, timestamp: seq, type: "instance.imported",
  instanceId: "c".repeat(32), taskId: null, data: {} });
const error = (status, code) => new ApiError(status, { code, message: code, detail: null, retryable: true,
  suggestedActions: [], requestId: "phase08-event-fixture" });
const value = async (updates) => {
  const result = await updates.next();
  assert.equal(result.done, false);
  return result.value;
};

test("watch replays the identical read cursor after transport loss, advances filtered pages and resnapshots on 409", { timeout: 5000 }, async () => {
  const responses = [snapshot(10), new TransportError("TRANSPORT_UNAVAILABLE", "fixture loss", true),
    { items: [], cursor: 12, hasMore: true }, { items: [event(14)], cursor: 15, hasMore: false },
    error(409, "RESYNC_REQUIRED"), snapshot(2)];
  const paths = [];
  const controller = new AbortController();
  const updates = watchEvents({
    async request({ method, path }, { signal }) {
      assert.equal(method, "GET");
      assert.equal(signal, controller.signal);
      paths.push(path);
      const result = responses.shift();
      if (result instanceof Error) throw result;
      return result;
    },
  }, { kind: "local" }, { signal: controller.signal, pollIntervalMs: 50, pageSize: 2 });
  assert.deepEqual(await value(updates), { kind: "snapshot", snapshot: snapshot(10), cursor: { hostId: "local", position: 10 } });
  assert.deepEqual(await value(updates), { kind: "reconnecting", attempt: 1, retryInMs: 125 });
  assert.deepEqual(await value(updates), { kind: "events", items: [], cursor: { hostId: "local", position: 12 }, hasMore: true });
  assert.deepEqual(await value(updates), { kind: "events", items: [event(14)], cursor: { hostId: "local", position: 15 }, hasMore: false });
  assert.deepEqual(await value(updates), { kind: "resync", reason: "cursorInvalid" });
  assert.deepEqual(await value(updates), { kind: "snapshot", snapshot: snapshot(2), cursor: { hostId: "local", position: 2 } });
  controller.abort();
  assert.equal((await updates.next()).done, true);
  assert.deepEqual(paths, ["/api/v1/snapshot", "/api/v1/events?after=10&limit=2", "/api/v1/events?after=10&limit=2",
    "/api/v1/events?after=12&limit=2", "/api/v1/events?after=15&limit=2", "/api/v1/snapshot"]);
});

test("watch stops rather than retrying 401/403 or publishing events after an authentication revision", async () => {
  for (const status of [401, 403]) {
    let requests = 0;
    const failure = error(status, "AUTH_DENIED");
    const updates = watchEvents({ async request() { if (++requests === 1) return snapshot(10); throw failure; } }, { kind: "local" });
    assert.equal((await value(updates)).kind, "snapshot");
    await assert.rejects(updates.next(), (cause) => cause === failure);
    assert.equal(requests, 2);
  }
  const transport = { sessionRevision: 0, async request({ path }) {
    if (path.endsWith("/snapshot")) return snapshot(10);
    this.sessionRevision++;
    return { items: [event(11)], cursor: 11, hasMore: false };
  } };
  const updates = watchEvents(transport, { kind: "local" });
  assert.equal((await value(updates)).kind, "snapshot");
  await assert.rejects(updates.next(), (cause) => cause instanceof EventSyncError && cause.code === "EVENT_SCOPE_CHANGED");
});

test("remote watch binds a named desktop host and rejects a different event identity without moving its cursor", async () => {
  const calls = [];
  const transport = new DesktopRemoteTransport(async (_command, { action }) => {
    calls.push(action);
    if (action.operation === "host") return { hostId: firstHost, protocolVersion: 1, role: "viewer", version: "0.1.0", capabilities: [] };
    if (action.operation === "snapshot") return { hostId: firstHost, items: [], cursor: 4 };
    return { hostId: firstHost, cursor: 5, hasMore: false, items: [event(5, secondHost)] };
  }, "alpha");
  const updates = watchEvents(transport, { kind: "remote", hostId: firstHost });
  assert.deepEqual((await value(updates)).cursor, { hostId: firstHost, position: 4 });
  await assert.rejects(updates.next(), { code: "REMOTE_HOST_MISMATCH" });
  assert.equal(transport.cursor, undefined);
  assert.deepEqual(calls, [{ operation: "host", host: "alpha" }, { operation: "snapshot", host: "alpha" },
    { operation: "events", host: "alpha", hostId: firstHost, after: 4, limit: 100 }]);
});

test("watch fails closed on non-increasing sequences, a stalled continuation and incompatible host identity", async () => {
  for (const page of [
    { items: [event(12), event(11)], cursor: 12, hasMore: false },
    { items: [], cursor: 10, hasMore: true },
    { items: [event(12)], cursor: 11, hasMore: false },
  ]) {
    const updates = watchEvents({ async request({ path }) { return path.endsWith("/snapshot") ? snapshot(10) : page; } }, { kind: "local" });
    assert.equal((await value(updates)).kind, "snapshot");
    await assert.rejects(updates.next(), { code: "EVENT_INVALID_RESPONSE" });
  }
  const paths = [];
  const wrong = watchEvents({ async request({ path }) { paths.push(path); return { hostId: secondHost, protocolVersion: 1 }; } },
    { kind: "remote", hostId: firstHost });
  await assert.rejects(wrong.next(), { code: "EVENT_HOST_MISMATCH" });
  assert.deepEqual(paths, ["/api/v1/remote/host"]);
});

test("watch bounds consecutive retries and consecutive cursor resets", { timeout: 5000 }, async () => {
  let attempts = 0;
  const offline = watchEvents({ async request() { attempts++; throw new TransportError("TRANSPORT_UNAVAILABLE", "offline", true); } },
    { kind: "local" }, { maxRetries: 1 });
  assert.equal((await value(offline)).kind, "reconnecting");
  await assert.rejects(offline.next(), { code: "TRANSPORT_UNAVAILABLE" });
  assert.equal(attempts, 2);
  const stale = watchEvents({ async request({ path }) {
    if (path.endsWith("/snapshot")) return snapshot(10);
    throw error(409, "RESYNC_REQUIRED");
  } }, { kind: "local" });
  for (let resets = 0; resets < 3; resets++) {
    assert.equal((await value(stale)).kind, "snapshot");
    assert.equal((await value(stale)).kind, "resync");
  }
  assert.equal((await value(stale)).kind, "snapshot");
  await assert.rejects(stale.next(), { status: 409 });
});
