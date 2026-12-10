import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import Ajv2020 from "ajv/dist/2020.js";
import { createDevelopmentMock } from "../../packages/mock/dist/index.js";
import { parseStreamFrame, TsukimiClient } from "../../packages/sdk/dist/index.js";
import { standaloneSchema } from "../../scripts/contract-schema.mjs";

const api = JSON.parse(await readFile(new URL("../../schemas/openapi.json", import.meta.url), "utf8"));
const ajv = new Ajv2020({ strict: true });
const validate = (name) => ajv.compile(standaloneSchema(api, name));
const instanceId = "6".repeat(32);
const root = `/api/v1/instances/${instanceId}`;
const unavailable = { status: 403, body: { code: "LOCAL_AUTHORIZATION_REQUIRED", message: "Explicit test denial", detail: null,
  retryable: false, suggestedActions: [], requestId: "phase06-contract" } };

test("diagnostic export is metadata-only and excludes repair details", () => {
  const report = { schemaVersion: 1, capturedAt: 8, checks: [{ id: "logs", status: "unknown", code: "NO_PERSISTED_LOGS",
    confidence: "recorded", evidence: false, suggestion: "reviewLogsLocally" }] };
  const valid = validate("DiagnosticReport");
  assert.ok(valid(report));
  assert.equal(valid({ ...report, projectPath: "outside" }), false);
  assert.equal(valid({ ...report, repairPlan: null }), false);
  assert.equal(valid({ ...report, checks: [{ ...report.checks[0], evidence: "Raw log text" }] }), false);
});

test("diagnostic repair is explicitly confirmed, idempotent and refuses arbitrary repair actions", async () => {
  const client = new TsukimiClient(createDevelopmentMock("test", [
    { method: "POST", path: `${root}/diagnostics/repair`, error: unavailable },
  ]));
  const body = { expectedRevision: 1, expiresAt: 2, token: "6".repeat(64), confirmed: true };
  await assert.rejects(client.applyDiagnosticRepair(instanceId, body, "repair"), (error) => error.body.code === unavailable.body.code);
  await assert.rejects(client.applyDiagnosticRepair(instanceId, { ...body, command: "not allowed" }, "repair"), /DiagnosticRepairInput/);
  await assert.rejects(client.applyDiagnosticRepair(instanceId, { ...body, confirmed: false }, "repair"), /DiagnosticRepairInput/);
  const event = { seq: 1, timestamp: 2, hostId: "local", type: "instance.diagnosticRepair", instanceId, taskId: null, data: {} };
  assert.deepEqual(parseStreamFrame(JSON.stringify({ kind: "event", event })).event, event);
});

test("LevelDB inspection does not claim the database can be opened or snapshotted", async () => {
  const valid = validate("LevelDbInspection");
  assert.ok(valid({ layout: "leveldbManifestPointer", lockState: "notObserved", lockEvidence: "noConflictAtProbeTime", access: "inspectionOnly" }));
  assert.equal(valid({ layout: "leveldbManifestPointer", lockState: "unlocked", lockEvidence: "noConflictAtProbeTime", access: "inspectionOnly" }), false);
  const client = new TsukimiClient(createDevelopmentMock("test", [
    { method: "POST", path: `${root}/database/leveldb/inspect`, error: unavailable },
  ]));
  await assert.rejects(client.inspectLevelDb(instanceId, { path: "data/probe/contacts-leveldb" }, "leveldb"), (error) => error.body.code === unavailable.body.code);
  await assert.rejects(client.inspectLevelDb(instanceId, { path: "/tmp/contacts-leveldb" }, "leveldb"), /LevelDbInspectInput/);
});

test("Redis edits require one bounded action, an exact review and explicit confirmation", async () => {
  const endpoint = `${root}/database/redis`;
  const client = new TsukimiClient(createDevelopmentMock("test", [
    { method: "POST", path: `${endpoint}/write-preview`, error: unavailable },
    { method: "POST", path: `${endpoint}/write`, error: unavailable },
  ]));
  const denies = (error) => error.body?.code === unavailable.body.code;
  const change = { keyHex: "00ff", action: "replaceString", valueHex: "000102ff" };
  const deletion = { keyHex: change.keyHex, action: "deleteString" };
  const request = { change, token: "6".repeat(96), expiresAt: 42, confirmed: true };
  await assert.rejects(client.previewInstanceRedisWrite(instanceId, change, "preview"), denies);
  await assert.rejects(client.previewInstanceRedisWrite(instanceId, deletion, "preview"), denies);
  await assert.rejects(client.applyInstanceRedisWrite(instanceId, request, "apply"), denies);
  for (const invalidChange of [
    { ...change, database: 16 }, { ...change, keyHex: "FF" }, { ...change, keyHex: "a" },
    { ...change, valueHex: "aa".repeat(4097) }, { ...change, valueHex: null },
    { ...deletion, valueHex: "ff" }, { ...deletion, command: "arbitrary" },
  ]) {
    await assert.rejects(client.previewInstanceRedisWrite(instanceId, invalidChange, "preview"), /RedisWriteChange/);
  }
  for (const invalidReview of [{ ...request, confirmed: false }, { ...request, token: "6".repeat(64) }]) {
    await assert.rejects(client.applyInstanceRedisWrite(instanceId, invalidReview, "apply"), /RedisWriteInput/);
  }
  const receipt = validate("RedisWriteReceipt");
  for (const outcome of ["unknown", "applied", "conflict"]) {
    assert.ok(receipt({ receiptId: instanceId, outcome }));
  }
  assert.equal(receipt({ receiptId: instanceId, outcome: "unknown", valueHex: "00ff" }), false);
  const event = { seq: 2, timestamp: 3, hostId: "local", type: "instance.redisWriteReserved", instanceId, taskId: null,
    data: { receiptId: instanceId, database: 0, action: change.action, outcome: "unknown" } };
  assert.deepEqual(parseStreamFrame(JSON.stringify({ kind: "event", event })).event, event);
});
