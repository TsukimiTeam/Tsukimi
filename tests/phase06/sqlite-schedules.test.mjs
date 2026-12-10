import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import Ajv2020 from "ajv/dist/2020.js";
import { standaloneSchema } from "../../scripts/contract-schema.mjs";

const api = JSON.parse(await readFile(new URL("../../schemas/openapi.json", import.meta.url), "utf8"));
const ajv = new Ajv2020({ strict: true });
const schema = (name) => ajv.compile(standaloneSchema(api, name));
const instanceRoute = "/api/v1/instances/{id}";
const sourcePath = "data/db/历史.sqlite";

function request(suffix) {
  const operation = api.paths[`${instanceRoute}/${suffix}`].post;
  assert.deepEqual(operation["x-tsukimi-roles"], ["local"]);
  assert.equal(operation["x-tsukimi-transport"], "native-ipc");
  assert.equal(operation.requestBody.required, true);
  const reference = operation.requestBody.content["application/json"].schema.$ref;
  return schema(reference.split("/").at(-1));
}

function accepts(validate, payload) {
  assert.ok(validate(payload), ajv.errorsText(validate.errors));
}

function rejects(validate, payloads) {
  for (const payload of payloads) {
    assert.equal(validate(payload), false, `Unexpected acceptance: ${JSON.stringify(payload)}`);
  }
}

test("SQLite requests require local sensitive approval, bounded reads and reviewed restores", () => {
  const scan = request("database/sqlite/scan");
  accepts(scan, { confirmedSensitive: true });
  rejects(scan, [{}, { confirmedSensitive: false }]);

  const query = request("database/sqlite/query");
  const pageRequest = { path: sourcePath, table: "events", limit: 100, offset: 10000, confirmedSensitive: true };
  accepts(query, pageRequest);
  rejects(query, [
    { ...pageRequest, path: "data/外部.sqlite" }, { ...pageRequest, limit: 101 },
    { ...pageRequest, offset: 10001 }, { ...pageRequest, sql: "SELECT 1" },
  ]);
  const exportPage = request("database/sqlite/export");
  accepts(exportPage, { ...pageRequest, format: "json" });
  rejects(exportPage, [{ ...pageRequest, format: "sql" }]);

  const backup = request("backups/sqlite/create");
  accepts(backup, { path: sourcePath, confirmed: true, confirmedSensitive: true });
  rejects(backup, [{ path: sourcePath, confirmed: true }, { path: sourcePath, confirmed: false, confirmedSensitive: true }]);

  const restore = request("backups/sqlite/restore");
  const reviewed = { backupId: "a".repeat(32), targetPath: "data/db/恢复.sqlite", revision: "b".repeat(64),
    confirmed: true, confirmedSensitive: true };
  accepts(restore, reviewed);
  rejects(restore, [{ ...reviewed, revision: "b".repeat(63) }, { ...reviewed, confirmedSensitive: false },
    { ...reviewed, targetPath: "data/db/archive/one/two/three/four/恢复.sqlite" }]);

  const page = schema("SqliteDataPage");
  const integer = { kind: "integer", value: "9007199254740993", truncated: false };
  const result = { path: sourcePath, table: "events", columns: ["count", "note"],
    rows: [[integer, { kind: "null", value: null, truncated: false }]], nextOffset: null };
  accepts(page, result);
  rejects(page, [{ ...result, rows: [[{ ...integer, value: Number(integer.value) }]] }]);
});

test("schedules restrict actions and recurrence and preserve nullable skip and dispatch history", () => {
  const schedule = request("schedules");
  const restart = { confirmed: true, action: "restart", recurrence: { kind: "interval", intervalSeconds: 300 },
    missedPolicy: "skip", enabled: true };
  const backup = { ...restart, action: "sqlite_backup", sqlitePath: sourcePath, confirmedSensitive: true,
    recurrence: { kind: "daily", hour: 2, minute: 30, utcOffsetMinutes: 480 }, missedPolicy: "run_once" };
  accepts(schedule, restart);
  accepts(schedule, backup);
  rejects(schedule, [
    { ...restart, confirmed: false }, { ...restart, sqlitePath: sourcePath }, { ...restart, action: "check_updates" },
    { ...restart, recurrence: { kind: "interval", intervalSeconds: 299 } },
    { ...backup, confirmedSensitive: false }, { ...backup, sqlitePath: null }, { ...backup, sqlitePath: "data/外部.sqlite" },
    { ...backup, recurrence: { ...backup.recurrence, utcOffsetMinutes: 841 } },
    { ...backup, recurrence: { ...backup.recurrence, timeZone: "Asia/Shanghai" } },
  ]);

  const runPage = schema("ScheduleRunPage");
  const skipped = { seq: 1, id: "c".repeat(32), scheduleId: "d".repeat(32), revision: 2, scheduledFor: 10,
    observedAt: 11, missedOccurrences: 1, state: "skipped", taskId: null, skipReason: "instance_busy",
    errorCode: null, dispatchedAt: null, finishedAt: null };
  const pending = { ...skipped, seq: 2, id: "e".repeat(32), scheduledFor: 20, observedAt: 21, missedOccurrences: 0,
    state: "pending", taskId: "f".repeat(32), skipReason: null };
  accepts(runPage, { items: [skipped, pending], cursor: 2, hasMore: false });
  rejects(runPage, [{ items: [{ ...skipped, dispatchedAt: "unknown" }], cursor: 1, hasMore: false }]);
});
