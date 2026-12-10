import assert from "node:assert/strict";
import { link, mkdir, readFile, symlink, writeFile } from "node:fs/promises";
import { once } from "node:events";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import test from "node:test";
import { bridgeHost, hashBytes, result, scratch } from "./guoba-peer.mjs";

const support = await readFile(new URL("./fixtures/guoba-support.mjs", import.meta.url));
const freshState = () => ({
  enabled: true, base: { engine: "online" }, caption: "ok-start", note: "original", amount: 10, proxyUrl: "https://example.org/?token=hidden-url-data",
  settings: { password: "fixture-secret-before" }, nested: { accessToken: "fixture-secret-nested" },
  object: { known: true }, items: ["one"], theme: "#111111", ratio: 2, date: "2026-01-01", radio: 1, multi: [1], unknown: "unrenderable",
  clientOnly: "unrenderable", unknownStored: "preserve-this",
});

async function fixture(context, { enable = true, allowSecrets = false, hardLink = false, directoryLink = false } = {}) {
  let host;
  const root = await scratch(context, undefined, () => host?.close());
  await mkdir(path.join(root, "lib/plugins"), { recursive: true });
  await writeFile(path.join(root, "lib/plugins/loader.js"), "export default {priority: []};");
  await writeFile(path.join(root, "package.json"), '{"type":"module"}');
  const pluginId = "fixture-config";
  const target = path.join(root, "plugins", pluginId);
  const base = directoryLink ? path.join(root, "outside-plugins") : target;
  await mkdir(base, { recursive: true });
  if (directoryLink) {
    await mkdir(path.dirname(target));
    await symlink(base, target, "junction");
  }
  await writeFile(path.join(base, "index.js"), "export default class Fixture {};");
  const entry = path.join(base, "guoba.support.js");
  await writeFile(entry, support);
  if (hardLink) await link(entry, path.join(root, "support-hardlink.js"));
  const stateFile = path.join(base, "state.json");
  const initial = freshState();
  await writeFile(stateFile, JSON.stringify(initial));
  const grant = { pluginId, sha256: hashBytes(support), allowSecrets };
  host = await bridgeHost(context, { root, grants: enable ? [grant] : [], childEntry: `
    if (process.env.TSUKIMI_BRIDGE_TOKEN || process.env.TSUKIMI_BRIDGE_GUOBA_GRANTS) throw new Error("preload did not clear launch credentials");
    globalThis.Bot = { stat: { online: 2 } };
    globalThis.plugin = class {};
    setInterval(() => {}, 1000);` });
  const connection = await host.connection();
  const send = await host.authenticate(connection);
  return { call: (method, params, options) => send(method, grant, params, options), send, grant, connection, entry, stateFile, initial,
    state: async () => JSON.parse(await readFile(stateFile, "utf8")) };
}

test("authorized Bridge normalizes async Guoba schemas, masks secrets, and evaluates finite dynamic fields", async context => {
  const trial = await fixture(context);
  const schema = result(await trial.call("schema"));
  assert.deepEqual(schema.plugin, { id: trial.grant.pluginId, title: "Live test support", description: null, link: "https://example.org/docs" });
  assert.equal(schema.version, 1);
  assert.equal(schema.writable, true);
  assert.deepEqual(new Set(schema.fields.map(field => field.component)), new Set([
    "group", "switch", "select", "input", "textarea", "number", "password", "object", "array", "color", "slider", "date", "radio", "multi-select", "unsupported",
  ]));
  const fields = new Map(schema.fields.map(field => [field.id, field]));
  assert.deepEqual(fields.get("caption").dependsOn, ["enabled"]);
  assert.deepEqual(fields.get("caption").dynamic, ["visible", "required", "validator"]);
  assert.equal(fields.get("caption").link, null);
  assert.equal(fields.get("settings.password").defaultValue, null);
  assert.equal(fields.get("unknown").unsupportedReason, "custom_component");
  assert.equal(fields.get("clientOnly").unsupportedReason, "client_only_behavior");
  assert.ok(!JSON.stringify(schema).includes("fixture-secret"));
  const loaded = result(await trial.call("read"));
  assert.equal(loaded.values["base.engine"], "online");
  assert.deepEqual(loaded.masked, ["proxyUrl", "settings.password", "nested"]);
  assert.equal(loaded.values.unknownStored, undefined);
  assert.equal(loaded.values.unknown, undefined);
  assert.equal(loaded.values.proxyUrl, undefined);
  assert.ok(!JSON.stringify(loaded).includes("fixture-secret"));
  assert.deepEqual(result(await trial.call("resolve", { field: "base.engine", target: "options", changes: { enabled: false } })).value,
    [{ label: "Available", value: "local", disabled: false }]);
  assert.equal(result(await trial.call("resolve", { field: "caption", target: "visible", changes: { enabled: false } })).value, false);
  assert.equal(result(await trial.call("resolve", { field: "caption", target: "required", changes: {} })).value, true);
  assert.equal(result(await trial.call("resolve", { field: "caption", target: "validator", changes: { caption: "wrong" } })).value, false);
  assert.equal(result(await trial.call("resolve", { field: "caption", target: "validator", changes: { caption: "ok-new" } })).value, true);
});

