import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import Ajv2020 from "ajv/dist/2020.js";
import { ApiError, HttpTransport, TsukimiClient } from "../../packages/sdk/dist/index.js";
import { standaloneSchema } from "../../scripts/contract-schema.mjs";

const origin = process.env.TSUKIMI_TEST_ORIGIN;
const cookie = process.env.TSUKIMI_TEST_COOKIE;
const csrfToken = process.env.TSUKIMI_TEST_CSRF;
if (!origin || !cookie || !csrfToken) throw new Error("The real-server harness must provide TSUKIMI_TEST_ORIGIN, TSUKIMI_TEST_COOKIE and TSUKIMI_TEST_CSRF");
const location = new URL(origin);
if (location.protocol !== "http:" || location.hostname !== "127.0.0.1" || location.origin !== origin) {
  throw new Error("The smoke test only accepts the exact private IPv4 loopback server origin");
}
const api = JSON.parse(await readFile(new URL("../../schemas/openapi.json", import.meta.url), "utf8"));
const ajv = new Ajv2020({ strict: true });
const client = new TsukimiClient(new HttpTransport({ baseUrl: origin, origin, cookie, csrfToken, timeoutMs: 3000 }));
let verified = 0;
async function check(name, result) {
  const value = await result;
  const validate = ajv.compile(standaloneSchema(api, name));
  assert.ok(validate(value), `${name}: ${ajv.errorsText(validate.errors)}`);
  verified++;
  return value;
}
const health = await check("Health", client.health());
const capabilities = await check("Capabilities", client.capabilities());
assert.ok(capabilities.items.some((item) => item.id === "service.health" && item.status === "available"));
await check("Settings", client.settings());
const paging = { after: 0, limit: 3 };
const instances = await check("InstancePage", client.instances(paging));
if (instances.items.length) await check("Instance", client.instance(instances.items[0].id));
const tasks = await check("TaskPage", client.tasks(paging));
if (tasks.items.length) await check("Task", client.task(tasks.items[0].id));
await check("EventPage", client.events(paging));
await check("Snapshot", client.snapshot());
const anonymous = new TsukimiClient(new HttpTransport({ baseUrl: origin, timeoutMs: 3000 }));
await assert.rejects(anonymous.health(), (error) => error instanceof ApiError && error.status === 401);
console.log(`sdk-live: authenticated health=${health.status}; protocol=${health.protocolVersion}; validated responses=${verified}; anonymous rejection verified`);
