import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import Ajv2020 from "ajv/dist/2020.js";
import { createDevelopmentMock } from "../../packages/mock/dist/index.js";
import { parseStreamFrame, TsukimiClient } from "../../packages/sdk/dist/index.js";
import { standaloneSchema } from "../../scripts/contract-schema.mjs";

const load = async (file) => JSON.parse(await readFile(new URL(`../../${file}`, import.meta.url), "utf8"));
const api = await load("schemas/openapi.json");
const validators = new Ajv2020({ strict: true });
const validate = (name) => validators.compile(standaloneSchema(api, name));
const instanceId = "1".repeat(32);
const planId = "2".repeat(32);
const revision = "3".repeat(64);
const key = "phase05-contract";
const scope = `/api/v1/instances/${instanceId}`;
const unavailable = { status: 422, body: { code: "GUOBA_OFFLINE", message: "Explicit offline contract test", detail: null,
  retryable: false, suggestedActions: [], requestId: key } };

test("reviewed catalog keeps provenance and download approval separate", async () => {
  const reply = { source: "bundled_reviewed", items: await load("manifests/plugins/catalog.json"),
    customSourcesSupported: false, thirdPartyIndexesSupported: false };
  const scenario = { method: "GET", path: "/api/v1/plugins/catalog", reply };
  const client = new TsukimiClient(createDevelopmentMock("test", [scenario]));
  assert.deepEqual(await client.pluginCatalog(), reply);
  const valid = validate("PluginCatalog");
  assert.equal(valid({ ...reply, customSourcesSupported: true }), false);
  const active = reply.items.find((item) => item.checkoutAvailable);
  assert.ok(active.versions.length);
  const plan = validate("PluginChangeInput");
  assert.ok(plan({ pluginId: active.id, action: "install", commit: active.versions[0].commit }));
  assert.equal(plan({ pluginId: active.id, action: "update" }), false);
  assert.equal(plan({ pluginId: active.id, action: "rollback", commit: active.versions[0].commit }), false);
  assert.equal(plan({ pluginId: active.id, action: "install", commit: active.versions[0].commit, repository: active.repository }), false);
});

test("reviewed tasks require a confirmation and declared dependency strategies", async () => {
  const reply = { taskId: planId };
  const client = new TsukimiClient(createDevelopmentMock("test", [
    { method: "POST", path: `${scope}/dependencies/plan`, reply },
    { method: "POST", path: `${scope}/dependencies/apply`, reply },
  ]));
  assert.deepEqual(await client.planDependencies(instanceId, { mode: "offline", packagePath: "plugins/addon" }, key), reply);
  assert.deepEqual(await client.applyDependencies(instanceId, { planId, confirmed: true }, key), reply);
  await assert.rejects(client.planDependencies(instanceId, { mode: "offline", packagePath: "../other" }, key), /DependencyPlanInput/);
  await assert.rejects(client.planDependencies(instanceId, { mode: "officialRegistry", registry: "custom" }, key), /DependencyPlanInput/);
  await assert.rejects(client.applyDependencies(instanceId, { planId, confirmed: false }, key), /ProjectPlanApply/);
  const event = { seq: 1, timestamp: 2, hostId: "local", type: "instance.dependenciesChanged", instanceId, taskId: planId, data: {} };
  assert.deepEqual(parseStreamFrame(JSON.stringify({ kind: "event", event })).event, event);
  const task = validate("Task");
  assert.ok(task({ id: planId, index: 1, kind: "instance.guobaSave", state: "pending", attempt: 1, retryOf: null, resource: `instance:${instanceId}`,
    progress: { completed: 0, total: 1, unit: "items" }, createdAt: 2, updatedAt: 2, result: null, error: null }));
});

test("Guoba SDK exposes bounded data-only controls and explicit offline failure", async () => {
  const pluginId = "contract-plugin";
  const client = new TsukimiClient(createDevelopmentMock("test", [
    { method: "POST", path: `${scope}/config/guoba/schema`, error: unavailable },
    { method: "POST", path: `${scope}/config/guoba/resolve`, error: unavailable },
  ]));
  await assert.rejects(client.guobaForm(instanceId, { pluginId }, key), (error) => error.body.code === "GUOBA_OFFLINE");
  await assert.rejects(client.resolveGuobaField(instanceId, { pluginId, field: "choice", changes: {}, target: "exec" }, key), /GuobaResolveInput/);
  const input = validate("GuobaSaveInput");
  const save = { pluginId, changes: { "ui.choice": 2 }, revision, confirmed: true, confirmedSensitive: false };
  assert.ok(input(save));
  assert.equal(input({ ...save, changes: {} }), false);
  assert.equal(input({ ...save, changes: { "ui.constructor.value": 2 } }), false);
  assert.equal(input({ ...save, changes: { nested: JSON.parse('{"__proto__":true}') } }), false);
  assert.equal(input({ ...save, changes: Object.fromEntries(Array.from({ length: 65 }, (_, index) => [`field${index}`, index])) }), false);
  const grants = validate("GuobaGrantInput");
  const grant = { pluginId, sha256: revision, confirmed: true, enabled: true, allowSecrets: true, confirmedSensitive: false };
  assert.equal(grants(grant), false);
  assert.ok(grants({ ...grant, confirmedSensitive: true }));
  assert.equal(grants({ ...grant, confirmedSensitive: true, enabled: false }), false);
  const result = validate("GuobaResolution");
  assert.ok(result({ field: "choice", target: "options", value: [{ label: "月见", value: 2, disabled: false }] }));
  assert.equal(result({ field: "choice", target: "options", value: true }), false);
  assert.equal(result({ field: "choice", target: "visible", value: true, callback: "not allowed" }), false);
});

test("offline edit contract preserves exact text and separates sensitive approval", async () => {
  const result = { taskId: planId };
  const client = new TsukimiClient(createDevelopmentMock("test", [{ method: "POST", path: `${scope}/config/files/write`, reply: result }]));
  const edit = { path: "config/config/bot.yaml", confirmedSensitive: true, content: "\uFEFF# 月见\r\nvalue: 2\r\n", expectedSha256: revision, allowFormatChange: false };
  assert.deepEqual(await client.writeConfigDocument(instanceId, { confirmed: true, edit }, key), result);
  await assert.rejects(client.writeConfigDocument(instanceId, { confirmed: true, edit: { ...edit, confirmedSensitive: false } }, key), /ConfigDocumentWrite/);
  const receipt = validate("ConfigEditReceipt");
  assert.ok(receipt({ sha256: revision, backupId: planId, changed: true, editMode: "text" }));
  assert.equal(receipt({ sha256: revision, backupId: planId, changed: true, editMode: "text", content: edit.content }), false);
});
