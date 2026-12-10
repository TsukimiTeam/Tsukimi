import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import Ajv2020 from "ajv/dist/2020.js";
import { createDevelopmentMock } from "../../packages/mock/dist/index.js";
import { ApiError, parseStreamFrame, TsukimiClient } from "../../packages/sdk/dist/index.js";
import { standaloneSchema } from "../../scripts/contract-schema.mjs";

const root = new URL("../../", import.meta.url);
const load = async (path) => JSON.parse(await readFile(new URL(path, root), "utf8"));
const api = await load("schemas/openapi.json");
const instanceId = "1".repeat(32);
const runtimeId = "2".repeat(32);
const sessionId = "3".repeat(32);
const digest = "4".repeat(64);
const key = "instance-contract";
const prefix = "/api/v1/instances";
const unavailable = {
  status: 503,
  body: { code: "TASK_EXECUTOR_UNAVAILABLE", message: "Explicit contract scenario without project or process IO",
    detail: null, retryable: false, suggestedActions: ["use-real-service"], requestId: "phase03-contract" },
};
const explicitFailure = (method, path, error = unavailable) => ({ method, path: `${prefix}${path}`, error });
const failures = (scenarios, hostPlatform) => new TsukimiClient(createDevelopmentMock("test", scenarios, { hostPlatform }));
const executorUnavailable = (error) => error instanceof ApiError && error.status === 503 && error.body.code === unavailable.body.code;
const scoped = (action) => `/${instanceId}/${action}`;

function config() {
  return { revision: 0, notes: "月见", icon: null, inheritEnvironment: false, environment: { ROBOT_LOCALE: "zh-CN" },
    entrypoint: null, arguments: [], cwd: ".", database: { mode: "disabled", host: "127.0.0.1", port: 0 },
    restart: { enabled: false, maxAttempts: 3, windowSeconds: 60, baseDelayMs: 2000, maxDelayMs: 30000, stopTimeoutMs: 5000 },
    logs: { maxBytes: 8 * 1024 * 1024, maxRows: 10000 }, terminal: { columns: 120, rows: 30 }, bridgeRequested: false };
}

