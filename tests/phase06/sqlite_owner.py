"""Verify scoped SQLite WAL backup and restore through the production Windows pipe."""

import argparse
from contextlib import closing
import json
import os
from pathlib import Path
import secrets
import shutil
import sqlite3
import sys
import tempfile


sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "phase05"))
from profile_owner import Client, Local, PHASE03, ROOT, SECRET_FIELD, check, digest, git_runtime, outcome, owned, ready


SOURCE = "data/db/事件.data"
TARGET = "data/db/恢复副本.sqlite"
APPROVAL = {"confirmedSensitive": True}
CONFIRMED = {**APPROVAL, "confirmed": True}


def run(args, base):
    data = base / "私有管理器"
    binary = base / args.server.name
    shutil.copyfile(args.server, binary)
    options = ["--data-dir", data, "--port", "0"]
    log = base / "first-owner.log"
    with owned(binary, options, log) as owner:
        web = Client(ready(owner, log, timeout=60))
        web.request("POST", "auth/setup", {"token": (data / "bootstrap.secret").read_text("utf8").strip(),
                                           SECRET_FIELD: secrets.token_urlsafe(26)})
        local = Local(data)
        git = git_runtime(web, local, data, args.runtime_cache)
        project = data / "instances" / "SQLite 数据运维"
        (project / "data/db").mkdir(parents=True)
        reviewed = args.framework_sources / "trss"
        pins = json.loads((ROOT / "packages/manager-bridge/framework-pins.json").read_text("utf8"))["trss"]
        check(digest(reviewed / "app.js") == pins["files"]["app.js"], "Unexpected source fixture hash")
        for name in ("app.js", "package.json"):
            source = reviewed / name
            check(source.resolve(strict=True) == source and not source.lstat().st_file_attributes & 0x400,
                  "Fixture input is not a regular source file")
            shutil.copyfile(source, project / name)
        imported = PHASE03.task(local, "instances/import", {"name": project.name, "projectPath": str(project),
                                                          "gitRuntimeId": git, "confirmed": True})["result"]
        check(imported["inspection"]["provider"] == "trss", "Pinned source was not registered")
        route = f"instances/{imported['instanceId']}"
        database = route + "/database/sqlite/"
        backups = route + "/backups/sqlite/"
        path = project / SOURCE
        with closing(sqlite3.connect(path, isolation_level=None)) as writer:
            check(writer.execute("PRAGMA journal_mode=WAL").fetchone() == ("wal",), "WAL unavailable")
            writer.execute("PRAGMA wal_autocheckpoint=0")
            writer.execute("CREATE TABLE events(label TEXT, counter INTEGER, payload BLOB)")
            writer.execute("CREATE INDEX labels ON events(label)")
            writer.execute("PRAGMA wal_checkpoint(TRUNCATE)")
            main_hash = digest(path)
            writer.execute("INSERT INTO events(rowid,label,counter,payload) VALUES(702,?,?,?)",
                           ("=隔离测试", 9007199254740993, bytes([0, 255, 3])))
            wal = path.with_name(path.name + "-wal")
            wal_hash = digest(wal)
            outside = base / "unrelated.sqlite"
            shutil.copyfile(path, outside)
            alias = project / "data/db/linked.sqlite"
            os.link(outside, alias)
            outside_hash = digest(outside)
            scan = local.request("POST", database + "scan", APPROVAL)
            check([item["path"] for item in scan["items"]] == [SOURCE], "Scan did not exclude the hardlink")
            web.request("POST", database + "scan", APPROVAL, status=403, key=secrets.token_hex(16))
            local.request("POST", database + "schema", {**APPROVAL, "path": "data/db/linked.sqlite"}, status=403)
            schema = local.request("POST", database + "schema", {**APPROVAL, "path": SOURCE})
            check(schema["tables"][0]["indexes"][0]["columns"] == ["label"], "Index metadata did not round trip")
            query = {**APPROVAL, "path": SOURCE, "table": "events", "offset": 0, "limit": 1}
            rows = local.request("POST", database + "query", query)["rows"]
            check([cell["value"] for cell in rows[0]] == ["=隔离测试", "9007199254740993", "00ff03"], "WAL values lost data")
            csv = local.request("POST", database + "export", {**query, "format": "csv"})
            check("\"'=隔离测试\"" in csv["content"] and "blob:hex:00ff03" in csv["content"], "CSV lost encoding or neutralization")
            writer.execute("BEGIN IMMEDIATE")
            writer.execute("INSERT INTO events(rowid,label) VALUES(902,'not committed')")
            backup = PHASE03.task(local, backups + "create", {**CONFIRMED, "path": SOURCE})["result"]
            writer.execute("ROLLBACK")
            check(digest(path) == main_hash and digest(wal) == wal_hash and digest(outside) == outside_hash,
                  "Backup or read changed the source database, WAL or unrelated database")
        target = {**APPROVAL, "backupId": backup["backupId"], "targetPath": TARGET}
        old = local.request("POST", backups + "preview", target)
        local.request("POST", "owner/shutdown", {"confirmed": True})
        check(owner.wait(timeout=25) == 0, "First owner did not exit cleanly")
    log = base / "second-owner.log"
    with owned(binary, options, log) as owner:
        ready(owner, log, timeout=60)
        local = Local(data)
        check(local.request("POST", backups + "list", APPROVAL)["items"] == [backup], "Backup receipt was not durable")
        preview = local.request("POST", backups + "preview", target)
        check(old["revision"] != preview["revision"] and preview["conflict"] == "none", "Restore review did not bind owner generation")
        older_review = local.request("POST", backups + "restore", {**target, **CONFIRMED, "revision": old["revision"]}, status=202)
        stale_task, _ = PHASE03.PREVIOUS.terminal(local, older_review["taskId"], timeout=20)
        check(stale_task["error"]["code"] == "SQLITE_RESTORE_REVIEW_REQUIRED" and not (project / TARGET).exists(),
              "Retired owner generation published an unreviewed restore")
        restore = PHASE03.task(local, backups + "restore", {**target, **CONFIRMED, "revision": preview["revision"]})["result"]
        snapshot = data / "backups/instance-sqlite" / imported["instanceId"] / backup["backupId"] / "snapshot.sqlite"
        check(digest(project / TARGET) == digest(snapshot) == restore["sha256"] == backup["sha256"], "Restored bytes differ from the manifest")
        with closing(sqlite3.connect((project / TARGET).as_uri() + "?mode=ro&immutable=1", uri=True)) as restored:
            check(restored.execute("SELECT rowid,counter,payload FROM events").fetchall() == [(702, 9007199254740993, b"\x00\xff\x03")],
                  "Independent SQLite reader did not recover the committed rows exactly")
        local.request("POST", "owner/shutdown", {"confirmed": True})
        check(owner.wait(timeout=25) == 0, "Reopened owner did not exit cleanly")
    outcome("native_sqlite_owner", server_sha256=digest(binary), sqlite_reader=sqlite3.sqlite_version,
            offline_mingit=True, native_ipc=True, web_denied=True, actual_wal=True, hardlink_refused=True,
            managed_project_root=True, source_unchanged=True, backup_reopened=True, stale_review_refused=True,
            independent_sqlite_readback=True, committed_rows_only=True, owner_exit_codes=[0, 0])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", type=Path, default=ROOT / "target/debug/tsukimi-server.exe")
    parser.add_argument("--runtime-cache", type=Path, required=True)
    parser.add_argument("--framework-sources", type=Path, required=True)
    args = parser.parse_args()
    check(os.name == "nt", "Use a native Windows host")
    parent = Path(tempfile.gettempdir()).resolve(strict=True)
    args.server = args.server.resolve(strict=True)
    check(args.server.is_file() and args.server.name == "tsukimi-server.exe", "Select a built production owner")
    for field, prefix in (("runtime_cache", "tsukimi-phase00-assets-"),
                          ("framework_sources", "tsukimi-phase00-recheck-frameworks-")):
        source = getattr(args, field).resolve(strict=True)
        check(source.parent == parent and source.name.startswith(prefix) and source.is_dir(), "Select an audited temporary fixture cache")
        setattr(args, field, source)
    base = Path(tempfile.mkdtemp(prefix="月见 phase06-sqlite-", dir=parent)).resolve(strict=True)
    identity = base.stat()
    try:
        run(args, base)
    finally:
        check(base.name.startswith("月见 phase06-sqlite-") and base.parent == parent and base.resolve(strict=True) == base
              and not base.lstat().st_file_attributes & 0x400 and os.path.samestat(identity, base.stat()),
              "Private fixture root identity changed")
        shutil.rmtree(base)
    outcome("cleanup", only_private_test_tree_removed=not base.exists())


if __name__ == "__main__":
    main()
