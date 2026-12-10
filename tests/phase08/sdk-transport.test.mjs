import assert from "node:assert/strict";
import { ReadableStream } from "node:stream/web";
import test from "node:test";
import { setImmediate } from "node:timers/promises";
import { DesktopRemoteTransport, DesktopTransport, HttpTransport, RequestAbortedError, TsukimiClient, withRequestOptions } from "../../packages/sdk/dist/index.js";

const baseUrl = "http://127.0.0.1:17321";
const hostId = "a".repeat(32);
const remoteSnapshot = { method: "GET", path: "/api/v1/remote/snapshot" };
const cancelled = (dispatched, reason = "aborted") => (error) =>
  error instanceof RequestAbortedError && error.dispatched === dispatched && error.reason === reason;

test("a pre-aborted generated call dispatches neither HTTP, IPC nor desktop remote", async () => {
  const calls = [];
  const send = async (...args) => { calls.push(args); throw new Error("unexpected dispatch"); };
  const signal = AbortSignal.abort();
  const http = new TsukimiClient(withRequestOptions(new HttpTransport({ baseUrl, fetch: send }), { signal }));
  const desktop = new TsukimiClient(withRequestOptions(new DesktopTransport(send), { signal }));
  const remote = new DesktopRemoteTransport(send, "alpha");
  await assert.rejects(http.updateSettings({ theme: "dark" }, "unused-phase08"), cancelled(false));
  await assert.rejects(desktop.snapshot(), cancelled(false));
  await assert.rejects(remote.request(remoteSnapshot, { signal }), cancelled(false));
  assert.deepEqual(calls, []);
});

test("a dispatched IPC write may complete after abandonment, and task cancellation remains explicit", { timeout: 5000 }, async () => {
  const calls = [];
  const entered = Promise.withResolvers();
  const commit = Promise.withResolvers();
  let committed = false;
  const transport = new DesktopTransport(async (command, args) => {
    calls.push({ command, args });
    if (args.request.method === "PUT") {
      entered.resolve();
      await commit.promise;
      committed = true;
    }
    return { status: 200, body: {} };
  });
  const controller = new AbortController();
  const client = new TsukimiClient(withRequestOptions(transport, { signal: controller.signal }));
  const result = client.updateSettings({ theme: "dark" }, "phase08-write");
  await entered.promise;
  controller.abort();
  await assert.rejects(result, cancelled(true));
  assert.equal(committed, false);
  assert.deepEqual(calls, [{ command: "api_request", args: { request: {
    method: "PUT", path: "/api/v1/settings", body: { theme: "dark" }, idempotencyKey: "phase08-write",
  } } }]);
  commit.resolve();
  await setImmediate();
  assert.equal(committed, true);
  assert.equal(calls.length, 1);
  const taskId = "1".repeat(32);
  await new TsukimiClient(transport).cancelTask(taskId, {}, "phase08-explicit-cancel");
  assert.deepEqual(calls[1], { command: "api_request", args: { request: {
    method: "POST", path: `/api/v1/tasks/${taskId}/cancel`, body: {}, idempotencyKey: "phase08-explicit-cancel",
  } } });
});

test("HTTP cancellation during body reads releases the reader; timeout has a distinct outcome", { timeout: 5000 }, async () => {
  for (const reason of ["aborted", "timeout"]) {
    const reading = Promise.withResolvers();
    const released = Promise.withResolvers();
    const controller = new AbortController();
    const body = new ReadableStream({
      start(writer) { writer.enqueue(new TextEncoder().encode("{")); },
      pull() { reading.resolve(); },
      cancel() { released.resolve(); },
    }, { highWaterMark: 0 });
    let forwardedSignal;
    const transport = new HttpTransport({ baseUrl, timeoutMs: reason === "timeout" ? 300 : 4000,
      fetch: async (_url, options) => {
        forwardedSignal = options.signal;
        return new Response(body, { headers: { "Content-Type": "application/json" } });
      },
    });
    const result = transport.request({ method: "GET", path: "/api/v1/settings" }, { signal: controller.signal });
    const outcome = assert.rejects(result, cancelled(true, reason));
    await reading.promise;
    if (reason === "aborted") controller.abort();
    await outcome;
    await released.promise;
    assert.equal(forwardedSignal.aborted, true);
    assert.equal(body.locked, false);
  }
});

