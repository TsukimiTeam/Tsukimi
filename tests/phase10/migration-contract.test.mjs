import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

const openapi = JSON.parse(await readFile(new URL("../../schemas/openapi.json", import.meta.url), "utf8"));
const operations = Object.values(openapi.paths).flatMap((path) => Object.values(path));

test("offline migration operations are native-only and secrets are excluded from the task receipt", () => {
  for (const id of ["migrationTarget", "exportInstanceMigration", "instanceMigrationTicket", "importInstanceMigration", "activateInstanceMigration"]) {
    const operation = operations.find((item) => item.operationId === id);
    assert.ok(operation);
    assert.equal(operation["x-tsukimi-transport"], "native-ipc");
    assert.deepEqual(operation["x-tsukimi-roles"], ["local"]);
  }
  const schemas = openapi.components.schemas;
  assert.ok(schemas.MigrationTicket.required.includes("handoffCode"));
  assert.equal(schemas.MigrationReceipt.properties.handoffCode, undefined);
  assert.equal(schemas.MigrationImportInput.additionalProperties, false);
  assert.deepEqual(schemas.OwnerShutdownInput.required, ["confirmed"]);
  assert.equal(schemas.OwnerShutdownInput.properties.onlyIfIdle.const, true);
});
