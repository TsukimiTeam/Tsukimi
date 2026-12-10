"""Production Windows IPC for database, snapshot, schedule, monitor and diagnostic evidence."""

import argparse
from contextlib import closing, contextmanager
import json
import os
from pathlib import Path
import secrets
import shutil
import socket
import sqlite3
import stat
import subprocess
import sys
import tempfile
import time


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests/phase05"))
from profile_owner import Client, Local, PHASE03, check, digest, git_runtime, outcome, owned, prepare_projects, ready

UPSTREAM_UTIL = "056082408e2f2ff80384fe714f61894f9a4149ade3c8553cb70ede6084cd6349"
LEVEL_PATH = "data/QQBot/fixture/Friend-leveldb"
SQLITE_PATH = "data/db/业务.db"
REPAIR = "useAutomaticManagedDatabasePort"


def operations_path(route, method):
    return route + "/diagnostics" + ("/" + method if method else "")


def assert_error(client, method, route, status, code, body=None, key=None):
    result = client.request(method, route, body, status=status, key=key)
    check(result["code"] == code, f"Unexpected error code: {result['code']}")


def diagnostics_flow(local, web, data, route, project, captures):
    sentinel = project / "data" / "private-test-value.txt"
    sentinel.parent.mkdir(exist_ok=True)
    sensitive_fixture = "fixture-" + secrets.token_hex(20)
    sentinel.write_text(sensitive_fixture, "utf8")
    original = digest(sentinel)
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
        listener.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
        listener.bind(("127.0.0.1", 0))
        listener.listen(16)
        port = listener.getsockname()[1]
        configuration = local.request("GET", route + "/configuration")
        configuration["notes"] = sensitive_fixture
        configuration["database"] = {"mode": "managed", "host": "127.0.0.1", "port": port}
        before = local.request("PUT", route + "/configuration", {"confirmed": True, "configuration": configuration})
        plan_route = operations_path(route, "")
        report_route = operations_path(route, "export")
        repair_route = operations_path(route, "repair")
        plan = local.request("GET", plan_route)["repairPlan"]
        check(plan["action"] == REPAIR and plan["currentPort"] == port
              and plan["expectedRevision"] == before["revision"] and plan["proposedPort"] == 0,
              "Repair preview did not match the real port listener")
        report = local.request("GET", report_route)
        exported = json.dumps(report, ensure_ascii=False)
        check(all(secret not in exported for secret in (sensitive_fixture, plan["token"], str(project), route.split("/")[-1])),
              "Diagnostic export contains a private value")
        checks = {item["id"]: item for item in report["checks"]}
        check(checks["port"]["code"] == "MANAGED_PORT_ACCEPTS_CONNECTION"
              and checks["projectAccess"]["status"] == "ok" and checks["disk"]["evidence"] > 0
              and checks["nativeModules"]["status"] == "unknown" and checks["mirrors"]["status"] == "unknown",
              "Diagnosis omitted live evidence or guessed an unknown value")
        captures["DiagnosticReport"] = [report]
        request = {field: plan[field] for field in ("expectedRevision", "expiresAt", "token")}
        request["confirmed"] = True
        for invocation, method, body in ((plan_route, "GET", None), (report_route, "GET", None), (repair_route, "POST", request)):
            assert_error(web, method, invocation, 403, "LOCAL_AUTHORIZATION_REQUIRED", body,
                         key="web-diagnostics-rejection" if body else None)
        assert_error(local, "POST", repair_route, 400, "VALIDATION_ERROR", {**request, "confirmed": False})
        assert_error(local, "POST", repair_route, 409, "DIAGNOSTIC_PLAN_CHANGED", {**request, "expectedRevision": before["revision"] + 1})
        database = data / "state" / "manager.sqlite"
        with closing(sqlite3.connect(database)) as connection, connection:
            connection.execute("CREATE TRIGGER phase06_test_fault BEFORE INSERT ON events WHEN NEW.event_type='instance.diagnosticRepair' BEGIN SELECT RAISE(ABORT,'test fault'); END")
        assert_error(local, "POST", repair_route, 500, "STORAGE_ERROR", request, key="repair-after-fault")
        check(local.request("GET", route + "/configuration") == before and digest(sentinel) == original,
              "A failed diagnostic repair changed project data or configuration")
        with closing(sqlite3.connect(database)) as connection, connection:
            connection.execute("DROP TRIGGER phase06_test_fault")
        applied = local.request("POST", repair_route, request, key="repair-after-fault")
        replay = local.request("POST", repair_route, request, key="repair-after-fault")
        check(replay == applied == {"action": REPAIR, "port": 0, "revision": before["revision"] + 1},
              "Repair was not committed exactly once")
        assert_error(local, "POST", repair_route, 409, "DIAGNOSTIC_PLAN_CHANGED", request)
        after = local.request("GET", route + "/configuration")
        before["revision"] += 1
        before["database"]["port"] = 0
        check(after == before and digest(sentinel) == original,
              "Repair changed unrelated settings or data")
        with socket.create_connection(("127.0.0.1", port), timeout=2):
            pass
        with closing(sqlite3.connect(database)) as connection:
            count = connection.execute("SELECT COUNT(*) FROM audit WHERE action='instance.diagnosticRepair'").fetchone()[0]
            check(count == 1, "Repair audit did not match the one committed change")
        captures["DiagnosticRepairReceipt"] = [applied]
        captures["InstanceDiagnostics"] = [local.request("GET", plan_route)]
        check(captures["InstanceDiagnostics"][0]["repairPlan"] is None, "Completed repair still offered an old plan")
    outcome("diagnostic_repair", native_ipc=True, real_port_conflict=True, web_denied=True,
            review_required=True, sqlite_audit_failure_rolled_back=True, audited_once=True,
            project_bytes_unchanged=True, outside_listener_preserved=True, exported_metadata_only=True)


