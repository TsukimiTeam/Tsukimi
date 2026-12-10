import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import path from "node:path";
import Ajv2020 from "ajv/dist/2020.js";
import { standaloneSchema } from "../../scripts/contract-schema.mjs";

const file = process.argv[2];
assert.ok(file && path.isAbsolute(file), "Pass an absolute native production capture path");
const api = JSON.parse(await readFile(new URL("../../schemas/openapi.json", import.meta.url), "utf8"));
const capture = JSON.parse(await readFile(file, "utf8"));
const ajv = new Ajv2020({ strict: true });
let count = 0;
for (const [name, values] of Object.entries(capture)) {
  assert.ok(Array.isArray(values) && values.length > 0);
  const validate = ajv.compile(standaloneSchema(api, name));
  for (const result of values) {
    assert.ok(validate(result), `${name}: ${JSON.stringify(validate.errors)}`);
    count += 1;
  }
}
assert.ok(count > 0);
console.log(`Strict OpenAPI validation passed for ${count} captured production results.`);