test("Guoba validates constraints before invoking real callbacks, and persists delta without overwriting omitted fields", async context => {
  const trial = await fixture(context);
  const { revision } = result(await trial.call("read"));
  const issues = result(await trial.call("validate", { changes: {
    caption: "wrong", amount: 90, theme: "red", ratio: 2.001, date: "2026-02-31", radio: 99, multi: [1, 1], unknown: "anything", newField: true,
  } }));
  assert.equal(issues.valid, false);
  assert.deepEqual(Object.fromEntries(issues.issues.map(issue => [issue.field, issue.code])), {
    caption: "validator", amount: "range", theme: "format", ratio: "step", date: "format", radio: "option", multi: "option", unknown: "read_only", newField: "unknown_field",
  });
  const changes = { enabled: false, "base.engine": "local", theme: "#112233", ratio: 2.25, date: "2026-02-28", radio: 2, multi: [2], object: { other: "新增" }, items: [2] };
  assert.deepEqual(result(await trial.call("validate", { changes })), { valid: true, issues: [] });
  assert.deepEqual(result(await trial.call("save", { changes, revision, allowSecrets: false })), { status: "saved", restart: "unknown" });
  const after = await trial.state();
  assert.deepEqual(after, {
    ...trial.initial, ...Object.fromEntries(Object.entries(changes).filter(([field]) => field !== "base.engine")), base: { engine: "local" },
  });
  assert.notEqual(result(await trial.call("read")).revision, revision);
  assert.equal((await trial.call("save", { changes: { note: "conflict" }, revision, allowSecrets: false })).error.code, "GUOBA_CONFLICT");
  assert.deepEqual(await trial.state(), after);
  const observed = result(await trial.call("read"));
  const external = { ...after, amount: 9 };
  await writeFile(trial.stateFile, JSON.stringify(external));
  assert.equal((await trial.call("save", { changes: { note: "lost-update" }, revision: observed.revision, allowSecrets: false })).error.code, "GUOBA_CONFLICT");
  assert.deepEqual(await trial.state(), external);
});

test("Guoba refuses extra source paths, prototype fields, unauthorized secrets, and stale source pins", async context => {
  const trial = await fixture(context);
  const { revision } = result(await trial.call("read"));
  assert.equal((await trial.send("read", { ...trial.grant, pluginId: "other-plugin" })).error.code, "GUOBA_UNAUTHORIZED");
  assert.equal((await trial.send("read", { ...trial.grant, sha256: "a".repeat(64) })).error.code, "GUOBA_UNAUTHORIZED");
  assert.equal((await trial.call("read", { path: "../outside" }, { malformed: true })).error.code, "GUOBA_INVALID");
  assert.equal((await trial.call("validate", { changes: JSON.parse('{"__proto__":{"polluted":true}}') }, { malformed: true })).error.code, "GUOBA_INVALID");
  assert.equal((await trial.call("save", { changes: { "settings.password": "replacement" }, revision, allowSecrets: true })).error.code, "GUOBA_UNAUTHORIZED");
  assert.equal((await trial.call("save", { changes: { nested: { public: true } }, revision, allowSecrets: false })).error.code, "GUOBA_INVALID");
  await writeFile(trial.entry, Buffer.concat([support, Buffer.from("\nthrow Error('must not reload changed source');\n")]));
  assert.equal((await trial.call("save", { changes: { note: "changed" }, revision, allowSecrets: false })).error.code, "GUOBA_SOURCE_CHANGED");
  assert.deepEqual(await trial.state(), trial.initial);
});

test("Guoba rejects hard links and linked plugin folders, and closes RPC if capability was not negotiated", async context => {
  const linked = await fixture(context, { hardLink: true });
  assert.equal((await linked.call("schema")).error.code, "GUOBA_SOURCE_CHANGED");
  const directory = await fixture(context, { directoryLink: true });
  assert.equal((await directory.call("schema")).error.code, "GUOBA_SOURCE_CHANGED");
  const disabled = await fixture(context, { enable: false });
  const closed = once(disabled.connection.socket, "close");
  await assert.rejects(disabled.call("schema"), /did not return/);
  await closed;
  assert.deepEqual(await disabled.state(), disabled.initial);
});

test("Guoba never echoes secret writes and reports explicit failures or uncertain callback completion", async context => {
  const trial = await fixture(context, { allowSecrets: true });
  const initial = result(await trial.call("read"));
  assert.equal((await trial.call("save", { changes: { "settings.password": "******" }, revision: initial.revision, allowSecrets: true })).error.code, "GUOBA_INVALID");
  const save = await trial.call("save", { changes: { "settings.password": "fixture-secret-new" }, revision: initial.revision, allowSecrets: true });
  result(save);
  assert.ok(!JSON.stringify(save).includes("fixture-secret"));
  assert.equal((await trial.state()).settings.password, "fixture-secret-new");
  const read = async () => result(await trial.call("read"));
  assert.ok(!JSON.stringify(await read()).includes("fixture-secret"));
  const failed = await trial.call("save", { changes: { note: "result.error" }, revision: (await read()).revision, allowSecrets: false });
  assert.deepEqual(failed.error, { code: "GUOBA_FAILED" });
  const thrown = await trial.call("save", { changes: { note: "throw" }, revision: (await read()).revision, allowSecrets: false });
  assert.deepEqual(thrown.error, { code: "GUOBA_SAVE_UNCERTAIN" });
  const timed = await trial.call("save", { changes: { note: "timeout" }, revision: (await read()).revision, allowSecrets: false });
  assert.deepEqual(timed.error, { code: "GUOBA_SAVE_UNCERTAIN" });
  assert.deepEqual((await trial.call("read")).error, { code: "GUOBA_BUSY" });
  const deadline = Date.now() + 4000;
  while ((await trial.state()).note !== "timeout" && Date.now() < deadline) await sleep(30);
  assert.equal((await trial.state()).note, "timeout", "deadline did not assert rollback or cancel the asynchronous plugin");
});
