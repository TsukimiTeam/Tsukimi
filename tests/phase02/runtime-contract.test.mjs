import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import Ajv2020 from "ajv/dist/2020.js";
import { createDevelopmentMock } from "../../packages/mock/dist/index.js";
import { ApiError, parseStreamFrame, TsukimiClient } from "../../packages/sdk/dist/index.js";

const runtimeId = "b".repeat(32);
const instanceId = "c".repeat(32);
const failure = { code: "TASK_EXECUTOR_UNAVAILABLE", message: "This explicit contract scenario performs no IO",
  detail: null, retryable: false, suggestedActions: ["use-real-service"], requestId: "phase02-contract" };
const actions = ["installRuntimes", "importRuntime", "registerRuntime", "checkRuntimeHealth", "repairRuntime", "uninstallRuntime", "exportRuntime"];

test("runtime plans require integer disk estimates and expose insufficient batch capacity without claiming installation", async () => {
  const ajv = new Ajv2020({ strict: true });
  const validate = ajv.compile(JSON.parse(await readFile(new URL("../../schemas/runtime-plan.schema.json", import.meta.url), "utf8")));
  const reply = { manifestIds: ["contract-node", "contract-pnpm"], downloadBytes: 300, expandedBytes: 600,
    requiredBytes: 200_000_000, availableBytes: 1_000_000_000, runtimeRoot: "runtime-contract", installStrategy: "portable", warnings: [] };
  const route = { method: "POST", path: "/api/v1/runtimes/plan" };
  const client = new TsukimiClient(createDevelopmentMock("test", [{ ...route, reply }]));
  assert.deepEqual(await client.planRuntimes({ manifestIds: reply.manifestIds }, "disk-plan"), reply);
  assert.ok(validate(reply), ajv.errorsText(validate.errors));
  for (const field of ["requiredBytes", "availableBytes"]) {
    const missing = { ...reply };
    delete missing[field];
    for (const invalid of [missing, { ...reply, [field]: -1 }, { ...reply, [field]: 1.5 }]) {
      assert.equal(validate(invalid), false);
      assert.throws(() => createDevelopmentMock("test", [{ ...route, reply: invalid }]), /violates RuntimePlan/);
    }
  }
  const error = { status: 422, body: { ...failure, code: "INSUFFICIENT_SPACE" } };
  const insufficient = new TsukimiClient(createDevelopmentMock("test", [{ ...route, error }, { method: "POST", path: "/api/v1/runtimes/install", error }]));
  const noSpace = (caught) => caught instanceof ApiError && caught.status === 422 && caught.body.code === "INSUFFICIENT_SPACE";
  await assert.rejects(insufficient.planRuntimes({ manifestIds: reply.manifestIds }, "no-space-plan"), noSpace);
  await assert.rejects(insufficient.installRuntimes({ manifestIds: reply.manifestIds, confirmed: true }, "no-space-install"), noSpace);
});

test("runtime actions validate confirmation and inbox names before returning explicit unavailable errors", async () => {
  const routes = ["/runtimes/install", "/runtimes/import", "/runtimes/register", ...["health", "repair", "uninstall", "export"].map((action) => `/runtimes/${runtimeId}/${action}`)];
  const scenarios = routes.map((path) => ({ method: "POST", path: `/api/v1${path}`, error: { status: 503, body: failure } }));
  const client = new TsukimiClient(createDevelopmentMock("test", scenarios, { hostPlatform: "windows" }));
  const bodies = [
    { manifestIds: ["contract-only"], confirmed: true },
    { manifestId: "contract-only", fileName: "a".repeat(64) + ".archive", confirmed: true },
    { provider: "node", ownership: "custom", executablePath: "C:\\contract-only\\node.exe", confirmed: true },
    ...Array.from({ length: 4 }, () => ({ confirmed: true })),
  ];
  for (const [index, action] of actions.entries()) {
    const invoke = (body, key = "runtime-contract") => index < 3 ? client[action](body, key) : client[action](runtimeId, body, key);
    await assert.rejects(invoke(bodies[index]), (error) => error instanceof ApiError && error.status === 503 && error.body.code === failure.code);
    await assert.rejects(invoke({ ...bodies[index], confirmed: false }), /violates Runtime/);
    const { confirmed, ...unconfirmed } = bodies[index];
    assert.equal(confirmed, true);
    await assert.rejects(invoke(unconfirmed), /violates Runtime/);
    await assert.rejects(invoke(bodies[index], ""), /Idempotency-Key/);
  }
  for (const fileName of ["../escape", "folder/file.archive", "folder\\file.archive", "C:\\file.archive", ".", "..", "name\0", "name\n", "trailing."]) {
    await assert.rejects(client.importRuntime({ ...bodies[1], fileName }, "unsafe-inbox"), /violates RuntimeImportInput/);
  }
  for (const manifestIds of [[], Array(17).fill("contract-only"), ["contract-only", "contract-only"]]) {
    await assert.rejects(client.installRuntimes({ manifestIds, confirmed: true }, "manifest-bound"), /violates RuntimeInstallInput/);
  }
  await assert.rejects(client.registerRuntime({ ...bodies[2], provider: "shell" }, "no-shell"), /violates RuntimeRegisterInput/);
  await assert.rejects(client.registerRuntime({ ...bodies[2], ownership: "managed" }, "external-only"), /violates RuntimeRegisterInput/);
  await assert.rejects(client.registerRuntime({ ...bodies[2], executablePath: "relative/node.exe" }, "absolute-only"), /nativeAbsolutePath/);
  await assert.rejects(client.registerRuntime({ ...bodies[2], executablePath: "C:/" + "月".repeat(1365) }, "path-byte-limit"), /maxUtf8Bytes/);
});

