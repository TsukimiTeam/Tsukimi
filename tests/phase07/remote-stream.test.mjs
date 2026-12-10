import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import Ajv2020 from "ajv/dist/2020.js";
import { eventStreamUrl, HttpTransport, parseStreamFrame, remoteEventStreamUrl, TsukimiClient } from "../../packages/sdk/dist/index.js";
import { standaloneSchema } from "../../scripts/contract-schema.mjs";

const hostId = "a".repeat(32);
const other = "b".repeat(32);
const message = { kind: "event", event: { seq: 2, timestamp: 1, type: "instance.imported", hostId, instanceId: other, taskId: null, data: {} } };

test("remote WSS URL is canonical, scope-bound and contains no credential", () => {
  const url = new URL(remoteEventStreamUrl("https://127.0.0.1:17321", hostId, 40));
  assert.equal(url.protocol, "wss:");
  assert.equal(url.pathname, "/api/v1/remote/events/ws");
  assert.deepEqual([...url.searchParams], [["hostId", hostId], ["after", "40"]]);
  assert.throws(() => remoteEventStreamUrl("http://127.0.0.1:17321", hostId));
  assert.throws(() => remoteEventStreamUrl("https://user@127.0.0.1:17321", hostId));
  assert.throws(() => remoteEventStreamUrl("https://127.0.0.1:17321", "local"));
  assert.throws(() => remoteEventStreamUrl("https://127.0.0.1:17321", hostId, Number.MAX_SAFE_INTEGER + 1));
  assert.equal(eventStreamUrl("http://127.0.0.1:17321"), "ws://127.0.0.1:17321/api/v1/events/ws?after=0");
});

test("remote frame parser and strict DTO reject cross-host or unredacted frame content", async () => {
  const api = JSON.parse(await readFile(new URL("../../schemas/openapi.json", import.meta.url), "utf8"));
  const validate = new Ajv2020({ strict: true }).compile(standaloneSchema(api, "RemoteStreamMessage"));
  assert.equal(validate(message), true);
  assert.deepEqual(parseStreamFrame(JSON.stringify(message), hostId), message);
  assert.throws(() => parseStreamFrame(JSON.stringify(message)));
  assert.throws(() => parseStreamFrame(JSON.stringify(message), other));
  assert.throws(() => parseStreamFrame("{", hostId));
  for (const bad of [
    { kind: "log", level: "info", message: "local only" },
    { kind: "telemetry", uptimeMs: 1, activeSessions: 1 },
    { ...message, event: { ...message.event, hostId: "local" } },
    { ...message, event: { ...message.event, data: { extra: "local only" } } },
    { ...message, event: { ...message.event, type: "task.succeeded", taskId: other } },
  ]) {
    assert.equal(validate(bad), false);
    assert.throws(() => parseStreamFrame(JSON.stringify(bad), hostId));
  }
  const resync = { kind: "resync", reason: "replay_window_exceeded" };
  assert.equal(validate(resync), true);
  assert.deepEqual(parseStreamFrame(JSON.stringify(resync), hostId), resync);
});

test("browser HTTP transport negotiates a remote identity and pins it across requests", async () => {
  const authority = "https://127.0.0.1:17321";
  let responseHost = hostId;
  const calls = [];
  const sdk = new TsukimiClient(new HttpTransport({
    baseUrl: authority,
    fetch: async (url, options) => {
      calls.push({ path: url.pathname, headers: options.headers });
      const body = url.pathname.endsWith("/host") ? { hostId: responseHost, protocolVersion: 1 } : { hostId: responseHost, cursor: 0, items: [] };
      return Response.json(body, { headers: { "X-Tsukimi-Host-Id": responseHost } });
    },
  }));
  await assert.rejects(sdk.remoteSnapshot(), /Negotiate/);
  assert.equal(calls.length, 0);
  assert.equal((await sdk.remoteHost()).hostId, hostId);
  assert.equal(calls[0].headers.has("X-Tsukimi-Host-Id"), false);
  assert.equal((await sdk.remoteSnapshot()).hostId, hostId);
  assert.equal(calls[1].headers.get("X-Tsukimi-Host-Id"), hostId);
  responseHost = other;
  await assert.rejects(sdk.remoteSnapshot(), /identity changed/);
  await assert.rejects(sdk.remoteHost(), /identity changed/);
});
