import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import Ajv2020 from "ajv/dist/2020.js";
import { standaloneSchema } from "../../scripts/contract-schema.mjs";
import { TsukimiClient } from "../../packages/sdk/dist/index.js";

const api = JSON.parse(await readFile(new URL("../../schemas/openapi.json", import.meta.url)));
const schema = (name) => new Ajv2020({ strict: true }).compile(standaloneSchema(api, name));
const id = "a".repeat(64);

test("target and install contracts require real fixed version shapes and explicit risk acceptance", () => {
  const target = schema("MarketTargetInput");
  assert(target({ id, versionKind: "latest", confirmed: true }));
  assert(target({ id, sourceId: "gitee", versionKind: "latest", confirmed: true }));
  assert(!target({ id, sourceId: "../unknown", versionKind: "latest", confirmed: true }));
  assert(!target({ id, versionKind: "commit", version: "main", confirmed: true }));
  assert(!target({ id, versionKind: "branch", confirmed: true }));
  const input = { marketId: id, action: "install", versionKind: "commit", version: "3a336c8bbc7f9e65b9c3d73d9a3fb1956e9eef16", installDependencies: false, trustedOnly: false, confirmed: true, confirmedUnknownCompatibility: true };
  const change = schema("MarketChangeInput");
  assert(change(input));
  assert(!change({ ...input, confirmedUnknownCompatibility: false }));
  assert(!change({ ...input, directory: "../outside" }));
  assert(!change({ ...input, action: "rollback", snapshotId: null }));
});

test("plugin protection is IPC-only and actions require explicit confirmation", async () => {
  const action = schema("PluginProtectionAction");
  assert(action({ id, action: "restore", confirmed: true }));
  assert(!action({ id, action: "restore", confirmed: false }));
  assert(!action({ id, action: "delete", confirmed: true }));
  for (const [path, verb] of [["protection", "get"], ["protection", "put"], ["protection/action", "post"]]) {
    const operation = api.paths[`/api/v1/plugins/market/${path}`][verb];
    assert.deepEqual(operation["x-tsukimi-roles"], ["local"]);
    assert.equal(operation["x-tsukimi-transport"], "native-ipc");
  }
  const requests = [];
  const client = new TsukimiClient({ request: async req => { requests.push(req); return {}; } });
  await client.pluginProtection({ after: 0, limit: 10 });
  await client.updatePluginProtection({ automatic: false }, "change-protection");
  assert.equal(requests[0].method, "GET");
  assert.equal(requests[1].path, "/api/v1/plugins/market/protection");
  assert.deepEqual(requests[1].body, { automatic: false });
});

test("SDK sends source, scope and target through the same versioned transport", async () => {
  const requests = [];
  const client = new TsukimiClient({ request: async (request) => { requests.push(request); return { taskId: "b".repeat(32) }; } });
  await client.resolveMarketTarget({ id, sourceId: "gitee", versionKind: "latest", confirmed: true }, "target-test");
  await client.syncMarketSource({ sourceId: "community", confirmed: true }, "source-test");
  assert.equal(requests[0].path, "/api/v1/plugins/market/resolve");
  assert.equal(requests[1].path, "/api/v1/plugins/market/sync");
  assert.equal(requests[0].idempotencyKey, "target-test");
  assert.deepEqual(requests[0].body, { id, sourceId: "gitee", versionKind: "latest", confirmed: true });
  assert.deepEqual(api.paths["/api/v1/instances/{id}/market-plugins/apply"].post["x-tsukimi-roles"], ["local"]);
});

test("isolation policy uses confirmed, revision-bound local operations", async () => {
  const policy = { mode: "isolated", network: { internet: true, lan: [], host: [], inbound: [] }, directories: [] };
  const input = schema("IsolationInput");
  assert(input({ revision: 0, policy, confirmed: true }));
  assert(!input({ revision: 0, policy, confirmed: false }));
  assert(!input({ revision: 0, policy: { ...policy, network: { ...policy.network, host: [{ address: "127.0.0.1", protocol: "tcp", port: 0 }] } }, confirmed: true }));
  for (const [path, verb] of [["/api/v1/isolation/capabilities", "get"], ["/api/v1/instances/{id}/isolation", "get"], ["/api/v1/instances/{id}/isolation", "put"]]) {
    const operation = api.paths[path][verb];
    assert.deepEqual(operation["x-tsukimi-roles"], ["local"]);
    assert.equal(operation["x-tsukimi-transport"], "native-ipc");
  }
  const requests = [];
  const client = new TsukimiClient({ request: async request => { requests.push(request); return {}; } });
  await client.updateInstanceIsolation("b".repeat(32), { revision: 0, policy, confirmed: true }, "isolation-test");
  assert.equal(requests[0].method, "PUT");
  assert.deepEqual(requests[0].body.policy, policy);
});