@contextmanager
def hold_leveldb(node, trial, database, base):
    log = base / "leveldb-fixture.log"
    environment = {name: os.environ[name] for name in ("SYSTEMROOT", "WINDIR", "TEMP", "TMP") if name in os.environ}
    with log.open("wb") as output:
        with subprocess.Popen([node, ROOT / "tests/phase06/leveldb-lock.mjs", trial, database],
                              cwd=base, env=environment, stdin=subprocess.PIPE, stdout=output,
                              stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW) as child:
            try:
                PHASE03.wait_for(lambda: b"leveldb-ready" in log.read_bytes() or child.poll() is not None, timeout=12)
                check(child.poll() is None and b"leveldb-ready" in log.read_bytes(), "Native LevelDB fixture did not open")
                yield
            finally:
                if child.poll() is None:
                    try:
                        child.communicate(input=b"close\n", timeout=10)
                    except subprocess.TimeoutExpired:
                        child.kill()
                        child.wait(timeout=5)
                        raise
            check(child.returncode == 0 and b"leveldb-closed" in log.read_bytes(), "Native LevelDB fixture did not close cleanly")


def leveldb_flow(local, web, project, route, captures, args, base):
    check(digest(args.level_project / "lib/util.js") == UPSTREAM_UTIL, "The fixed TRSS LevelDB call site changed")
    pinned = args.level_project / "node_modules/.pnpm/classic-level@3.0.0/node_modules/classic-level/package.json"
    check(json.loads(pinned.read_text("utf8"))["version"] == "3.0.0", "Wrong audited classic-level dependency")
    database = project / LEVEL_PATH
    database.parent.mkdir(parents=True)
    inspect = route + "/database/leveldb/inspect"
    with hold_leveldb(args.node, args.level_project, database, base):
        assert_error(web, "POST", inspect, 403, "LOCAL_AUTHORIZATION_REQUIRED", {"path": LEVEL_PATH}, key="web-leveldb")
        assert_error(local, "POST", inspect, 400, "VALIDATION_ERROR", {"path": "data/../Friend-leveldb"})
        locked = local.request("POST", inspect, {"path": LEVEL_PATH})
        check(locked["lockState"] == "busy" and locked["access"] == "inspectionOnly",
              "The native LevelDB lock was not observed")
    released = local.request("POST", inspect, {"path": LEVEL_PATH})
    check(released["lockState"] == "notObserved" and released["access"] == "inspectionOnly",
          "Released lock did not remain inspection only")
    captures["LevelDbInspection"] = [locked, released]
    outcome("leveldb_lock", trss_util_sha256=UPSTREAM_UTIL, node="24.14.1", level="10.0.0",
            classic_level="3.0.0", verified_readback=True, held_lock="busy", released_lock="notObserved",
            production_opens_leveldb=False, fixture_not_framework=True)


