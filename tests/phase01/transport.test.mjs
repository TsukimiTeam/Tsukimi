import assert from "node:assert/strict";
import { once } from "node:events";
import { createServer } from "node:http";
import test from "node:test";
import { ApiError, DesktopTransport, HttpTransport, TsukimiClient, withQuery } from "../../packages/sdk/dist/index.js";

const requestId = "transport-unit-test";
const denied = { code: "denied", message: "No session", detail: null, retryable: false, suggestedActions: [], requestId };

async function fixture(context, handler) {
  const server = createServer(handler);
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  context.after(() => new Promise((resolve) => { server.close(resolve); server.closeAllConnections(); }));
  return `http://127.0.0.1:${server.address().port}`;
}

test("HTTP transport honors the session, origin, query, JSON and idempotency contract over loopback", async (context) => {
  const calls = [];
  const origin = await fixture(context, async (req, res) => {
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    calls.push({ method: req.method, path: req.url, headers: req.headers, text: Buffer.concat(chunks).toString("utf8") });
    res.setHeader("Content-Type", "application/json");
    if (req.url === "/api/v1/auth/login") {
      res.setHeader("Set-Cookie", "tsukimi_session=unit; Path=/api/v1; SameSite=Strict; HttpOnly");
      res.end(JSON.stringify({ csrfToken: "unit-csrf", expiresAt: 2_000_000_000, role: "admin" }));
    } else if (req.url === "/api/v1/health") {
      res.writeHead(401); res.end(JSON.stringify(denied));
    } else res.end(JSON.stringify({ ok: true }));
  });
  const client = new TsukimiClient(new HttpTransport({ baseUrl: origin, origin }));
  await client.login({ password: "only-a-fixture" });
  await client.updateSettings({ locale: "zh-CN" }, "operation-1");
  await client.events({ after: 11, limit: 2 });
  await client.logout({});
  await assert.rejects(client.health(), (error) => error instanceof ApiError && error.status === 401 && error.body.requestId === requestId);
  assert.equal(calls[0].headers["x-csrf-token"], undefined);
  assert.equal(calls[1].method, "PUT");
  assert.equal(calls[1].headers["content-type"], "application/json");
  assert.equal(calls[1].headers["x-tsukimi-protocol"], "1");
  assert.equal(calls[1].headers["idempotency-key"], "operation-1");
  assert.equal(calls[1].headers.origin, origin);
  assert.equal(calls[1].headers.cookie, "tsukimi_session=unit");
  assert.equal(calls[1].headers["x-csrf-token"], "unit-csrf");
  assert.equal(calls[1].text, JSON.stringify({ locale: "zh-CN" }));
  assert.equal(calls[2].path, "/api/v1/events?after=11&limit=2");
  assert.equal(calls[2].headers["x-csrf-token"], undefined);
  assert.equal(calls[3].text, "{}");
  assert.equal(calls[4].headers.cookie, undefined);
  assert.ok(calls.every(({ path }) => !path.includes("unit-csrf") && !path.includes("session=")));
});

test("HTTP transport confines the base, rejects redirects and does not expose unrelated error bodies", async (context) => {
  let redirected = 0;
  const origin = await fixture(context, (req, res) => {
    if (req.url === "/api/v1/health") { res.writeHead(302, { Location: "/different" }); res.end(); }
    else if (req.url === "/different") { redirected++; res.end(); }
    else { res.writeHead(503); res.end("unrelated-internal-output"); }
  });
  const transport = new HttpTransport({ baseUrl: origin, timeoutMs: 3000 });
  const client = new TsukimiClient(transport);
  for (const value of [`${origin}/path`, `${origin}?token=x`, `file:///tmp/owner`, "https://user:pass@localhost"]) {
    assert.throws(() => new HttpTransport({ baseUrl: value }));
  }
  assert.throws(() => new HttpTransport({ baseUrl: origin, origin: "http://localhost" }));
  for (const after of [-1, Infinity, Number.MAX_SAFE_INTEGER + 1]) assert.throws(() => withQuery("/api/v1/events", { after }));
  await assert.rejects(transport.request({ method: "GET", path: "//other.test/api/v1/health" }), /inside/);
  await assert.rejects(transport.request({ method: "GET", path: "/api/v1/%2e%2e/unregistered" }), /inside/);
  await assert.rejects(client.health());
  assert.equal(redirected, 0);
  await assert.rejects(client.settings(), (error) => error instanceof ApiError && error.status === 503 && error.body.code === "INVALID_ERROR_RESPONSE" && !String(error).includes("unrelated-internal-output"));
});

test("desktop forwards the same request through one restricted invoke and returns typed errors", async () => {
  const calls = [];
  const client = new TsukimiClient(new DesktopTransport(async (command, args) => {
    calls.push([command, args]);
    return args.request.method === "PUT" ? { status: 403, body: denied } : { status: 200, body: { items: [], cursor: 2, hasMore: false } };
  }));
  assert.deepEqual(await client.tasks({ after: 2 }), { items: [], cursor: 2, hasMore: false });
  await assert.rejects(client.updateSettings({ theme: "dark" }, "desk-test"), (error) => error instanceof ApiError && error.body.code === "denied");
  assert.deepEqual(calls, [["api_request", { request: { method: "GET", path: "/api/v1/tasks?after=2" } }],
    ["api_request", { request: { method: "PUT", path: "/api/v1/settings", body: { theme: "dark" }, idempotencyKey: "desk-test" } }]]);
});
