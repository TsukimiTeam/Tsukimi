import assert from "node:assert/strict";
import { readFile, stat } from "node:fs/promises";
import path from "node:path";
import Ajv2020 from "ajv/dist/2020.js";
import { standaloneSchema } from "../../scripts/contract-schema.mjs";

const [capturePath, ...extra] = process.argv.slice(2);
assert.ok(capturePath && path.isAbsolute(capturePath) && extra.length === 0,
  "Usage: node tests/phase05/project-results.mjs <absolute production response capture.json>");
const info = await stat(capturePath);
assert.ok(info.isFile() && info.size <= 128 * 1024, "Capture must be a bounded JSON file");
const responses = JSON.parse(await readFile(capturePath, "utf8"));
const api = JSON.parse(await readFile(new URL("../../schemas/openapi.json", import.meta.url), "utf8"));
const expected = ["DependencyChangePlan", "DependencyInstallReceipt"];
if (Object.hasOwn(responses, "PluginCatalog")) {
  expected.push("PluginCatalog", "PluginInventory", "PluginChangePlan", "PluginChangeReceipt");
}
assert.deepEqual(Object.keys(responses).sort(), expected.sort());

const validator = new Ajv2020({ strict: true });
let verified = 0;
for (const [schema, instances] of Object.entries(responses)) {
  assert.ok(Array.isArray(instances) && instances.length > 0, `Missing production ${schema} response`);
  const validate = validator.compile(standaloneSchema(api, schema));
  for (const instance of instances) {
    assert.ok(validate(instance), `${schema}: ${validator.errorsText(validate.errors)}`);
    verified++;
  }
}

for (const receipt of responses.DependencyInstallReceipt) {
  assert.ok(responses.DependencyChangePlan.some(({ review }) => review.revision === receipt.planRevision &&
    review.lockfileSha256 === receipt.lockfileSha256), "Dependency receipt did not refer to an actual reviewed lock");
}
for (const receipt of responses.PluginChangeReceipt ?? []) {
  assert.ok(responses.PluginChangePlan.some(({ review }) => review.operationId === receipt.operationId &&
    review.request.pluginId === receipt.pluginId && review.request.action === receipt.action),
  "Plugin receipt did not refer to an actual reviewed operation");
}
console.log(`phase05-production-response-schema: ${verified} actual responses; ${expected.length} strict JSON Schemas, plan/receipt relationships passed`);