def sqlite_flow(local, web, data, project, instance, captures):
    route = "instances/" + instance
    database = project / SQLITE_PATH
    database.parent.mkdir(parents=True)
    (database.parent / "not-a-database.db").write_text("not a SQLite header", "utf8")
    (database.parent / "cache").mkdir()
    approval = {"confirmedSensitive": True}
    query = {**approval, "path": SQLITE_PATH, "table": "records", "limit": 1, "offset": 0}
    with closing(sqlite3.connect(database, isolation_level=None)) as source:
        check(source.execute("PRAGMA journal_mode=WAL").fetchone()[0] == "wal", "Failed to start actual WAL writer")
        source.execute("PRAGMA wal_autocheckpoint=0")
        source.execute("CREATE TABLE records (entry TEXT NOT NULL, contents BLOB)")
        source.execute("CREATE INDEX text_index ON records(entry)")
        checkpoint = source.execute("PRAGMA wal_checkpoint(TRUNCATE)").fetchone()
        check(checkpoint[0] == 0, "Could not checkpoint the empty database schema")
        source.execute("INSERT INTO records(rowid, entry, contents) VALUES (41, '=公式fixture', x'00ff')")
        wal = database.with_name(database.name + "-wal")
        check(wal.stat().st_size > 32, "Reader fixture did not retain WAL frames")
        source_before = digest(database), digest(wal)
        assert_error(web, "POST", route + "/database/sqlite/query", 403, "LOCAL_AUTHORIZATION_REQUIRED", query, key="web-sqlite")
        local.request("POST", route + "/database/sqlite/query", {**query, "sql": "SELECT 1"}, status=400)
        scan = local.request("POST", route + "/database/sqlite/scan", approval)
        check([item["path"] for item in scan["items"]] == [SQLITE_PATH] and scan["items"][0]["journalMode"] == "wal",
              "SQLite discovery confused a WAL, non-SQLite or unrelated file")
        schema = local.request("POST", route + "/database/sqlite/schema", {**approval, "path": SQLITE_PATH})
        check(schema["tables"][0]["indexes"][0]["name"] == "text_index", "Actual SQLite index was not reported")
        page = local.request("POST", route + "/database/sqlite/query", query)
        check(page["rows"][0][0]["value"] == "=公式fixture" and page["rows"][0][1]["value"] == "00ff",
              "SQLite WAL text and blob were not read exactly")
        csv = local.request("POST", route + "/database/sqlite/export", {**query, "format": "csv"})
        check("'=公式fixture" in csv["content"], "CSV did not neutralize spreadsheet text")
        metadata = PHASE03.task(local, route + "/backups/sqlite/create", {**approval, "path": SQLITE_PATH, "confirmed": True})
        snapshot = metadata["result"]
        portable = data / "backups/instance-sqlite" / instance / snapshot["backupId"] / "snapshot.sqlite"
        check(digest(portable) == snapshot["sha256"] and (digest(database), digest(wal)) == source_before,
              "Production snapshot digest mismatch or source modified")
        source.execute("INSERT INTO records(rowid, entry) VALUES (43, 'after snapshot')")
        target = "data/db/restored.db"
        restore = {**approval, "backupId": snapshot["backupId"], "targetPath": target}
        preview = local.request("POST", route + "/backups/sqlite/preview", restore)
        check(preview["conflict"] == "none" and preview["requiresStopped"], "Wrong restore preview")
        result = PHASE03.task(local, route + "/backups/sqlite/restore", {**restore, "revision": preview["revision"], "confirmed": True})["result"]
        destination = project / target
        check(digest(destination) == snapshot["sha256"] == result["sha256"], "Restored bytes changed")
        with closing(sqlite3.connect(destination.as_uri() + "?mode=ro&immutable=1", uri=True)) as read_back:
            check(read_back.execute("PRAGMA quick_check").fetchone()[0] == "ok", "Restored database integrity failed")
            check(read_back.execute("SELECT rowid, entry, contents FROM records").fetchall() == [(41, "=公式fixture", b"\x00\xff")],
                  "The restored snapshot did not include exactly the preexisting WAL revision and rowid")
        occupied = local.request("POST", route + "/backups/sqlite/preview", restore)
        check(occupied["conflict"] == "occupied" and source.execute("SELECT count(*) FROM records").fetchone() == (2,),
              "Restore did not preserve its target or the original database")
        captures.update(SqliteDatabaseScan=[scan], SqliteSchema=[schema], SqliteDataPage=[page], SqliteExportPage=[csv],
                        SqliteBackupManifest=[snapshot], SqliteRestorePreview=[preview, occupied], SqliteRestoreReceipt=[result])
    outcome("sqlite_native_ipc", actual_wal_frames=True, sqlite_version=sqlite3.sqlite_version, rows_in_snapshot=1,
            source_added_after_snapshot=True, restored_exact_hash=True, restored_original_rowid=True,
            separate_target=True, cross_os_run=False)


