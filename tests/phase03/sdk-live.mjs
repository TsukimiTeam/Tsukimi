import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile, stat } from "node:fs/promises";
import path from "node:path";
import Ajv2020 from "ajv/dist/2020.js";
import { standaloneSchema } from "../../scripts/contract-schema.mjs";

const [capturePath, ...extra] = process.argv.slice(2);
assert.ok(capturePath && path.isAbsolute(capturePath) && extra.length === 0,
  "Usage: node tests/phase03/sdk-live.mjs <absolute native harness response capture.json>");
const info = await stat(capturePath);
assert.ok(info.isFile() && info.size <= 2 * 1024 * 1024, "Native response capture must be a bounded regular JSON file");
const capture = JSON.parse(await readFile(capturePath, "utf8"));
assert.ok(capture && typeof capture === "object" && !Array.isArray(capture));
const expected = {
  configuration: "InstanceConfiguration", process: "InstanceProcess", logs: "InstanceLogPage",
  metrics: "InstanceMetrics", fileRead: "FileReadResult", fileWrite: "FileDigest", fileList: "FileList",
  terminalInput: "TerminalInputReceipt", terminalResize: "TerminalSession", task: "Task", capabilities: "Capabilities",
};
for (const required of ["configuration", "process", "logs"]) assert.ok(Object.hasOwn(capture, required), `Missing real ${required} response`);
for (const field of Object.keys(capture)) assert.ok(Object.hasOwn(expected, field), `Unrecognized capture field ${field}`);

const api = JSON.parse(await readFile(new URL("../../schemas/openapi.json", import.meta.url), "utf8"));
const ajv = new Ajv2020({ strict: true });
let verified = 0;
for (const [field, value] of Object.entries(capture)) {
  const validate = ajv.compile(standaloneSchema(api, expected[field]));
  assert.ok(validate(value), `${field}/${expected[field]}: ${ajv.errorsText(validate.errors)}`);
  verified++;
}

const encoded = new TextEncoder();
let lastSeq = 0;
for (const entry of capture.logs.items) {
  assert.ok(entry.seq > lastSeq, "Captured log chunks are not strictly ordered");
  assert.ok(encoded.encode(entry.text).byteLength <= 2048, "Actual log chunk exceeds UTF-8 byte contract");
  assert.ok(capture.logs.earliestSeq !== null && capture.logs.earliestSeq <= entry.seq);
  lastSeq = entry.seq;
}
assert.ok(capture.logs.cursor >= lastSeq, "Log cursor moved behind a returned chunk");
if (capture.process.process !== null) assert.ok(capture.process.sessionId !== null);
if (capture.fileRead) {
  assert.ok(encoded.encode(capture.fileRead.content).byteLength <= 8192);
  assert.equal(createHash("sha256").update(capture.fileRead.content).digest("hex"), capture.fileRead.sha256,
    "Captured file digest does not describe actual response bytes");
}
if (capture.metrics) {
  assert.ok(capture.metrics.residentBytes > 0 && capture.metrics.processes.length > 0,
    "The native harness must capture metrics while its owned process is alive");
}
console.log(`phase03-native-response-schema: actual captured responses=${verified}; logs=${capture.logs.items.length}; JSON Schema and byte/cursor checks passed; capture validation is not SDK live control or Tauri GUI verification`);
