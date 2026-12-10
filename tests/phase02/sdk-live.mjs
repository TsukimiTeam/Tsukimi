import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { readFile } from "node:fs/promises";
import Ajv2020 from "ajv/dist/2020.js";
import { ApiError, HttpTransport, TsukimiClient } from "../../packages/sdk/dist/index.js";
import { standaloneSchema } from "../../scripts/contract-schema.mjs";

const origin = process.env.TSUKIMI_TEST_ORIGIN;
const cookie = process.env.TSUKIMI_TEST_COOKIE;
const csrfToken = process.env.TSUKIMI_TEST_CSRF;
if (!origin || !cookie || !csrfToken) throw new Error("The real-server harness must supply a private authenticated session");
const location = new URL(origin);
if (location.protocol !== "http:" || location.hostname !== "127.0.0.1" || location.origin !== origin) {
  throw new Error("Phase 02 SDK validation only accepts an exact private IPv4 loopback origin");
}
const api = JSON.parse(await readFile(new URL("../../schemas/openapi.json", import.meta.url), "utf8"));
const ajv = new Ajv2020({ strict: true });
const client = new TsukimiClient(new HttpTransport({ baseUrl: origin, origin, cookie, csrfToken, timeoutMs: 15000 }));
let verified = 0;
async function check(name, result) {
  const value = await result;
  const validate = ajv.compile(standaloneSchema(api, name));
  assert.ok(validate(value), `${name}: ${ajv.errorsText(validate.errors)}`);
  verified++;
  return value;
}
const catalog = await check("RuntimeCatalog", client.runtimeCatalog());
const capabilities = await check("Capabilities", client.capabilities());
assert.deepEqual(capabilities.items.find((item) => item.id === "runtime.register"),
  { id: "runtime.register", status: "unsupported", reason: "requires_authenticated_current_user_ipc" });
for (const id of ["runtime.systemInstall", "runtime.customRoot", "runtime.fonts", "runtime.unixManaged", "network.credentials", "tasks.pause", "dependencies.apply"]) {
  assert.ok(capabilities.items.some((item) => item.id === id && item.status === "unsupported" && item.reason));
}
await check("PlatformReport", client.runtimePlatform());
const runtimePage = await check("RuntimePage", client.runtimes({ after: 0, limit: 100 }));
for (const runtime of runtimePage.items) await check("Runtime", client.runtime(runtime.id));
await check("RuntimeBindings", client.runtimeBindings());
await check("NetworkConfiguration", client.networkSettings());
const instancePage = await client.instances({ after: 0, limit: 1 });
if (instancePage.items.length) await check("RuntimeBindings", client.instanceRuntimeBindings(instancePage.items[0].id));
const node = catalog.items.find((entry) => entry.provider === "node");
assert.ok(node, "The actual verified catalog must contain the required Node provider");
const plan = await check("RuntimePlan", client.planRuntimes({ manifestIds: [node.id] }, randomUUID()));
assert.equal(plan.requiredBytes, node.archiveBytes * 2 + node.maxExpandedBytes + 64 * 1024 * 1024);
assert.ok(plan.availableBytes >= plan.requiredBytes, "The successful plan must fit the observed disk space");
const denied = (status, code) => (error) => error instanceof ApiError && error.status === status && (code === undefined || error.body.code === code);
await assert.rejects(client.installRuntimes({ manifestIds: [node.id], confirmed: false }, randomUUID()), denied(400));
await assert.rejects(client.importRuntime({ manifestId: node.id, fileName: "../escape", confirmed: true }, randomUUID()), denied(400));
await assert.rejects(client.probeNetwork({ source: "manager" }, randomUUID()), denied(422, "SOURCE_NOT_CONFIGURED"));
const tasks = await check("TaskPage", client.tasks({ after: 0, limit: 100 }));
for (const task of tasks.items) {
  if (task.kind === "network.probe" && task.state === "succeeded") await check("NetworkProbeReport", task.result);
}
const anonymous = new TsukimiClient(new HttpTransport({ baseUrl: origin }));
await assert.rejects(anonymous.runtimeCatalog(), denied(401));
console.log(`sdk-phase02: validated responses=${verified}; actual catalog entries=${catalog.items.length}; runtime rows=${runtimePage.items.length}; unauthorized and unsafe requests rejected; no installation or target probe was simulated`);
