import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { readFile } from "node:fs/promises";
import Ajv2020 from "ajv/dist/2020.js";
import { ApiError, HttpTransport, TsukimiClient } from "../../packages/sdk/dist/index.js";
import { standaloneSchema } from "../../scripts/contract-schema.mjs";
import { checkActualEventStream } from "./ws-live.mjs";

const origin = process.env.TSUKIMI_TEST_ORIGIN;
const cookie = process.env.TSUKIMI_TEST_COOKIE;
const csrfToken = process.env.TSUKIMI_TEST_CSRF;
if (!origin || !cookie || !csrfToken) throw new Error("The native HTTP real-server harness must supply its private authenticated session");
const location = new URL(origin);
if (location.protocol !== "http:" || location.hostname !== "127.0.0.1" || location.origin !== origin) {
  throw new Error("Phase 03 SDK acceptance only permits the native harness's exact IPv4 loopback origin");
}

const api = JSON.parse(await readFile(new URL("../../schemas/openapi.json", import.meta.url), "utf8"));
const ajv = new Ajv2020({ strict: true });
const client = new TsukimiClient(new HttpTransport({ baseUrl: origin, origin, cookie, csrfToken }));
const privateTaskId = process.env.TSUKIMI_TEST_INSTANCE_TASK_ID;
const privateInstanceId = process.env.TSUKIMI_TEST_INSTANCE_ID;
for (const identifier of [privateTaskId, privateInstanceId]) {
  if (identifier) assert.match(identifier, /^[a-f0-9]{32}$/);
}
let verified = 0;
async function check(name, pending) {
  const result = await pending;
  const validate = ajv.compile(standaloneSchema(api, name));
  assert.ok(validate(result), `${name}: ${ajv.errorsText(validate.errors)}`);
  verified++;
  return result;
}

function assertVisible(event) {
  if (privateTaskId) assert.notEqual(event.taskId, privateTaskId, "The remote event stream disclosed a local instance task");
  if (privateInstanceId) assert.notEqual(event.instanceId, privateInstanceId, "The remote event stream disclosed a private instance event");
  assert.ok(!event.type.startsWith("instance.") || event.type === "instance.registered",
    "The remote event stream disclosed a new local instance operation");
  assert.ok(typeof event.data.kind !== "string" || !event.data.kind.startsWith("instance."),
    "The remote event stream disclosed a local task kind");
}

await check("Health", client.health());
const capabilities = await check("Capabilities", client.capabilities());
for (const id of ["instance.inspect", "instance.import", "instance.plan", "instance.checkout", "instance.configuration",
  "instance.lifecycle", "instance.logs", "instance.metrics", "instance.files", "terminal.input", "terminal.resize", "owner.shutdown",
  "bridge.session", "bridge.configure", "bridge.history"]) {
  assert.deepEqual(capabilities.items.find((entry) => entry.id === id), {
    id, status: "unsupported", reason: "requires_authenticated_current_user_ipc",
  });
}
assert.ok(capabilities.items.some((entry) => entry.id === "instance.install" && entry.status === "unsupported" && entry.reason),
  "Source checkout must not claim full framework installation capability");
assert.ok(capabilities.items.some((entry) => entry.id === "accounts.login" && entry.status === "unsupported" && entry.reason),
  "Bridge observations must not authorize real account actions");
const instances = await check("InstancePage", client.instances({ limit: 100 }));
if (privateInstanceId) {
  const privateInstance = instances.items.find((instance) => instance.id === privateInstanceId);
  if (privateInstance) assert.equal(privateInstance.projectPath, "", "Remote instance metadata disclosed a private project path");
}
const tasks = await check("TaskPage", client.tasks({ limit: 100 }));
assert.ok(tasks.items.every((task) => !task.kind.startsWith("instance.")), "HTTP task lists exposed a local instance task");
const snapshot = await check("Snapshot", client.snapshot());
assert.ok(snapshot.tasks.every((task) => !task.kind.startsWith("instance.")), "HTTP snapshot exposed a local instance task");
const replayAfter = Math.max(0, snapshot.cursor - 80);
const eventPage = await check("EventPage", client.events({ after: replayAfter, limit: 100 }));
assert.ok(eventPage.cursor >= replayAfter);
for (const event of eventPage.items) assertVisible(event);