def import_runtime(local, data, cache, provider):
    manifest = next(item for item in local.request("GET", "runtimes/catalog")["items"] if item["provider"] == provider)
    archive = PHASE03.PREVIOUS.find_archive(cache, manifest)
    name = manifest["integrity"]["sha256"] + ".archive"
    shutil.copyfile(archive, data / "inbox" / name)
    reply = PHASE03.task(local, "runtimes/import", {"manifestId": manifest["id"], "fileName": name, "confirmed": True})
    outcome("fixture_runtime", provider=provider, version=manifest["version"], verified_archive=True)
    return reply["result"]["runtimeIds"][0]


def force_fixture_due(data, schedule):
    timestamp = time.time_ns() // 1_000_000 - 500
    with closing(sqlite3.connect(data / "state/manager.sqlite")) as connection, connection:
        changed = connection.execute("UPDATE schedules SET next_run_at=? WHERE id=? AND revision=1", (timestamp, schedule["id"]))
        check(changed.rowcount == 1, "Could not make the isolated schedule due")
    return timestamp


def redis_write_flow(local, web, data, endpoint, key, before, captures):
    edit = {**key, "action": "replaceString", "valueHex": "月见替换\x00".encode().hex()}
    preview_endpoint = endpoint + "write-preview"
    write_endpoint = endpoint + "write"
    assert_error(web, "POST", preview_endpoint, 403, "LOCAL_AUTHORIZATION_REQUIRED", edit, key="web-redis-preview")
    preview = local.request("POST", preview_endpoint, edit)
    check(preview["action"] == edit["action"] and preview["keyHex"] == key["keyHex"] and preview["ttlPreserved"]
          and preview["previousBytes"] * 2 == len(before["entries"][0]["valueHex"])
          and preview["plannedBytes"] * 2 == len(edit["valueHex"]) and len(preview["token"]) == 96,
          "Redis review did not describe the exact bounded change")
    request = {"change": edit, "token": preview["token"], "expiresAt": preview["expiresAt"], "confirmed": True}
    assert_error(web, "POST", write_endpoint, 403, "LOCAL_AUTHORIZATION_REQUIRED", request, key="web-redis-write")
    assert_error(local, "POST", write_endpoint, 400, "VALIDATION_ERROR", {**request, "confirmed": False})
    assert_error(local, "POST", write_endpoint, 409, "REDIS_PREVIEW_STALE", {**request, "expiresAt": 0})
    idempotency_key = "redis-review-side-effect"
    receipt = local.request("POST", write_endpoint, request, key=idempotency_key)
    check(receipt["outcome"] == "applied", "Reviewed Redis write did not apply")
    check(local.request("POST", write_endpoint, request, key=idempotency_key) == receipt,
          "Redis write receipt did not replay idempotently")
    assert_error(local, "POST", write_endpoint, 409, "IDEMPOTENCY_CONFLICT",
                 {**request, "expiresAt": 0}, key=idempotency_key)
    after = local.request("POST", endpoint + "read", key)
    check(after["entries"][0]["valueHex"] == edit["valueHex"]
          and after["key"]["ttlMilliseconds"] == before["key"]["ttlMilliseconds"] == "-1",
          "Redis readback lost binary bytes or the persistent TTL state")
    with closing(sqlite3.connect(data / "state/manager.sqlite")) as connection:
        events = connection.execute("SELECT data FROM events WHERE event_type='instance.redisWriteReserved'").fetchall()
        check(len(events) == 1 and json.loads(events[0][0]) == {"receiptId": receipt["receiptId"], "database": 0,
              "action": "replaceString", "outcome": "unknown"}, "Redis write reservation leaked content or duplicated dispatch")
    captures["RedisValuePage"].append(after)
    captures["RedisWriteReceipt"] = [receipt]
    outcome("redis_reviewed_write", native_ipc=True, web_denied=True, replaced_binary_safe=True, persistent_ttl_preserved=True,
            expired_and_unconfirmed_denied=True, single_redacted_reservation=True, idempotent_receipt=True)
    return after


