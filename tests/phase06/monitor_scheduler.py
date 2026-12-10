"""Exercise real Windows owner metrics, SQLite backup scheduling and process restart."""

import argparse
from contextlib import closing
import json
import os
from pathlib import Path
import secrets
import shutil
import sqlite3
import stat
import sys
import tempfile
import time


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests/phase05"))
from profile_owner import Client, Local, PHASE03, check, outcome, owned, prepare_projects, ready


def request_for(action, **extra):
    return {
        "action": action, "confirmed": True, "enabled": True, "missedPolicy": "run_once",
        "recurrence": {"kind": "interval", "intervalSeconds": 300}, **extra,
    }


def force_due(owner_data, schedule_ids, due):
    with closing(sqlite3.connect(owner_data / "state/manager.sqlite")) as connection, connection:
        for schedule_id in schedule_ids:
            changed = connection.execute("UPDATE schedules SET next_run_at=? WHERE id=? AND enabled=1", (due, schedule_id))
            check(changed.rowcount == 1, "Schedule fixture could not accelerate its own next window")


def schedule_runs(local, route, schedule):
    return local.request("GET", f"{route}/schedules/{schedule['id']}/runs")


def selected_run(local, route, schedule, timestamp):
    return next((item for item in schedule_runs(local, route, schedule)["items"]
                 if item["scheduledFor"] == timestamp), None)


def finished(local, task_id):
    task, _ = PHASE03.PREVIOUS.terminal(local, task_id, timeout=35)
    check(task["state"] == "succeeded", f"Scheduled task did not succeed: {task.get('error')}")
    return task["result"]


def verify_snapshot_task(local, owner_data, instance, source, run):
    result = finished(local, run["taskId"])
    check(result["backupId"] == run["taskId"] and result["consistency"] == "sqlite_online_backup", "Scheduled backup received no WAL receipt")
    directory = owner_data / "backups/instance-sqlite" / instance / result["backupId"]
    archives = tuple(path for path in directory.iterdir() if path.suffix in (".sqlite", ".sqlite3"))
    check(len(archives) == 1 and archives[0].stat().st_size == result["bytes"], "Scheduled backup did not publish a snapshot")
    with closing(sqlite3.connect(f"{archives[0].as_uri()}?mode=ro", uri=True)) as snapshot:
        check(snapshot.execute("PRAGMA integrity_check").fetchone() == ("ok",), "Scheduled snapshot failed integrity check")
        check(snapshot.execute("SELECT payload FROM messages ORDER BY id").fetchall() == [("持久化写入",)],
              "The snapshot missed the committed WAL row or exposed a pending row")
    check(source.execute("SELECT count(*) FROM messages").fetchone() == (2,), "The schedule changed source data")
    outcome("scheduled_sqlite_snapshot", real_wal_row=True, uncommitted_row_excluded=True, source_unchanged=True)
    return result


