"""Native offline handoff between two Windows owners, with real SQLite and private Redis."""

import argparse
import contextlib
import json
import os
from pathlib import Path
import secrets
import shutil
import socket
import sqlite3
import subprocess
import tempfile

from framework_defaults import INSTANCE, ROOT, check, import_runtimes, isolated_owner, logs, outcome, task, wait_for
from instance_snapshot import configure, settled


def sqlite_rows(path):
    with contextlib.closing(sqlite3.connect(path)) as database:
        check(database.execute("PRAGMA quick_check").fetchone() == ("ok",), "SQLite quick_check failed")
        return [value for value, in database.execute("SELECT value FROM records ORDER BY rowid")]


def run(options, base):
    source_root, target_root = base / "原 所有者", base / "目标 所有者"
    suite = {"confirmed": True, "confirmedOffline": True, "confirmedSensitive": True}
    with isolated_owner(options.server, target_root, base / "target.log") as (target_owner, target), isolated_owner(
            options.server, source_root, base / "source.log") as (source_owner, source):
        source_host = source.request("GET", "migrations/target")
        target_host = target.request("GET", "migrations/target")
        check(source_host["hostId"] != target_host["hostId"] and target_host["formatVersion"] == 1, "Missing owner-specific target")
        if options.cli:
            descriptor = subprocess.check_output([options.cli, "migration", "--data-dir", target_root, "target"], encoding="utf8")
            check(json.loads(descriptor) == target_host, "CLI descriptor differs from production IPC")
        check(any(item["id"] == "backups.migration" and item["status"] == "available" for item in target.request("GET", "capabilities")["items"]), "Missing native capability")
        web = INSTANCE.Client(INSTANCE.ready(source_owner, base / "source.log"))
        web.request("POST", "auth/setup", {"token": (source_root / "bootstrap.secret").read_text().strip(), "password": secrets.token_urlsafe(28)})
        web.request("GET", "migrations/target", status=403)
        web.request("POST", "migrations/import", {}, key=secrets.token_hex(16), status=403)

        source_runtimes = import_runtimes(source, source_root, options.cache, ("node", "git", "redis_windows"))
        target_runtimes = import_runtimes(target, target_root, options.cache, ("node", "redis_windows"))
        check(source_runtimes["node"] != target_runtimes["node"], "Tests must not reuse runtime registrations")
        project = base / "原项目 中文"
        for folder in ("config", "plugins/插件", "data", "node_modules"):
            (project / folder).mkdir(parents=True)
        (project / "package.json").write_text('{"name":"trss-yunzai","version":"3.1.3"}', encoding="utf8")
        (project / "app.js").write_bytes((ROOT / "tests/phase03/process-fixture.cjs").read_bytes())
        plugin = Path("plugins/插件/user.bin")
        (project / plugin).write_bytes(bytes(range(256)))
        (project / "config/user.yml").write_bytes(b"# preserve CRLF\r\nmode: offline\r\n")
        (project / "node_modules/generated.node").write_bytes(b"discard derived dependency")
        sqlite = Path("data/users.sqlite")
        with contextlib.closing(sqlite3.connect(project / sqlite)) as database:
            database.execute("PRAGMA journal_mode=WAL")
            database.execute("CREATE TABLE records(value TEXT NOT NULL)")
            database.executemany("INSERT INTO records VALUES (?)", [("原实例",), ("已提交 WAL",)])
            database.commit()
            database.execute("PRAGMA wal_checkpoint(TRUNCATE)")

        original = task(source, "instances/import", {"name": "迁移源", "projectPath": str(project), "gitRuntimeId": source_runtimes["git"], "confirmed": True})["result"]["instanceId"]
        route = f"instances/{original}"
        configure(source, original, source_runtimes)
        with socket.socket() as spare:
            spare.bind(("127.0.0.1", 0))
            source_port = spare.getsockname()[1]
        config = source.request("GET", f"{route}/configuration")
        config["database"]["port"] = source_port
        config["environment"]["HOST_PATH"] = str(project)
        source.request("PUT", f"{route}/configuration", {"configuration": config, "confirmed": True})
        export = {**suite, "targetHostId": target_host["hostId"]}
        task(source, f"{route}/start", {"confirmed": True})
        running = source.request("GET", f"{route}/process")["sessionId"]
        check(source.request("POST", "owner/shutdown", {"confirmed": True, "onlyIfIdle": True}, status=409)["code"] == "OWNER_UPDATE_BUSY"
              and source.request("GET", f"{route}/process")["sessionId"] == running, "Idle-only update stopped or detached a running instance")
        source.request("POST", f"{route}/migration/export", export, status=409)
        INSTANCE.input_line(source, original, "save")
        wait_for(lambda: "database-save:+OK" in logs(source, original)[0])
        task(source, f"{route}/stop", {"confirmed": True})
        source.request("POST", f"{route}/schedules", {"action": "restart", "recurrence": {"kind": "interval", "intervalSeconds": 300}, "missedPolicy": "skip", "enabled": True, "confirmed": True}, status=201)
        native = project / "plugins/插件/outside-dependencies.node"
        native.write_bytes(b"test native payload")
        check(settled(source, f"{route}/migration/export", export, "failed")["error"]["code"] == "INSTANCE_MIGRATION_NATIVE_PAYLOAD", "Standalone native payload was accepted")
        native.unlink()
        snapshot = settled(source, f"{route}/backups/instance/create", suite, "succeeded")["result"]
        receipt = settled(source, f"{route}/migration/export", export, "succeeded")["result"]
        ticket = source.request("POST", f"{route}/migration/ticket", {"confirmedSensitive": True})
        check(ticket["sha256"] == receipt["sha256"] and receipt["redisVersion"] == "8.12.1" and "handoffCode" not in receipt, "The private handoff and public task receipt were not separated")
        check(not source.request("GET", f"{route}/schedules")["items"][0]["enabled"], "A source schedule remained enabled")
        assert_fenced(source, route)
        source.request("POST", f"{route}/backups/instance/restore", {"backupId": snapshot["backupId"], "sha256": snapshot["sha256"], "name": "duplicate", "confirmed": True, "confirmedSensitive": True}, status=409)
        archive = source_root / "backups/migrations/out" / ticket["migrationId"]
        package = target_root / "backups/migrations/in" / ticket["migrationId"]
        shutil.copytree(archive, package)
        manifest = json.loads((package / "manifest.json").read_bytes())
        check(manifest["handoffSha256"] != ticket["handoffCode"] and str(project) not in json.dumps(manifest, ensure_ascii=False)
              and not (package / "project/node_modules").exists(), "Transfer copied local binding, authorization or generated modules")
        request = {field: ticket[field] for field in ("migrationId", "sha256", "handoffCode")}
        request.update(confirmed=True, confirmedSensitive=True, reviewOnly=True)
        shutil.copytree(archive, source_root / "backups/migrations/in" / ticket["migrationId"])
        check(settled(source, "migrations/import", request, "failed")["error"]["code"] == "INSTANCE_MIGRATION_WRONG_TARGET", "Another owner accepted the handoff")
        check(settled(target, "migrations/import", request | {"handoffCode": "00" * 16}, "failed")["error"]["code"] == "INSTANCE_MIGRATION_INTEGRITY", "Incorrect ticket was accepted")
        review = settled(target, "migrations/import", request, "succeeded")["result"]
        check(review["phase"] == "preview" and not target.request("GET", "instances")["items"], "Preview registered an instance")
        request["reviewOnly"] = False
        (package / "project" / plugin).write_bytes(b"?" * 256)
        failure = settled(target, "migrations/import", request, "failed")
        check(failure["error"]["code"] == "INSTANCE_MIGRATION_INTEGRITY" and not (target_root / "instances" / failure["id"]).exists(), "Altered file was published")
        (package / "project" / plugin).write_bytes(bytes(range(256)))
        imported = settled(target, "migrations/import", request, "succeeded")["result"]
        instance = imported["instanceId"]
        dest = f"instances/{instance}"
        check(imported["phase"] == "held" and target.request("GET", f"{dest}/process")["state"] == "stopped", "Target started automatically")
        check(target.request("POST", f"{dest}/start", {"confirmed": True}, status=409)["code"] == "INSTANCE_MIGRATION_TARGET_HELD", "A held target started")
        check(not target.request("GET", f"{dest}/bindings")["bindings"], "Source runtime IDs were retained")
        target_config = target.request("GET", f"{dest}/configuration")
        check(target_config["database"]["port"] == 0 and not target_config["environment"], "Host-local settings were retained")
        activate = {"confirmed": True, "confirmedPathsAndDependencies": True, "sha256": receipt["sha256"]}
        check(target.request("POST", f"{dest}/migration/activate", activate, status=422)["code"] == "RUNTIME_BINDING_REQUIRED", "Unbound target passed review")
        target.request("PUT", f"{dest}/bindings", {"bindings": [{"provider": name, "runtimeId": ident} for name, ident in target_runtimes.items()]})
        check(target.request("POST", f"{dest}/migration/activate", activate)["startAllowed"], "Target review failed")
        check(settled(target, "migrations/import", request, "failed")["error"]["code"] == "INSTANCE_MIGRATION_ALREADY_IMPORTED", "Replay registered a duplicate")
        restored = Path(target.request("GET", dest)["projectPath"])
        check(restored != project and (restored / plugin).read_bytes() == (project / plugin).read_bytes()
              and (restored / "config/user.yml").read_bytes() == (project / "config/user.yml").read_bytes()
              and not (restored / "node_modules").exists(), "Restored project differs or reused dependencies")
        check(sqlite_rows(restored / sqlite) == sqlite_rows(project / sqlite) == ["原实例", "已提交 WAL"], "SQLite contents were not retained")

        with socket.socket() as occupied:
            occupied.bind(("127.0.0.1", source_port))
            occupied.listen()
            task(target, f"{dest}/start", {"confirmed": True})
            INSTANCE.input_line(target, instance, "load")
            wait_for(lambda: "database-load:snapshot-saved" in logs(target, instance)[0])
            process = target.request("GET", f"{dest}/process")
            check(process["databasePort"] != source_port and target_runtimes["node"] in process["runtimeIds"], "Target did not resolve its own local port or runtime")
            check((target_root / "databases" / instance / "credential").read_bytes() != (source_root / "databases" / original / "credential").read_bytes(), "Private Redis credential was copied")
            task(target, f"{dest}/stop", {"confirmed": True})
        assert_fenced(source, route)
        source.request("POST", "owner/shutdown", {"confirmed": True})
        check(source_owner.wait(timeout=45) == 0 and target_owner.poll() is None, "Independent owners did not survive source shutdown")
        with isolated_owner(options.server, source_root, base / "reopened.log") as (_, reopened):
            assert_fenced(reopened, route)
            check(reopened.request("POST", f"{route}/migration/ticket", {"confirmedSensitive": True}) == ticket, "Committed ticket did not survive source restart")
        check((project / plugin).is_file() and (source_root / "databases" / original / "data/dump.rdb").is_file(), "The original data was removed")
        outcome("r3_offline_handoff", isolation="two owners, one Windows x64 host", sqlite_rows=2,
                redis_readback=True, local_runtime_rebound=True, ports_reselected=True, source_fence_persistent=True,
                ticket_replay_refused=True, altered_package_refused=True, wrong_owner_refused=True, source_preserved=True)


def assert_fenced(client, route):
    for action in ("start", "restart", "forget"):
        check(client.request("POST", f"{route}/{action}", {"confirmed": True}, status=409)["code"] == "INSTANCE_MIGRATION_SOURCE_FENCED", f"Source action {action} was not fenced")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("server", "cache", "temp-parent", "cli"):
        parser.add_argument(f"--{name}", type=Path, required=name != "cli")
    args = parser.parse_args()
    for name in ("server", "cache", "temp_parent", "cli"):
        if getattr(args, name):
            setattr(args, name, getattr(args, name).resolve(strict=True))
    with tempfile.TemporaryDirectory(prefix="月见 r3 migration ", dir=args.temp_parent) as directory:
        base = Path(directory)
        check(base.is_absolute() and base.resolve(strict=True) == base and base.parent == args.temp_parent, "Invalid test directory")
        run(args, base)