test("Instance and Bridge operations declare native IPC authorization and preserve the legacy Instance schema", () => {
  const phases = new Map([
    ...["inspect", "import", "plan", "install"].map((action) => [`POST /${action}`, "202"]),
    ...["start", "stop", "restart", "forget"].map((action) => [`POST /{id}/${action}`, "202"]),
    ...["configuration", "process", "logs", "metrics"].map((action) => [`GET /{id}/${action}`, "200"]),
    ...["terminal/input", "terminal/resize", "files/list", "files/read", "files/write"].map((action) => [`POST /{id}/${action}`, "200"]),
    ["PUT /{id}/configuration", "200"],
    ["GET /{id}/isolation", "200"],
    ["PUT /{id}/isolation", "200"],
    ...["GET /{id}/bridge", "PUT /{id}/bridge", "GET /{id}/bridge/history"].map((route) => [route, "200"]),
    ...["config/profile", "config/guoba/grants"].map((action) => [`GET /{id}/${action}`, "200"]),
    ["PUT /{id}/config/guoba/grants", "200"],
    ...["read", "preview", "history"].map((action) => [`POST /{id}/config/files/${action}`, "200"]),
    ...["schema", "read", "validate", "resolve"].map((action) => [`POST /{id}/config/guoba/${action}`, "200"]),
    ...["config/files/write", "config/files/restore", "config/guoba/save", "plugins/scan", "plugins/plan", "plugins/apply", "dependencies/plan", "dependencies/apply"].map((action) => [`POST /{id}/${action}`, "202"]),
    ...["diagnostics", "diagnostics/export"].map((action) => [`GET /{id}/${action}`, "200"]),
    ...["diagnostics/repair", "database/leveldb/inspect", "database/sqlite/scan", "database/sqlite/schema", "database/sqlite/query", "database/sqlite/export", "backups/sqlite/list", "backups/sqlite/preview"].map((action) => [`POST /{id}/${action}`, "200"]),
    ...["backups/sqlite/create", "backups/sqlite/restore", "backups/instance/create", "backups/instance/restore"].map((action) => [`POST /{id}/${action}`, "202"]),
    ["POST /{id}/backups/instance/list", "200"],
    ["POST /{id}/migration/export", "202"],
    ["POST /{id}/migration/ticket", "200"],
    ["POST /{id}/migration/activate", "200"],
    ...["resource-history", "run-history", "schedules", "schedules/{scheduleId}/runs"].map((action) => [`GET /{id}/${action}`, "200"]),
    ["POST /{id}/schedules", "201"],
    ["PUT /{id}/schedules/{scheduleId}", "200"],
    ["GET /{id}/database/redis/status", "200"],
    ...["scan", "read", "write-preview", "write"].map((action) => [`POST /{id}/database/redis/${action}`, "200"]),
  ]);
  const declared = [];
  for (const [path, entry] of Object.entries(api.paths)) {
    for (const [method, operation] of Object.entries(entry)) {
      if (operation["x-tsukimi-transport"] !== "native-ipc" || !path.startsWith(prefix)) continue;
      const route = `${method.toUpperCase()} ${path.slice(prefix.length)}`;
      declared.push(route);
      assert.ok(path.startsWith(prefix));
      assert.ok(phases.has(route), `unexpected native operation: ${route}`);
      assert.deepEqual(operation["x-tsukimi-roles"], ["local"]);
      assert.ok(operation.responses[phases.get(route)]);
      const parameters = (operation.parameters ?? []).map((parameter) => parameter.$ref);
      assert.ok(!parameters.includes("#/components/parameters/Csrf"));
      assert.equal(parameters.includes("#/components/parameters/Idempotency"), method !== "get");
    }
  }
  assert.deepEqual(new Set(declared), new Set(phases.keys()));
  const validate = new Ajv2020({ strict: true }).compile(standaloneSchema(api, "Instance"));
  const instance = { id: instanceId, index: 1, name: "月见", framework: "legacy", projectPath: "/contract-only",
    overrides: {}, effectiveSettings: null, desiredState: "stopped", observedState: "unknown", bridgeConnectivity: "unavailable", createdAt: 1 };
  assert.ok(validate(instance));
  assert.equal(validate({ ...instance, configuration: config() }), false);
  assert.equal(validate({ ...instance, sessionId }), false);
});

test("inspect/import enforce explicit host, selected runtime, name and confirmation", async () => {
  const scenarios = [explicitFailure("POST", "/inspect"), explicitFailure("POST", "/import")];
  const client = failures(scenarios, "windows");
  const request = { projectPath: "C:\\月见 契约", gitRuntimeId: runtimeId, confirmed: true };
  await assert.rejects(client.inspectInstance(request, key), executorUnavailable);
  await assert.rejects(client.inspectInstance({ ...request, name: null }, key), executorUnavailable);
  await assert.rejects(client.importInstance({ ...request, name: "月见" }, key), executorUnavailable);
  for (const input of [request, { ...request, name: null }, { ...request, name: "\u3000" }, { ...request, name: "月".repeat(41) }]) {
    await assert.rejects(client.importInstance(input, key), /violates ImportInstanceInput/);
  }
  for (const input of [{ ...request, confirmed: false }, { ...request, gitRuntimeId: "arbitrary-command" },
    { ...request, projectPath: "../outside" }, { ...request, projectPath: "/foreign-platform" },
    { ...request, projectPath: `C:\\${"月".repeat(1400)}` }, { ...request, command: "not-in-contract" }]) {
    await assert.rejects(client.inspectInstance(input, key), /violates InspectInstanceInput/);
  }
  await assert.rejects(failures(scenarios).inspectInstance(request, key), /hostPlatform=relative-only/);
  await assert.rejects(client.inspectInstance(request, ""), /Idempotency-Key/);
});

