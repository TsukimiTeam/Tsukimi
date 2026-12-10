import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import Ajv2020 from "ajv/dist/2020.js";
import { standaloneSchema } from "../../scripts/contract-schema.mjs";

const api = JSON.parse(await readFile(new URL("../../schemas/openapi.json", import.meta.url), "utf8"));
const captures = JSON.parse(await readFile(process.argv[2], "utf8"));
const schemas = {
  initial: "InstanceBridge", installed: "BridgeConfiguration", connecting: "InstanceBridge",
  uninstalled: "BridgeConfiguration", history: "BridgeHistoryPage",
};
const validator = new Ajv2020({ strict: true });
for (const [key, name] of Object.entries(schemas)) {
  const validate = validator.compile(standaloneSchema(api, name));
  assert.ok(validate(captures[key]), `${name}: ${validator.errorsText(validate.errors)}`);
  assert.doesNotMatch(JSON.stringify(captures[key]), /"(?:token|password|secret|proof)":/i);
}
console.log(JSON.stringify({ check: "bridge_live_contract", validated: Object.keys(schemas).length }));