test("an abandoned desktop remote page does not advance the cursor after its late completion", { timeout: 5000 }, async () => {
  const entered = Promise.withResolvers();
  const finish = Promise.withResolvers();
  let snapshots = 0;
  const transport = new DesktopRemoteTransport(async (command, { action }) => {
    assert.equal(command, "remote_host_request");
    if (action.operation === "snapshot") return { hostId, items: [], cursor: ++snapshots === 1 ? 3 : 8 };
    assert.deepEqual(action, { operation: "events", host: "alpha", hostId, after: 3, limit: 2 });
    entered.resolve();
    await finish.promise;
    return { hostId, items: [], cursor: 7, hasMore: false };
  }, "alpha");
  await transport.request(remoteSnapshot);
  const prior = transport.cursor;
  const controller = new AbortController();
  const result = transport.poll(prior, 2, { signal: controller.signal });
  await entered.promise;
  controller.abort();
  await assert.rejects(result, cancelled(true));
  assert.equal(transport.cursor, undefined);
  await assert.rejects(transport.request(remoteSnapshot), { code: "REMOTE_HOST_BUSY" });
  finish.resolve();
  await setImmediate();
  assert.equal(transport.cursor, undefined);
  await assert.rejects(transport.poll(prior, 2), { code: "REMOTE_RESYNC_REQUIRED" });
  await transport.request(remoteSnapshot);
  assert.deepEqual(transport.cursor, { host: "alpha", hostId, position: 8 });
});

test("an abandoned HTTP login never accepts late session metadata or races a new request", { timeout: 5000 }, async () => {
  const entered = Promise.withResolvers();
  const release = Promise.withResolvers();
  let sessions = 0;
  let followups = 0;
  const cookieName = "tsukimi_session";
  const transport = new HttpTransport({ baseUrl, onSession: () => sessions++, fetch: async (url, options) => {
    if (url.pathname === "/api/v1/auth/login") {
      entered.resolve();
      await release.promise;
      return Response.json({ csrfToken: "c".repeat(64), expiresAt: 2_000_000_000, role: "admin" },
        { headers: { "Set-Cookie": `${cookieName}=${"f".repeat(64)}; HttpOnly; Path=/api/v1; SameSite=Strict` } });
    }
    assert.equal(options.headers.has("Cookie"), false);
    assert.equal(options.headers.has("X-CSRF-Token"), false);
    followups++;
    return Response.json({});
  } });
  const controller = new AbortController();
  const cancelling = new TsukimiClient(withRequestOptions(transport, { signal: controller.signal }));
  const result = cancelling.login({ password: "phase08 local fixture" });
  await entered.promise;
  controller.abort();
  await assert.rejects(result, cancelled(true));
  const client = new TsukimiClient(transport);
  await assert.rejects(client.health(), { code: "AUTH_TRANSITION_PENDING" });
  release.resolve();
  await setImmediate();
  await client.updateSettings({ theme: "light" }, "phase08-session-fixture");
  assert.equal(followups, 1);
  assert.equal(sessions, 0);
});

test("HTTP rejects an oversized streamed JSON body even without Content-Length", async () => {
  let cancelledBody = false;
  const chunk = new Uint8Array(1024 * 1024);
  const body = new ReadableStream({
    pull(writer) { writer.enqueue(chunk); },
    cancel() { cancelledBody = true; },
  }, { highWaterMark: 0 });
  const transport = new HttpTransport({ baseUrl, fetch: async () => new Response(body, { headers: { "Content-Type": "application/json" } }) });
  await assert.rejects(transport.request({ method: "GET", path: "/api/v1/snapshot" }), { code: "HTTP_RESPONSE_LIMIT" });
  assert.equal(cancelledBody, true);
  assert.equal(body.locked, false);
});