test("instance snapshots require offline and sensitive confirmation and cannot name restore paths", async () => {
  const prefix = "backups/instance";
  const client = failures(["list", "create", "restore"].map((action) => explicitFailure("POST", scoped(`${prefix}/${action}`))), "windows");
  const capture = { confirmed: true, confirmedOffline: true, confirmedSensitive: true };
  const restore = { backupId: sessionId, sha256: digest, name: "恢复到新实例", confirmed: true, confirmedSensitive: true };
  await assert.rejects(client.listInstanceSnapshots(instanceId, { confirmedSensitive: true }, key), executorUnavailable);
  await assert.rejects(client.createInstanceSnapshot(instanceId, capture, key), executorUnavailable);
  await assert.rejects(client.restoreInstanceSnapshot(instanceId, restore, key), executorUnavailable);
  await assert.rejects(client.createInstanceSnapshot(instanceId, { ...capture, confirmedOffline: false }, key), /violates InstanceSnapshotInput/);
  await assert.rejects(client.restoreInstanceSnapshot(instanceId, { ...restore, targetPath: "C:\\not-permitted" }, key), /violates InstanceSnapshotRestoreInput/);
  await assert.rejects(client.restoreInstanceSnapshot(instanceId, { ...restore, sha256: "wrong" }, key), /violates InstanceSnapshotRestoreInput/);
});

test("installation plans review fixed providers and Bridge preference, not arbitrary repositories or dependency scripts", async () => {
  const client = failures([explicitFailure("POST", "/plan"), explicitFailure("POST", "/install")], "unix");
  const request = { name: "月见", framework: "miao", projectPath: "/tmp/contract-only", gitRuntimeId: runtimeId,
    nodeRuntimeId: "5".repeat(32), pnpmRuntimeId: "6".repeat(32), bridgeRequested: true, confirmed: true };
  await assert.rejects(client.planInstance(request, key), executorUnavailable);
  await assert.rejects(client.installInstance({ planId: "7".repeat(32), confirmed: true }, key), executorUnavailable);
  for (const input of [{ ...request, framework: "custom" }, { ...request, confirmed: false }, { ...request, pnpmRuntimeId: "latest" },
    { ...request, repository: "not-in-contract" }, { ...request, scripts: ["not-in-contract"] }]) {
    await assert.rejects(client.planInstance(input, key), /violates InstancePlanInput/);
  }
  await assert.rejects(client.installInstance({ planId: "latest", confirmed: true }, key), /violates ApplyPlanInput/);
  await assert.rejects(client.installInstance({ planId: "7".repeat(32), confirmed: false }, key), /violates ApplyPlanInput/);
});

test("Miao native addon opt-in is additive and requires the reviewed dependency option", async () => {
  const client = failures([explicitFailure("POST", "/plan")], "windows");
  const request = { name: "月见", framework: "miao", projectPath: "C:\\月见 契约", gitRuntimeId: runtimeId,
    nodeRuntimeId: runtimeId, pnpmRuntimeId: runtimeId, bridgeRequested: false, confirmed: true };
  await assert.rejects(client.planInstance(request, key), executorUnavailable);
  const native = { ...request, prepareDependencies: true, prepareNativeAddons: true };
  await assert.rejects(client.planInstance(native, key), executorUnavailable);
  for (const input of [{ ...request, prepareNativeAddons: true }, { ...native, prepareDependencies: false },
    { ...native, framework: "trss" }, { ...native, prepareNativeAddons: "true" }]) {
    await assert.rejects(client.planInstance(input, key), /violates InstancePlanInput/);
  }
});

test("Bridge setup in an install plan needs consent separate from the legacy preference", async () => {
  const client = failures([explicitFailure("POST", "/plan")], "windows");
  const request = { name: "月见", framework: "trss", projectPath: "C:\\月见 契约", gitRuntimeId: runtimeId,
    nodeRuntimeId: runtimeId, pnpmRuntimeId: runtimeId, bridgeRequested: true, confirmed: true };
  await assert.rejects(client.planInstance(request, key), executorUnavailable);
  const setup = { ...request, prepareDependencies: true, installBridge: true };
  await assert.rejects(client.planInstance(setup, key), executorUnavailable);
  for (const input of [{ ...request, installBridge: true }, { ...setup, bridgeRequested: false }]) {
    await assert.rejects(client.planInstance(input, key), /violates InstancePlanInput/);
  }
});

