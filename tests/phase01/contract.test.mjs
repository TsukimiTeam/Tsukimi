import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFile, readdir } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import test from "node:test";
import Ajv2020 from "ajv/dist/2020.js";
import { createDevelopmentMock } from "../../packages/mock/dist/index.js";
import { eventStreamUrl, parseStreamFrame, TsukimiClient } from "../../packages/sdk/dist/index.js";

const root = new URL("../../", import.meta.url);
const load = async (path) => JSON.parse(await readFile(new URL(path, root), "utf8"));
const health = { status: "ok", protocolVersion: 1, version: "contract-test" };

test("OpenAPI regenerates the checked-in SDK, mock operations, event/config schemas and types without drift", () => {
  const script = fileURLToPath(new URL("scripts/contracts.mjs", root));
  const report = execFileSync(process.execPath, [script, "--check"], { encoding: "utf8", timeout: 15_000 });
  assert.match(report, /no drift/);
});

test("standalone schemas compile without network references and agree with the frame decoder", async () => {
  const ajv = new Ajv2020({ strict: true });
  const eventValidator = ajv.compile(await load("schemas/event.schema.json"));
  const streamValidator = ajv.compile(await load("schemas/stream.schema.json"));
  const configValidator = ajv.compile(await load("schemas/config.schema.json"));
  const bridgeValidator = ajv.compile(await load("schemas/bridge.schema.json"));
  const event = { seq: 7, timestamp: 1000, type: "task.running", hostId: "local", instanceId: null, taskId: "a".repeat(32), data: {} };
  assert.ok(eventValidator(event));
  for (const frame of [{ kind: "event", event }, { kind: "resync", reason: "buffer_overflow" },
    { kind: "telemetry", uptimeMs: 12, activeSessions: 3 }, { kind: "log", level: "info", message: "committed" }]) {
    assert.ok(streamValidator(frame));
    assert.deepEqual(parseStreamFrame(JSON.stringify(frame)), frame);
  }
  for (const frame of [{ kind: "event", event: { ...event, seq: 0 } }, { kind: "event", event: { ...event, type: "unknown" } },
    { kind: "telemetry", seq: 9, uptimeMs: 2, activeSessions: 1 }, { kind: "resync", reason: "" }, { kind: "log", message: "incomplete" }]) {
    assert.equal(streamValidator(frame), false);
    assert.throws(() => parseStreamFrame(JSON.stringify(frame)));
  }
  const settings = { schemaVersion: 1, revision: 2, locale: "zh-CN", theme: "system", onboardingComplete: false,
    installStrategy: "hybrid", runtimeMode: "managed", runtimeRoot: null, projectRoot: null, dataRoot: null };
  assert.ok(configValidator(settings));
  assert.equal(configValidator({ ...settings, schemaVersion: 2 }), false);
  const api = await load("schemas/openapi.json");
  const { standaloneSchema } = await import("../../scripts/contract-schema.mjs");
  const instanceValidator = ajv.compile(standaloneSchema(api, "Instance"));
  assert.ok(instanceValidator({ id: "5".repeat(32), index: 1, name: "月见", framework: "test", projectPath: "/contract-only",
    overrides: {}, effectiveSettings: null, desiredState: "stopped", observedState: "unknown", bridgeConnectivity: "unavailable", createdAt: 1 }));
  const hello = { kind: "hello", protocolVersion: 1, instanceId: "1".repeat(32), sessionId: "2".repeat(32), runtimeId: "4".repeat(32),
    challenge: "2".repeat(64), proof: "3".repeat(64), capabilities: ["runtime.snapshot"] };
  assert.ok(bridgeValidator(hello));
  assert.equal(bridgeValidator({ ...hello, sessionId: "test-session" }), false);
  assert.equal(bridgeValidator({ ...hello, protocolVersion: 2 }), false);
  assert.equal(bridgeValidator({ ...hello, command: "unregistered" }), false);
});

test("WebSocket URLs contain only safe integer cursors, never credentials; malformed frames fail closed", () => {
  assert.equal(eventStreamUrl("https://localhost:3000", 17), "wss://localhost:3000/api/v1/events/ws?after=17");
  assert.equal(eventStreamUrl("http://127.0.0.1:12345"), "ws://127.0.0.1:12345/api/v1/events/ws?after=0");
  for (const cursor of [-1, 1.5, Number.MAX_SAFE_INTEGER + 1]) assert.throws(() => eventStreamUrl("http://localhost", cursor));
  assert.throws(() => eventStreamUrl("https://localhost/?token=not-allowed"));
  assert.throws(() => parseStreamFrame("{"));
  assert.throws(() => parseStreamFrame(" ".repeat(256 * 1024 + 1)));
});

test("development scenarios cannot silently serve unknown routes, invalid responses or untyped writes", async () => {
  const scenario = { method: "GET", path: "/api/v1/health", reply: health };
  assert.throws(() => createDevelopmentMock("production", [scenario]), /unavailable/);
  assert.throws(() => createDevelopmentMock("test", [{ ...scenario, path: "/api/v1/not-registered" }]), /unknown/);
  assert.throws(() => createDevelopmentMock("test", [{ ...scenario, reply: { status: "invented" } }]), /violates Health/);
  assert.throws(() => createDevelopmentMock("test", [{ method: "GET", path: "/api/v1/tasks?limit=101", reply: {} }]), /query/);
  const accepted = { taskId: "4".repeat(32) };
  const client = new TsukimiClient(createDevelopmentMock("test", [scenario, { method: "POST", path: "/api/v1/tasks/probe", reply: accepted }]));
  const observed = await client.health();
  observed.version = "changed";
  assert.deepEqual(await client.health(), health);
  await assert.rejects(client.settings(), /No explicit/);
  await assert.rejects(client.createProbe({ blocks: -1 }, "valid"), /violates ProbeInput/);
  await assert.rejects(client.createProbe({ blocks: 1 }, ""), /Idempotency-Key/);
  assert.deepEqual(await client.createProbe({ blocks: 1 }, "unit-test"), accepted);
});

test("built SDK, types and application manifests have no production dependency or fallback to the development mock", async () => {
  async function inspect(directory) {
    for (const file of await readdir(directory, { withFileTypes: true })) {
      const target = new URL(`${file.name}${file.isDirectory() ? "/" : ""}`, directory);
      if (["target", "node_modules", ".git"].includes(file.name)) continue;
      if (file.isDirectory()) await inspect(target);
      else if (file.name === "package.json") {
        const manifest = JSON.parse(await readFile(target, "utf8"));
        for (const field of ["dependencies", "optionalDependencies", "peerDependencies"]) {
          assert.ok(!Object.hasOwn(manifest[field] ?? {}, "@tsukimi/mock"), `${manifest.name} includes a production mock dependency`);
        }
      } else if (/\.(js|mjs|ts|vue)$/.test(file.name)) {
        assert.doesNotMatch(await readFile(target, "utf8"), /@tsukimi\/mock|createDevelopmentMock|packages\/mock\/|(?:\.\.\/)+mock\//);
      }
    }
  }
  for (const area of ["packages/sdk/", "packages/types/", "apps/"]) await inspect(new URL(area, root));
});