def restart_and_monitor_flow(local, web, data, project, instance, captures, cache):
    route = "instances/" + instance
    providers = {name: import_runtime(local, data, cache, name) for name in ("node", "redis_windows")}
    local.request("PUT", route + "/bindings", {"bindings": [{"provider": name, "runtimeId": runtime} for name, runtime in providers.items()]})
    shutil.copyfile(ROOT / "tests/phase03/process-fixture.cjs", project / "fixture.cjs")
    configuration = local.request("GET", route + "/configuration")
    configuration.update(entrypoint="fixture.cjs", environment={"TEST_INSTANCE": "月见运维fixture"})
    local.request("PUT", route + "/configuration", {"confirmed": True, "configuration": configuration})
    PHASE03.task(local, route + "/start", {"confirmed": True})
    before = local.request("GET", route + "/process")
    PHASE03.wait_for(lambda: "phase03-fixture" in PHASE03.logs(local, instance)[0])
    PHASE03.input_line(local, instance, "save")
    PHASE03.wait_for(lambda: "database-save:+OK" in PHASE03.logs(local, instance)[0])
    redis = route + "/database/redis/"
    expected = {"keyHex": "phase03:中文".encode().hex()}
    assert_error(web, "GET", redis + "status", 403, "LOCAL_AUTHORIZATION_REQUIRED")
    status = local.request("GET", redis + "status")
    check(status["state"] == "online" and status["info"]["version"] == "8.12.1" and status["info"]["memory"]["usedBytes"] > 0,
          "Did not observe the actual verified Redis process")
    key_page = local.request("POST", redis + "scan", {"database": 0, "limit": 1})
    check(key_page["keys"][0]["keyHex"] == expected["keyHex"], "Bounded SCAN did not find the actual stored key")
    value_page = local.request("POST", redis + "read", expected)
    check(bytes.fromhex(value_page["entries"][0]["valueHex"]).decode() == "月见运维fixture", "Redis value not read exactly")
    captures.update(InstanceRedisStatus=[status], RedisKeyPage=[key_page], RedisValuePage=[value_page])
    applied_value = redis_write_flow(local, web, data, redis, expected, value_page, captures)

    def observed_sample():
        page = local.request("GET", route + "/resource-history?resolution=raw&limit=40")
        for item in page["items"]:
            if item["sessionId"] == before["sessionId"] and item["redisMemoryBytes"] and item["processCount"] >= 1:
                return page
        return None

    resource = PHASE03.wait_for(observed_sample, timeout=45)
    last = resource["items"][-1]
    check(last["residentBytes"] > 0 and last["projectAvailableBytes"] > 0 and last["node"] is None
          and last["accounts"] is None and last["bridgeState"] == "unavailable", "Resource readout guessed missing Bridge data or omitted OS evidence")
    captures["ResourceHistoryPage"] = [resource, local.request("GET", route + "/resource-history?resolution=hourly")]
    endpoint = route + "/schedules"
    schedule_config = {"confirmed": True, "action": "restart", "recurrence": {"kind": "interval", "intervalSeconds": 300},
                       "missedPolicy": "run_once", "enabled": True}
    schedule = local.request("POST", endpoint, schedule_config, status=201, key="schedule-once")
    check(local.request("POST", endpoint, schedule_config, status=201, key="schedule-once") == schedule, "Schedule creation duplicated")
    assert_error(web, "GET", endpoint + "?limit=2", 403, "LOCAL_AUTHORIZATION_REQUIRED")
    due = force_fixture_due(data, schedule)
    history = endpoint + "/" + schedule["id"] + "/runs"

    def observe_schedule():
        page = local.request("GET", history + "?limit=10")
        return page if page["items"] and page["items"][0]["state"] in {"succeeded", "failed", "skipped"} else None

    runs = PHASE03.wait_for(observe_schedule, timeout=35)
    check(len(runs["items"]) == 1 and runs["items"][0]["state"] == "succeeded" and runs["items"][0]["scheduledFor"] == due,
          f"Scheduled owned restart did not complete: {[(run['state'], run['errorCode'], run['skipReason']) for run in runs['items']]}")
    after = local.request("GET", route + "/process")
    check(after["state"] == "running" and after["sessionId"] != before["sessionId"], "No new owned process session")
    retained = local.request("POST", redis + "read", expected)
    check(retained["entries"] == applied_value["entries"], "RDB did not persist the reviewed Redis value on scheduled restart")
    events = local.request("GET", route + "/run-history?limit=50")
    classifications = {item["classification"] for item in events["items"]}
    check({"scheduled_restart_stop", "scheduled_restart_started"} <= classifications, "Run history did not classify both scheduled lifecycle events")
    captures.update(InstanceSchedule=[schedule], ScheduleRunPage=[runs], RunHistoryPage=[events])
    PHASE03.task(local, route + "/stop", {"confirmed": True})
    disabled = local.request("PUT", endpoint + "/" + schedule["id"], {**schedule_config, "revision": schedule["revision"], "enabled": False})
    check(not disabled["enabled"] and disabled["nextRunAt"] is None, "Disabled schedule still has a due time")
    outcome("owner_monitor_schedule", process_fixture=True, process_metrics=last["residentBytes"] > 0,
            database_metrics=last["redisMemoryBytes"] > 0, unstated_bridge_values_are_null=True,
            due_time_injected_in_private_fixture=True, scheduled_restart=True, new_session=True, rdb_readback=True,
            localhost_only=True, gui_required=False, disabled=True)
    return history, runs, route, before["sessionId"]