test("configuration enforces compare-and-swap shape, guarded child settings and native bounds", async () => {
  const client = failures([explicitFailure("PUT", scoped("configuration"))]);
  const configuration = config();
  const update = (value) => client.updateInstanceConfiguration(instanceId, { configuration: value, confirmed: true }, key);
  await assert.rejects(update(configuration), executorUnavailable);
  const custom = { ...configuration, entrypoint: "plugin/入口.cjs", cwd: "plugin", arguments: ["--test"] };
  await assert.rejects(update(custom), executorUnavailable);
  for (const input of [{ ...configuration, revision: -1 }, { ...configuration, cwd: "plugin" }, { ...configuration, arguments: ["--test"] },
    { ...custom, entrypoint: "../other.js" }, { ...custom, entrypoint: "powershell.exe" },
    { ...configuration, notes: "月".repeat(683) }, { ...configuration, terminal: { columns: 19, rows: 30 } },
    { ...configuration, database: { mode: "external", host: "127.0.0.1", port: 0 } },
    { ...configuration, database: { mode: "managed", host: "0.0.0.0", port: 0 } },
    { ...configuration, restart: { ...configuration.restart, maxDelayMs: 100 } },
    ...["Path", "node_options", "GIT_CONFIG", "API_TOKEN", "DB_PASSWORD"].map((field) => ({ ...configuration, environment: { [field]: "blocked" } }))]) {
    await assert.rejects(update(input), /violates ConfigurationInput/);
  }
  const validate = new Ajv2020({ strict: true }).compile(await load("schemas/instance-configuration.schema.json"));
  assert.ok(validate(configuration), JSON.stringify(validate.errors));
  assert.equal(validate({ ...configuration, database: { ...configuration.database, credential: "not-in-contract" } }), false);
  await assert.rejects(client.updateInstanceConfiguration(instanceId, { configuration, confirmed: false }, key), /violates ConfigurationInput/);
});

test("lifecycle and PTY actions require confirmation and a valid session instead of a PID or command", async () => {
  const client = failures(["start", "stop", "restart", "forget", "terminal/input", "terminal/resize"]
    .map((action) => explicitFailure("POST", scoped(action))));
  for (const action of ["startInstance", "stopInstance", "restartInstance", "forgetInstance"]) {
    await assert.rejects(client[action](instanceId, { confirmed: true }, key), executorUnavailable);
    await assert.rejects(client[action](instanceId, { confirmed: false }, key), /violates InstanceActionInput/);
    await assert.rejects(client[action](instanceId, { confirmed: true, pid: 123 }, key), /violates InstanceActionInput/);
  }
  const input = { sessionId, input: "中文\u0003\r", confirmed: true };
  await assert.rejects(client.sendTerminalInput(instanceId, input, key), executorUnavailable);
  for (const candidate of [{ ...input, confirmed: false }, { ...input, sessionId: "stale-but-malformed" },
    { ...input, input: "" }, { ...input, input: "\0" }, { ...input, input: "月".repeat(1366) }, { ...input, command: "not-in-contract" }]) {
    await assert.rejects(client.sendTerminalInput(instanceId, candidate, key), /violates TerminalInput/);
  }
  const resize = { sessionId, columns: 500, rows: 200, confirmed: true };
  await assert.rejects(client.resizeTerminal(instanceId, resize, key), executorUnavailable);
  await assert.rejects(client.resizeTerminal(instanceId, { ...resize, columns: 501 }, key), /violates ResizeInput/);
  await assert.rejects(client.resizeTerminal(instanceId, { ...resize, rows: 4 }, key), /violates ResizeInput/);
});