def run(args, base, captures):
    server = base / "monitor-owner.exe"
    shutil.copyfile(args.server, server)
    project = prepare_projects(args.framework_sources, base)["trss"][0]
    shutil.copyfile(ROOT / "tests/phase03/process-fixture.cjs", project / "phase06-process-fixture.cjs")
    relative = "data/db/计划验收.sqlite"
    source_path = project / relative
    source_path.parent.mkdir(parents=True)
    owner_data = base / "私有 owner"
    log = base / "owner.log"
    with owned(server, ["--data-dir", owner_data, "--port", "0"], log) as owner:
        web = Client(ready(owner, log, timeout=35))
        credential = secrets.token_urlsafe(32)
        web.request("POST", "auth/setup", {"token": (owner_data / "bootstrap.secret").read_text().strip(),
                                          "password": credential})
        local = Local(owner_data)
        runtimes = PHASE03.install_runtimes(web, owner_data, args.runtime_cache)
        instance = PHASE03.task(local, "instances/import", {"name": "资源调度原生夹具", "projectPath": str(project),
                                                             "gitRuntimeId": runtimes["git"], "confirmed": True})["result"]["instanceId"]
        route = f"instances/{instance}"
        local.request("PUT", route + "/bindings", {"bindings": [{"provider": name, "runtimeId": item} for name, item in runtimes.items()]})
        config = local.request("GET", route + "/configuration")
        config["entrypoint"] = "phase06-process-fixture.cjs"
        config["environment"] = {"TEST_INSTANCE": "phase06-schedule"}
        config["database"]["mode"] = "managed"
        config["restart"]["stopTimeoutMs"] = 2000
        local.request("PUT", route + "/configuration", {"configuration": config, "confirmed": True})
        for path in ("resource-history", "run-history", "schedules"):
            web.request("GET", route + "/" + path, status=403)
        check(local.request("GET", route + "/resource-history")["items"] == [], "An idle instance has invented metrics")
        if args.observe_bridge_expiry:
            bridge = local.request("PUT", route + "/bridge", {"revision": 0, "action": "install", "confirmed": True,
                                                              "advancedMonitoring": True})
            check(bridge["enabled"], "The production Bridge configuration did not reserve observation")
        started = PHASE03.task(local, route + "/start", {"confirmed": True})["result"]
        original_session = started["sessionId"]
        PHASE03.wait_for(lambda: "heartbeat:phase06-schedule" in PHASE03.logs(local, instance)[0])

        def sampled():
            history = local.request("GET", route + "/resource-history?resolution=raw&limit=100")
            series = history["items"]
            if args.observe_bridge_expiry and (not series or series[-1]["bridgeState"] != "stale"):
                return None
            return history if any(item["sessionId"] == original_session and item["cpuCores"] is not None for item in series) else None

        history = PHASE03.wait_for(sampled, timeout=75 if args.observe_bridge_expiry else 55)
        measured = history["items"][-1]
        check(measured["residentBytes"] > 0 and measured["processCount"] >= 1 and measured["processUptimeMs"] > 0
              and measured["cpuCores"] >= 0 and measured["projectAvailableBytes"] > 0, "Native metrics are absent")
        expected_bridge = "stale" if args.observe_bridge_expiry else "unavailable"
        check(measured["bridgeState"] == expected_bridge and all(measured[key] is None for key in ("node", "accounts", "plugins", "ready")),
              "Missing Bridge was represented as a live/offline measurement")
        if args.observe_bridge_expiry:
            bridge_status = local.request("GET", route + "/bridge")["runtime"]
            check(bridge_status["sessionId"] == original_session and bridge_status["state"] == "stale"
                  and bridge_status["reason"] == "handshake_not_observed" and not bridge_status["fresh"],
                  "Resource expiry is not backed by the actual Bridge listener state")
        check(measured["redisMemoryBytes"] > 0, "Running private Redis did not contribute actual memory metrics")
        captures["ResourceHistoryPage"] = [history]
        outcome("native_resource_history", samples=len(history["items"]), fixture_not_framework=True,
                live_job_rss=True, cpu_rate=True, verified_private_redis_memory=True, project_volume_space=True,
                no_bridge_nulls=True, bridge_handshake_expiry=args.observe_bridge_expiry)

        backup_request = request_for("sqlite_backup", confirmedSensitive=True, sqlitePath=relative)
        backup = local.request("POST", route + "/schedules", backup_request, status=201)
        restart_request = request_for("restart")
        restart = local.request("POST", route + "/schedules", restart_request, status=201, key="one-restart-schedule")
        check(local.request("POST", route + "/schedules", restart_request, status=201, key="one-restart-schedule") == restart,
              "Idempotent schedule request was queued twice")
        local.request("POST", route + "/schedules", request_for("check_updates"), status=422)
        with closing(sqlite3.connect(source_path)) as source:
            check(source.execute("PRAGMA journal_mode=WAL").fetchone() == ("wal",), "Writer did not activate SQLite WAL")
            source.execute("PRAGMA wal_autocheckpoint=0")
            source.execute("CREATE TABLE messages(id INTEGER PRIMARY KEY,payload TEXT)")
            check(source.execute("PRAGMA wal_checkpoint(TRUNCATE)").fetchone()[0] == 0, "Initial schema checkpoint failed")
            before_wal = source_path.read_bytes()
            source.execute("INSERT INTO messages VALUES (1,'持久化写入')")
            source.commit()
            source.execute("INSERT INTO messages VALUES (2,'尚未提交')")
            check(source_path.with_name(source_path.name + "-wal").stat().st_size > 0, "Fixture has no real WAL")
            check(source_path.read_bytes() == before_wal, "Committed sample row is not exclusive to the WAL")
            first = int(time.time() * 1000) - 100
            force_due(owner_data, (backup["id"], restart["id"]), first)
            backup_run = PHASE03.wait_for(lambda: selected_run(local, route, backup, first))
            busy = PHASE03.wait_for(lambda: selected_run(local, route, restart, first))
            check(busy["state"] == "skipped" and busy["skipReason"] == "instance_busy" and busy["taskId"] is None,
                  "Scheduled restart ran alongside scheduled backup")
            backup_receipt = verify_snapshot_task(local, owner_data, instance, source, backup_run)
            source.rollback()
        check(local.request("GET", route + "/process")["sessionId"] == original_session, "A skipped restart touched the owned process")

        second = int(time.time() * 1000)
        force_due(owner_data, (restart["id"],), second)
        restart_run = PHASE03.wait_for(lambda: selected_run(local, route, restart, second))
        resumed = finished(local, restart_run["taskId"])
        check(resumed["sessionId"] != original_session and resumed["process"]["pid"] > 0, "No replacement owned process was confirmed")
        force_due(owner_data, (restart["id"],), second)
        time.sleep(1.3)
        final_runs = schedule_runs(local, route, restart)
        check(len(final_runs["items"]) == 2 and final_runs["items"][-1]["state"] == "succeeded"
              and final_runs["items"][-1]["dispatchedAt"] is not None and resumed["sessionId"] == local.request("GET", route + "/process")["sessionId"],
              "The same schedule window produced another process or lacked a dispatch receipt")

        disabled = local.request("PUT", f"{route}/schedules/{restart['id']}", {**restart_request, "revision": restart["revision"], "enabled": False})
        check(disabled["nextRunAt"] is None and disabled["revision"] == restart["revision"] + 1, "Schedule disable not persisted")
        PHASE03.task(local, route + "/stop", {"confirmed": True})
        runs = local.request("GET", route + "/run-history")
        kinds = [item["classification"] for item in runs["items"]]
        check(kinds == ["started", "scheduled_restart_stop", "scheduled_restart_started", "manual_stop"],
              f"Lifecycle event classification differed: {kinds}")
        captures["RunHistoryPage"] = [runs]
        captures["InstanceSchedule"] = [backup, restart, disabled]
        captures["SchedulePage"] = [local.request("GET", route + "/schedules")]
        captures["ScheduleRunPage"] = [final_runs, schedule_runs(local, route, backup)]
        archives = local.request("POST", route + "/backups/sqlite/list", {"confirmedSensitive": True})
        archive_visible = backup_receipt in archives["items"]
        if archive_visible:
            preview = local.request("POST", route + "/backups/sqlite/preview", {
                "backupId": backup_receipt["backupId"], "targetPath": "data/db/计划恢复.sqlite", "confirmedSensitive": True,
            })
            check(preview["backupId"] == backup_receipt["backupId"], "Restore preview resolved a different archive")
        local.request("POST", "owner/shutdown", {"confirmed": True})
        check(owner.wait(timeout=30) == 0, "Owner did not shut down cleanly")
    with owned(server, ["--data-dir", owner_data, "--port", "0"], base / "reopened-owner.log") as reopened:
        ready(reopened, base / "reopened-owner.log", timeout=30)
        local = Local(owner_data)
        check(local.request("GET", route + "/run-history") == runs, "Reopening re-counted lifecycle events")
        check(schedule_runs(local, route, restart) == final_runs, "Reopening repeated a window or lost its receipt")
        check(local.request("GET", route + "/resource-history")["items"][0]["sessionId"] == original_session,
              "Reopening did not retain the original sample")
        local.request("POST", "owner/shutdown", {"confirmed": True})
        check(reopened.wait(timeout=30) == 0, "Reopened owner did not shut down cleanly")
    outcome("native_owner_scheduler", gui_used=False, real_restart=True, real_wal_backup=True, busy_skip=True,
            accelerated_test_windows=True, no_duplicate_dispatch=True, reopened_history_unchanged=True,
            scheduled_archive_visible=archive_visible)
    check(archive_visible, "Scheduled backup is missing from the public archive list")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ("server", "runtime-cache", "framework-sources", "capture"):
        parser.add_argument("--" + option, type=Path, required=True)
    parser.add_argument("--observe-bridge-expiry", action="store_true",
                        help="Enable the real optional listener and await missing-handshake expiry; the process fixture does not load a framework")
    args = parser.parse_args()
    check(os.name == "nt", "This acceptance requires Windows Job and named pipes")
    for field in ("server", "runtime_cache", "framework_sources"):
        setattr(args, field, getattr(args, field).resolve(strict=True))
    check(args.capture.suffix == ".json" and args.capture.parent.resolve(strict=True) == ROOT / "docs/evidence/phase-06"
          and not args.capture.exists(), "Capture must be a new Phase 06 evidence JSON file")
    parent = Path(tempfile.gettempdir()).resolve(strict=True)
    base = Path(tempfile.mkdtemp(prefix="月见 p06 monitor-", dir=parent)).resolve(strict=True)
    identity = base.stat()
    captures = {}

    def clear_private_readonly(function, filename, error):
        target = Path(filename)
        check(base in target.resolve(strict=True).parents and not target.lstat().st_file_attributes & 0x400,
              "Cleanup target escaped the isolated fixture")
        if not isinstance(error, PermissionError) or not target.is_file():
            raise error
        target.chmod(stat.S_IREAD | stat.S_IWRITE)
        function(filename)

    try:
        run(args, base, captures)
    finally:
        for attempt in range(30):
            check(base.resolve(strict=True) == base and base.parent == parent and base.name.startswith("月见 p06 monitor-")
                  and base.stat().st_dev == identity.st_dev and base.stat().st_ino == identity.st_ino,
                  "Refusing cleanup outside the verified fixture root")
            try:
                shutil.rmtree(base, onexc=clear_private_readonly)
                outcome("cleanup", only_private_test_tree_removed=True, retries=attempt)
                break
            except PermissionError:
                if attempt == 29:
                    raise
                time.sleep(0.25)
    with args.capture.open("x", encoding="utf8") as receipt:
        json.dump(captures, receipt, ensure_ascii=False, indent=2)
        receipt.write("\n")


if __name__ == "__main__":
    main()