test("runtime binding requests preserve explicit scopes and validate native resource IDs from OpenAPI", async () => {
  const bindings = [{ provider: "node", runtimeId }];
  const reply = { bindings: [], effectiveBindings: bindings };
  const client = new TsukimiClient(createDevelopmentMock("test", [
    { method: "GET", path: "/api/v1/runtime-bindings", reply },
    { method: "PUT", path: "/api/v1/runtime-bindings", reply },
    { method: "GET", path: `/api/v1/instances/${instanceId}/bindings`, reply },
    { method: "PUT", path: `/api/v1/instances/${instanceId}/bindings`, reply },
  ]));
  assert.deepEqual(await client.runtimeBindings(), reply);
  assert.deepEqual(await client.instanceRuntimeBindings(instanceId), reply);
  assert.deepEqual(await client.updateRuntimeBindings({ bindings }, "global-bindings"), reply);
  assert.deepEqual(await client.updateInstanceRuntimeBindings(instanceId, { bindings: [] }, "inherit"), reply);
  await assert.rejects(client.updateRuntimeBindings({ bindings: [{ provider: "node", runtimeId: "catalog-slug" }] }, "invalid-runtime"), /violates RuntimeBindingsInput/);
  await assert.rejects(client.updateRuntimeBindings({ bindings: [{ provider: "node", runtimeId }, { provider: "node", runtimeId: "d".repeat(32) }] }, "duplicate-provider"), /uniqueProviders/);
  assert.throws(() => createDevelopmentMock("test", [{ method: "POST", path: "/api/v1/runtimes/catalog-slug/health", error: { status: 503, body: failure } }]), /unknown OpenAPI route/);
  assert.throws(() => createDevelopmentMock("test", [{ method: "GET", path: "/api/v1/instances/invalid/bindings", reply }]), /unknown OpenAPI route/);
});

test("development failures must be explicit typed errors and never masquerade as successful installations", async () => {
  const scenario = { method: "POST", path: "/api/v1/runtimes/install", error: { status: 503, body: failure } };
  assert.throws(() => createDevelopmentMock("test", [{ ...scenario, reply: { taskId: runtimeId } }]), /exactly one/);
  assert.throws(() => createDevelopmentMock("test", [{ ...scenario, error: { status: 200, body: failure } }]), /error status/);
  assert.throws(() => createDevelopmentMock("test", [{ ...scenario, error: { status: 503, body: { code: "incomplete" } } }]), /violates ApiErrorBody/);
  const client = new TsukimiClient(createDevelopmentMock("test", []));
  await assert.rejects(client.installRuntimes({ manifestIds: ["contract-only"], confirmed: true }, "no-fallback"), /No explicit development scenario/);
});

test("shared task schema preserves probes and permits observed runtime progress with unknown totals", async () => {
  const ajv = new Ajv2020({ strict: true });
  const schema = JSON.parse(await readFile(new URL("../../schemas/task.schema.json", import.meta.url), "utf8"));
  const validate = ajv.compile(schema);
  const probe = { id: runtimeId, index: 1, kind: "probe.sha256", state: "succeeded", attempt: 1, retryOf: null, resource: "probe",
    progress: { completed: 1, total: 1, unit: "blocks" }, createdAt: 1, updatedAt: 2, result: { sha256: "d".repeat(64) }, error: null };
  assert.ok(validate(probe), ajv.errorsText(validate.errors));
  const download = { ...probe, kind: "runtime.install", state: "running", result: null,
    progress: { completed: 27, total: 0, unit: "bytes", stage: "download", bytes: 27, totalBytes: null, speedBytesPerSecond: null, etaSeconds: null } };
  assert.ok(validate(download), ajv.errorsText(validate.errors));
  for (const progress of [{ ...download.progress, bytes: -1 }, { ...download.progress, totalBytes: -1 }, { ...download.progress, etaSeconds: -1 }, { ...download.progress, unit: "percent" }]) {
    assert.equal(validate({ ...download, progress }), false);
  }
  assert.equal(validate({ ...probe, result: { sha256: "invented" } }), false);
  assert.equal(validate({ ...probe, kind: "shell.execute" }), false);
  for (const type of ["runtime.updated", "runtime.removed", "runtime.bindings.updated", "network.settings.updated"]) {
    const frame = { kind: "event", event: { seq: 1, timestamp: 1, type, hostId: "local", instanceId: null, taskId: null, data: {} } };
    assert.deepEqual(parseStreamFrame(JSON.stringify(frame)), frame);
  }
});