test("file calls distinguish list/read/write and reject unsafe, sensitive or unbounded paths and edits", async () => {
  const client = failures(["list", "read", "write"].map((action) => explicitFailure("POST", scoped(`files/${action}`))));
  await assert.rejects(client.listInstanceFiles(instanceId, { path: ".", confirmed: true }, key), executorUnavailable);
  const file = { path: "目录/说明.md", confirmed: true };
  const edit = { ...file, content: "月见", expectedSha256: digest };
  await assert.rejects(client.readInstanceFile(instanceId, file, key), executorUnavailable);
  await assert.rejects(client.writeInstanceFile(instanceId, edit, key), executorUnavailable);
  for (const path of [".", "../escape", "/absolute", "C:\\escape", "double//separator", "trailing./name", "bad /name",
    "x/dir\r/y", ".git/config", "CONFIG/test.yaml", "node_modules/module.js", "Data/file.txt", "apiToken.yml", "AUX.txt", "x/COM¹.md", "月".repeat(683)]) {
    await assert.rejects(client.readInstanceFile(instanceId, { ...file, path }, key), /violates FileReadInput/);
  }
  for (const input of [file, { ...edit, content: "月".repeat(2731) }, { ...edit, content: "\0" },
    { ...edit, expectedSha256: "A".repeat(64) }, { ...edit, confirmed: false }]) {
    await assert.rejects(client.writeInstanceFile(instanceId, input, key), /violates FileWriteInput/);
  }
  await assert.rejects(client.listInstanceFiles(instanceId, { ...file, content: "not-in-contract" }, key), /violates FileListInput/);
});

test("terminal input receipts distinguish unknown and queue acceptance without claiming execution", () => {
  const validate = new Ajv2020({ strict: true }).compile(standaloneSchema(api, "TerminalInputReceipt"));
  const receipt = { sessionId, deliveryState: "unknown", errorCode: null };
  for (const deliveryState of ["unknown", "queued", "not_sent"]) {
    assert.ok(validate({ ...receipt, deliveryState }), JSON.stringify(validate.errors));
  }
  assert.ok(validate({ ...receipt, deliveryState: "not_sent", errorCode: "SESSION_NOT_ACTIVE" }));
  for (const value of [{ sessionId }, { ...receipt, deliveryState: "delivered" },
    { ...receipt, input: "must-not-echo" }, { ...receipt, errorCode: 1 }]) {
    assert.equal(validate(value), false);
  }
  const inputResponse = api.paths[`${prefix}/{id}/terminal/input`].post.responses["200"];
  const resizeResponse = api.paths[`${prefix}/{id}/terminal/resize`].post.responses["200"];
  assert.equal(inputResponse.content["application/json"].schema.$ref, "#/components/schemas/TerminalInputReceipt");
  assert.equal(resizeResponse.content["application/json"].schema.$ref, "#/components/schemas/TerminalSession");
  assert.throws(() => createDevelopmentMock("test", [
    { method: "POST", path: `${prefix}${scoped("terminal/input")}`, reply: { sessionId } },
  ]), /violates TerminalInputReceipt/);
});

test("process, metrics and logs retain native identity, bounded history and truthful nulls", async () => {
  const ajv = new Ajv2020({ strict: true });
  const validateProcess = ajv.compile(await load("schemas/instance-process.schema.json"));
  const validateMetrics = ajv.compile(await load("schemas/instance-metrics.schema.json"));
  const validateLogs = ajv.compile(await load("schemas/instance-logs.schema.json"));
  const idle = { state: "stopped", desiredState: "stopped", sessionId: null, generation: 0, process: null, databaseProcess: null,
    databasePort: null, runtimeIds: [], startedAt: null, endedAt: null, exitCode: null, reason: null, restartAt: null };
  assert.ok(validateProcess(idle));
  assert.equal(validateProcess({ ...idle, process: { pid: 42 } }), false);
  assert.equal(validateProcess({ ...idle, state: "online" }), false);
  assert.equal(validateProcess({ ...idle, databasePort: 0 }), false);
  assert.equal(validateMetrics({ ...idle, residentBytes: 0 }), false);
  const gap = { items: [], cursor: 9, hasMore: false, earliestSeq: null, gap: true };
  assert.ok(validateLogs(gap));
  const row = { seq: 12, sessionId, timestamp: 2, stream: "pty", text: "\u001b[32m中文\u001b[0m\n" };
  assert.ok(validateLogs({ ...gap, items: [row], cursor: 12, earliestSeq: 12 }));
  assert.equal(validateLogs({ ...gap, items: [{ ...row, stream: "stderr" }] }), false);
  assert.equal(validateLogs({ ...gap, items: Array(65).fill(row) }), false);
  const mock = [{ method: "GET", path: `${prefix}${scoped("logs")}?after=9&limit=64`, reply: gap }];
  const client = new TsukimiClient(createDevelopmentMock("test", mock));
  assert.deepEqual(await client.instanceLogs(instanceId, { after: 9, limit: 64 }), gap);
  for (const query of ["limit=65", "after=-1", "after=9007199254740992", "limit=1&limit=2", "q=unexpected"]) {
    assert.throws(() => createDevelopmentMock("test", [{ ...mock[0], path: `${prefix}${scoped("logs")}?${query}` }]), /query/);
  }
});