const id = instances.items[0]?.id ?? "1".repeat(32);
const runtimeId = "2".repeat(32);
const sessionId = "3".repeat(32);
const path = process.platform === "win32" ? "C:\\phase03-contract-unavailable" : "/tmp/phase03-contract-unavailable";
const base = { projectPath: path, gitRuntimeId: runtimeId, confirmed: true };
const forbidden = (error) => error instanceof ApiError && error.status === 403 && error.body.code === "LOCAL_AUTHORIZATION_REQUIRED";
const calls = [
  () => client.ownerState(),
  () => client.shutdownOwner({ confirmed: true }, randomUUID()),
  () => client.inspectInstance(base, randomUUID()),
  () => client.importInstance({ ...base, name: "月见" }, randomUUID()),
  () => client.planInstance({ ...base, name: "月见", framework: "trss", nodeRuntimeId: runtimeId, pnpmRuntimeId: runtimeId, bridgeRequested: true }, randomUUID()),
  () => client.installInstance({ planId: runtimeId, confirmed: true }, randomUUID()),
  ...["startInstance", "stopInstance", "restartInstance", "forgetInstance"].map((action) => () => client[action](id, { confirmed: true }, randomUUID())),
  () => client.instanceConfiguration(id),
  () => client.updateInstanceConfiguration(id, { configuration: {}, confirmed: true }, randomUUID()),
  () => client.instanceProcess(id),
  () => client.instanceMetrics(id),
  () => client.instanceLogs(id, { after: 0, limit: 64 }),
  () => client.instanceBridge(id),
  () => client.configureInstanceBridge(id, { revision: 0, action: "install", confirmed: true }, randomUUID()),
  () => client.instanceBridgeHistory(id, { after: 0, limit: 100 }),
  () => client.sendTerminalInput(id, { sessionId, input: "explicit-authorization-rejection-only", confirmed: true }, randomUUID()),
  () => client.resizeTerminal(id, { sessionId, columns: 120, rows: 30, confirmed: true }, randomUUID()),
  () => client.listInstanceFiles(id, { path: ".", confirmed: true }, randomUUID()),
  () => client.readInstanceFile(id, { path: "app.js", confirmed: true }, randomUUID()),
  () => client.writeInstanceFile(id, { path: "app.js", content: "not-executed", expectedSha256: "4".repeat(64), confirmed: true }, randomUUID()),
];
for (const call of calls) await assert.rejects(call(), forbidden);

if (privateTaskId) {
  await assert.rejects(client.task(privateTaskId), forbidden);
  await assert.rejects(client.cancelTask(privateTaskId, {}, randomUUID()), forbidden);
  await assert.rejects(client.retryTask(privateTaskId, {}, randomUUID()), forbidden);
}
const viewerCookie = process.env.TSUKIMI_TEST_VIEWER_COOKIE;
const viewerCsrf = process.env.TSUKIMI_TEST_VIEWER_CSRF;
if (viewerCookie || viewerCsrf) {
  assert.ok(viewerCookie && viewerCsrf, "The viewer session must supply both cookie and CSRF");
  const viewer = new TsukimiClient(new HttpTransport({ baseUrl: origin, origin, cookie: viewerCookie, csrfToken: viewerCsrf }));
  await assert.rejects(viewer.ownerState(), forbidden);
  await assert.rejects(viewer.shutdownOwner({ confirmed: true }, randomUUID()),
    (error) => error instanceof ApiError && error.status === 403 && error.body.code === "forbidden");
  await assert.rejects(viewer.instanceLogs(id), (error) => error instanceof ApiError && error.status === 403);
  const viewerTasks = await check("TaskPage", viewer.tasks({ limit: 100 }));
  assert.ok(viewerTasks.items.every((task) => !task.kind.startsWith("instance.")));
  const viewerEvents = await check("EventPage", viewer.events({ after: replayAfter, limit: 100 }));
  for (const event of viewerEvents.items) assertVisible(event);
  if (privateTaskId) await assert.rejects(viewer.task(privateTaskId), (error) => error instanceof ApiError && error.status === 403);
}
const anonymous = new TsukimiClient(new HttpTransport({ baseUrl: origin }));
await assert.rejects(anonymous.instanceLogs(id), (error) => error instanceof ApiError && error.status === 401);
const streamFrames = await checkActualEventStream({ origin, cookie, cursor: replayAfter, client, assertVisible, check });
console.log(`sdk-phase03-http: actual validated responses=${verified}; all ${calls.length} native-only operations refused to HTTP admin; anonymous refused; actual WebSocket frames=${streamFrames}; hidden instance task/events absent before later settings marker; no project/process IO simulated`);
