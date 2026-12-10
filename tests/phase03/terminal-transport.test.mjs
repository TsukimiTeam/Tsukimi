import assert from "node:assert/strict";
import { once } from "node:events";
import { createServer } from "node:http";
import test from "node:test";
import { ApiError, DesktopTransport, HttpTransport, TsukimiClient } from "../../packages/sdk/dist/index.js";

const instanceId = "a".repeat(32);
const sessionId = "b".repeat(32);
const denial = { code: "LOCAL_AUTHORIZATION_REQUIRED", message: "Current-user IPC required", detail: null,
  retryable: false, suggestedActions: [], requestId: "terminal-transport-contract" };

test("terminal input is sent once after an uncertain HTTP delivery and never moved to URL or retried", async (context) => {
  let received = 0;
  const endpoint = `/api/v1/instances/${instanceId}/terminal/input`;
  const submitted = { sessionId, input: "中文输入\r", confirmed: true };
  const server = createServer(async (request) => {
    received++;
    assert.equal(request.url, endpoint);
    assert.equal(request.method, "POST");
    assert.equal(request.headers["idempotency-key"], "uncertain-input");
    const chunks = [];
    for await (const chunk of request) chunks.push(chunk);
    assert.deepEqual(JSON.parse(Buffer.concat(chunks).toString("utf8")), submitted);
    request.socket.destroy();
  });
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  context.after(() => new Promise((resolve) => { server.close(resolve); server.closeAllConnections(); }));
  const baseUrl = `http://127.0.0.1:${server.address().port}`;
  const client = new TsukimiClient(new HttpTransport({ baseUrl, origin: baseUrl, timeoutMs: 1000 }));
  await assert.rejects(client.sendTerminalInput(instanceId, submitted, "uncertain-input"), /fetch failed/);
  assert.equal(received, 1);
});

test("desktop terminal operations preserve the explicit session and return authorization failure without fallback", async () => {
  const calls = [];
  const client = new TsukimiClient(new DesktopTransport(async (command, arguments_) => {
    calls.push({ command, request: arguments_.request });
    return { status: 403, body: denial };
  }));
  const input = { sessionId, input: "单次中文输入\u0003", confirmed: true };
  await assert.rejects(client.sendTerminalInput(instanceId, input, "scoped-input"),
    (error) => error instanceof ApiError && error.status === 403 && error.body.code === denial.code);
  assert.deepEqual(calls, [{ command: "api_request", request: { method: "POST", path: `/api/v1/instances/${instanceId}/terminal/input`,
    body: input, idempotencyKey: "scoped-input" } }]);
});

test("an explicit unknown input receipt remains unknown and does not cause SDK replay", async () => {
  let calls = 0;
  const receipt = { sessionId, deliveryState: "unknown", errorCode: null };
  const client = new TsukimiClient(new DesktopTransport(async () => {
    calls++;
    return { status: 200, body: receipt };
  }));
  const result = await client.sendTerminalInput(instanceId, { sessionId, input: "uncertain-contract-only\r", confirmed: true }, "unknown-receipt");
  assert.deepEqual(result, receipt);
  assert.equal(calls, 1);
});