def run(args, base, captures):
    projects = prepare_projects(args.framework_sources, base)
    project = projects["trss"][0]
    data = base / "private owner"
    log = base / "owner.log"
    with owned(args.server, ["--data-dir", data, "--port", "0"], log) as owner:
        web = Client(ready(owner, log, timeout=30))
        web.request("POST", "auth/setup", {"token": (data / "bootstrap.secret").read_text().strip(),
                                           "password": secrets.token_urlsafe(32)})
        local = Local(data)
        git_id = git_runtime(web, local, data, args.runtime_cache)
        instance = PHASE03.task(local, "instances/import", {"name": "Phase 06 test", "projectPath": str(project),
                                                            "gitRuntimeId": git_id, "confirmed": True})["result"]["instanceId"]
        route = "instances/" + instance
        diagnostics_flow(local, web, data, route, project, captures)
        leveldb_flow(local, web, project, route, captures, args, base)
        sqlite_flow(local, web, data, project, instance, captures)
        history, runs, route, first_session = restart_and_monitor_flow(local, web, data, project, instance, captures, args.runtime_cache)
        local.request("POST", "owner/shutdown", {"confirmed": True})
        check(owner.wait(timeout=25) == 0, "Production owner did not shut down")
    log = base / "owner-reopened.log"
    with owned(args.server, ["--data-dir", data, "--port", "0"], log) as owner:
        ready(owner, log, timeout=90)
        local = Local(data)
        check(local.request("GET", history + "?limit=10") == runs, "Schedule run duplicated or was lost on owner restart")
        history_page = local.request("GET", route + "/resource-history")
        check(any(row["sessionId"] == first_session for row in history_page["items"]), "Persistent observation lost across owner restart")
        local.request("POST", "owner/shutdown", {"confirmed": True})
        check(owner.wait(timeout=25) == 0, "Reopened owner did not stop cleanly")
        with closing(sqlite3.connect(data / "state/manager.sqlite")) as connection:
            schema_version = connection.execute("PRAGMA user_version").fetchone()[0]
        outcome("owner_reopen", retained_history=True, schedule_receipt_unchanged=True, manager_schema=schema_version)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ("framework-sources", "runtime-cache", "level-project", "node", "server", "capture"):
        parser.add_argument("--" + option, type=Path, required=True)
    args = parser.parse_args()
    check(os.name == "nt", "This native acceptance uses Windows IPC and Win32 lock semantics")
    for option in ("framework_sources", "runtime_cache", "level_project", "node", "server"):
        setattr(args, option, getattr(args, option).resolve(strict=True))
    check(args.capture.suffix == ".json" and args.capture.parent.resolve(strict=True) == ROOT / "docs/evidence/phase-06"
          and not args.capture.exists(), "Capture must be a new Phase 06 evidence JSON file")
    parent = Path(tempfile.gettempdir()).resolve(strict=True)
    base = Path(tempfile.mkdtemp(prefix="月见 p06-", dir=parent)).resolve(strict=True)
    identity = base.stat()
    captures = {}
    try:
        run(args, base, captures)
    finally:
        for attempt in range(30):
            check(base.parent == parent and base.name.startswith("月见 p06-") and base.resolve(strict=True) == base
                  and not base.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT
                  and os.path.samestat(base.stat(), identity), "Test root identity changed")
            try:
                shutil.rmtree(base)
                outcome("cleanup", only_private_test_tree_removed=not base.exists(), retries=attempt)
                break
            except PermissionError:
                if attempt == 29:
                    raise
                time.sleep(0.2)
    with args.capture.open("x", encoding="utf8") as output:
        json.dump(captures, output, ensure_ascii=False, indent=2)
        output.write("\n")
    outcome("capture", actual_responses=sum(map(len, captures.values())), authentication_material_added=False)


if __name__ == "__main__":
    main()