test("durable instance events and task kinds are recognized without claiming install success", async () => {
  const ajv = new Ajv2020({ strict: true });
  const validateEvent = ajv.compile(await load("schemas/event.schema.json"));
  const validateTask = ajv.compile(await load("schemas/task.schema.json"));
  const event = { seq: 1, timestamp: 2, type: "instance.ownerInterrupted", hostId: "local", instanceId, taskId: null, data: { automaticAttach: false } };
  assert.ok(validateEvent(event));
  assert.deepEqual(parseStreamFrame(JSON.stringify({ kind: "event", event })), { kind: "event", event });
  const logTailLost = { ...event, type: "instance.logTailLost", data: { sessionId } };
  assert.ok(validateEvent(logTailLost));
  assert.deepEqual(parseStreamFrame(JSON.stringify({ kind: "event", event: logTailLost })), { kind: "event", event: logTailLost });
  assert.throws(() => parseStreamFrame(JSON.stringify({ kind: "event", event: { ...event, type: "instance.externalAttached" } })));
  const task = { id: "8".repeat(32), index: 1, kind: "instance.install", state: "failed", attempt: 1, retryOf: null, resource: "runtime-store",
    progress: { completed: 0, total: 1, unit: "items" }, createdAt: 1, updatedAt: 2, result: null, error: { code: "BRIDGE_NOT_AVAILABLE", message: "Planned" } };
  for (const kind of ["instance.inspect", "instance.import", "instance.plan", "instance.install", "instance.start", "instance.stop", "instance.restart", "instance.forget", "instance.autoStart"]) {
    assert.ok(validateTask({ ...task, kind }), JSON.stringify(validateTask.errors));
  }
  assert.equal(validateTask({ ...task, kind: "instance.frameworkRestart" }), false);
  assert.equal(validateTask({ ...task, kind: "instance.executeShell" }), false);
});

test("owner shutdown requires local confirmation and acknowledges only a current owner memory transition", async () => {
  const routes = ["/api/v1/owner/state", "/api/v1/owner/shutdown"];
  for (const [index, path] of routes.entries()) {
    const operation = api.paths[path][index === 0 ? "get" : "post"];
    assert.deepEqual(operation["x-tsukimi-roles"], ["local"]);
    assert.equal(operation["x-tsukimi-transport"], "native-ipc");
    assert.ok(operation.responses["200"]);
  }
  const client = new TsukimiClient(createDevelopmentMock("test", [
    { method: "GET", path: routes[0], error: unavailable },
    { method: "POST", path: routes[1], error: unavailable },
  ]));
  await assert.rejects(client.ownerState(), executorUnavailable);
  await assert.rejects(client.shutdownOwner({ confirmed: true }, key), executorUnavailable);
  await assert.rejects(client.shutdownOwner({ confirmed: false }, key), /violates OwnerShutdownInput/);
  await assert.rejects(client.shutdownOwner({ confirmed: true, force: true }, key), /violates OwnerShutdownInput/);
  await assert.rejects(client.shutdownOwner({ confirmed: true }, ""), /Idempotency-Key/);
  assert.throws(() => createDevelopmentMock("test", [{ method: "POST", path: routes[1], reply: { stopping: false } }]), /violates OwnerStopping/);
});
