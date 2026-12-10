import assert from "node:assert/strict";
import { createRequire } from "node:module";
import path from "node:path";
import { createInterface } from "node:readline";

const [trialProject, databaseDirectory] = process.argv.slice(2);
const requireFromTrial = createRequire(path.join(trialProject, "package.json"));
assert.equal(process.versions.node, "24.14.1");
assert.equal(requireFromTrial("level/package.json").version, "10.0.0");
const { Level } = requireFromTrial("level");
const database = new Level(databaseDirectory, { valueEncoding: "json" });
const input = createInterface({ input: process.stdin });
try {
  await database.open();
  await database.put("fixture-contact", { name: "月见", fixture: true });
  assert.deepEqual(await database.get("fixture-contact"), { name: "月见", fixture: true });
  const released = new Promise((resolve) => {
    input.once("line", resolve);
    input.once("close", resolve);
  });
  console.log("leveldb-ready");
  await released;
  assert.deepEqual(await database.get("fixture-contact"), { name: "月见", fixture: true });
} finally {
  input.close();
  await database.close();
}
console.log("leveldb-closed");
