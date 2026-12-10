"""Exercise stopped-instance snapshots through production IPC and private Redis; no account or framework startup claim."""

import argparse
import contextlib
from pathlib import Path
import os
import secrets
import sqlite3
import tempfile

from framework_defaults import INSTANCE, ROOT, check, import_runtimes, isolated_owner, logs, outcome, task, wait_for


def settled(local, route, body, state):
    accepted = local.request("POST", route, body, status=202)
    result, _ = INSTANCE.PREVIOUS.terminal(local, accepted["taskId"], timeout=90)
    check(result["state"] == state, f"Unexpected snapshot task state: {result['state']} / {result['error']}")
    return result


def configure(local, instance, runtimes):
    route = f"instances/{instance}"
    local.request("PUT", f"{route}/bindings", {"bindings": [{"provider": name, "runtimeId": value} for name, value in runtimes.items()]})
    config = local.request("GET", f"{route}/configuration")
    config["database"]["mode"] = "managed"
    config["entrypoint"] = "app.js"
    config["environment"] = {"TEST_INSTANCE": "snapshot-saved"}
    local.request("PUT", f"{route}/configuration", {"configuration": config, "confirmed": True})


def run(args, base):
    owner_root = base / "私有 后台"
    with isolated_owner(args.server, owner_root, base / "owner.log") as (owner, local):
        runtimes = import_runtimes(local, owner_root, args.cache, ("node", "git", "redis_windows"))
        project = base / "原项目 中文"
        project.mkdir()
        (project / "package.json").write_text('{"name":"trss-yunzai","version":"3.1.3"}', "utf8")
        (project / "app.js").write_bytes((ROOT / "tests/phase03/process-fixture.cjs").read_bytes())
        for relative in ("config/config", "plugins/retained/data", "data/db", "node_modules"):
            (project / relative).mkdir(parents=True)
        config_path = "config/config/中文.yaml"
        plugin_data = "plugins/retained/data/value.bin"
        db_path = "data/db/records.sqlite"
        configuration = b"# preserve formatting\r\nsetting: true\r\n"
        (project / config_path).write_bytes(configuration)
        (project / plugin_data).write_bytes(bytes(range(256)))
        (project / "node_modules/derived.txt").write_text("not archived", "utf8")
        with contextlib.closing(sqlite3.connect(project / db_path)) as database:
            database.execute("CREATE TABLE state (value TEXT NOT NULL)")
            database.execute("INSERT INTO state VALUES (?)", ("保留数据",))
            database.commit()

        imported = task(local, "instances/import", {"name": "snapshot source", "projectPath": str(project),
                        "gitRuntimeId": runtimes["git"], "confirmed": True})["result"]
        instance = imported["instanceId"]
        prefix = f"instances/{instance}/backups/instance"
        capture = {"confirmed": True, "confirmedSensitive": True, "confirmedOffline": True}
        configure(local, instance, runtimes)
        rejection = local.request("POST", f"{prefix}/list", {"confirmedSensitive": False}, status=403)
        check(rejection["code"] == "INSTANCE_SNAPSHOT_SENSITIVE_CONFIRMATION_REQUIRED", "Unconfirmed sensitive access was not refused")
        web = INSTANCE.Client(INSTANCE.ready(owner, base / "owner.log"))
        web.request("POST", "auth/setup", {"token": (owner_root / "bootstrap.secret").read_text().strip(), "password": secrets.token_urlsafe(26)})
        web.request("POST", f"{prefix}/list", {"confirmedSensitive": True}, status=403, key=secrets.token_hex(16))
        task(local, f"instances/{instance}/start", {"confirmed": True})
        check(local.request("POST", f"{prefix}/create", capture, status=409)["code"] == "INSTANCE_ACTIVE", "Snapshot accepted an active instance")
        INSTANCE.input_line(local, instance, "save")
        wait_for(lambda: "database-save:+OK" in logs(local, instance)[0])
        task(local, f"instances/{instance}/stop", {"confirmed": True})

        with contextlib.closing(sqlite3.connect(project / db_path)) as database:
            check(database.execute("PRAGMA journal_mode=WAL").fetchone() == ("wal",), "WAL did not enable")
            database.execute("INSERT INTO state VALUES (?)", ("提交的 WAL 数据",))
            database.commit()
            wal_rejection = settled(local, f"{prefix}/create", capture, "failed")
            check(wal_rejection["error"]["code"] == "INSTANCE_SNAPSHOT_SQLITE_SIDECAR", "Snapshot accepted an active WAL")

        link = project / "hardlink.bin"
        os.link(project / plugin_data, link)
        link_rejection = settled(local, f"{prefix}/create", capture, "failed")
        check(link_rejection["error"]["code"] == "UNSAFE_PATH", "Snapshot accepted a multiply linked file")
        link.unlink()

        receipt = settled(local, f"{prefix}/create", capture, "succeeded")["result"]
        check(receipt["redisIncluded"] and receipt["entries"] >= 7, "Snapshot omitted the project tree or private RDB")
        check(local.request("POST", f"{prefix}/list", {"confirmedSensitive": True})["items"] == [receipt], "Committed receipt did not roundtrip")
        archive = owner_root / "backups/instances" / receipt["backupId"]
        check(INSTANCE.PREVIOUS.digest(archive / "manifest.json") == receipt["sha256"], "Manifest does not match the task receipt")
        check(not (archive / "project/node_modules").exists() and not (archive / "credential").exists(), "Snapshot copied generated dependencies or the private credential")

        restore = {"backupId": receipt["backupId"], "sha256": receipt["sha256"], "name": "恢复的实例",
                   "confirmed": True, "confirmedSensitive": True}
        archived = archive / "project" / plugin_data
        with archived.open("ab") as output:
            output.write(b"changed")
        failed = settled(local, f"{prefix}/restore", restore, "failed")
        check(failed["error"]["code"] == "INSTANCE_SNAPSHOT_INTEGRITY", "Restore accepted a changed file")
        check(not (owner_root / "instances" / failed["id"]).exists(), "Invalid snapshot left a published target")
        archived.write_bytes(bytes(range(256)))
        (project / config_path).write_bytes(b"after: capture\n")

        recovered = settled(local, f"{prefix}/restore", restore, "succeeded")["result"]
        restored_id = recovered["instanceId"]
        restored = Path(recovered["projectPath"])
        check(restored_id != instance and recovered["redisRestored"], "Restore overwrote the source or omitted Redis")
        check(local.request("GET", f"instances/{restored_id}/process")["state"] == "stopped", "Restore started the instance")
        check((project / config_path).read_bytes() == b"after: capture\n", "Restore touched the original")
        check((restored / config_path).read_bytes() == configuration and (restored / plugin_data).read_bytes() == bytes(range(256)), "Configuration or plugin data differs")
        with contextlib.closing(sqlite3.connect(restored / db_path)) as database:
            check(database.execute("PRAGMA quick_check").fetchone() == ("ok",), "Restored SQLite is inconsistent")
            check(database.execute("SELECT value FROM state ORDER BY rowid").fetchall() == [("保留数据",), ("提交的 WAL 数据",)], "Restored SQLite data differs")

        configure(local, restored_id, runtimes)
        task(local, f"instances/{restored_id}/start", {"confirmed": True})
        INSTANCE.input_line(local, restored_id, "load")
        wait_for(lambda: "database-load:snapshot-saved" in logs(local, restored_id)[0])
        check((owner_root / "databases" / instance / "credential").read_bytes() != (owner_root / "databases" / restored_id / "credential").read_bytes(), "Restore reused the database credential")
        task(local, f"instances/{restored_id}/stop", {"confirmed": True})
        local.request("POST", "owner/shutdown", {"confirmed": True})
        check(owner.wait(timeout=30) == 0, "Owner shutdown failed")
        outcome("stopped_instance_snapshot", entries=receipt["entries"], bytes=receipt["bytes"], sqlite_rows=2,
                sqlite_wal_refused=True, private_redis_value_readback=True, credential_rotated=True,
                original_preserved=True, tamper_refused=True, hardlink_refused=True, web_admin_refused=True,
                dependency_tree_excluded=True, owner_exit=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", type=Path, required=True)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--temp-parent", type=Path, required=True)
    options = parser.parse_args()
    options.server = options.server.resolve(strict=True)
    options.cache = options.cache.resolve(strict=True)
    parent = options.temp_parent.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="月见 snapshot ", dir=parent) as temporary:
        run(options, Path(temporary).resolve(strict=True))
    outcome("snapshot_test_cleanup", private_directory_removed=True)
