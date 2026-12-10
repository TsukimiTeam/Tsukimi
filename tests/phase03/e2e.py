"""Native IPC lifecycle acceptance with real source imports and explicit no-account process fixtures."""

import argparse
import contextlib
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import socket
import sqlite3
import stat
import struct
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("runtime_acceptance", ROOT / "tests/phase02/e2e.py")
PREVIOUS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PREVIOUS)
check, outcome, owned, ready, Client = [getattr(PREVIOUS, name) for name in ("check", "outcome", "owned", "ready", "Client")]


class Local:
    def __init__(self, root):
        self.root = root

    def request(self, method, route, body=None, status=200, key=None):
        discovery = json.loads((self.root / "discovery.json").read_text("utf8"))
        request = {"method": method, "path": "/api/v1/" + route}
        if body is not None:
            request["body"] = body
        if method != "GET":
            request["idempotencyKey"] = key or secrets.token_hex(16)
        payload = json.dumps({"version": 1, "token": discovery["token"], "request": request}).encode()
        deadline = time.monotonic() + 3
        while True:
            try:
                pipe = open(discovery["endpoint"], "r+b", buffering=0)
                break
            except OSError as error:
                if error.errno != 22 and getattr(error, "winerror", None) != 231 or time.monotonic() >= deadline:
                    raise
                time.sleep(0.025)
        with pipe as stream:
            stream.write(struct.pack(">I", len(payload)) + payload)
            header = stream.read(4)
            check(len(header) == 4, "Local response header was truncated")
            remaining = struct.unpack(">I", header)[0]
            check(0 < remaining <= 1048576, "Local response exceeded frame bound")
            result = bytearray()
            while len(result) < remaining:
                chunk = stream.read(remaining - len(result))
                check(chunk, "Local response was truncated")
                result.extend(chunk)
        reply = json.loads(result)
        check(reply["status"] == status, f"{method} {route}: {reply['status']} instead of {status}; code={reply['body'].get('code')}")
        return reply["body"]


def task(client, route, body):
    accepted = client.request("POST", route, body, status=202, key=secrets.token_hex(16))
    return PREVIOUS.success(client, accepted["taskId"])[0]


def wait_for(test, timeout=20):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        result = test()
        if result:
            return result
        time.sleep(0.06)
    raise TimeoutError("Observable native lifecycle result did not arrive")


def logs(client, instance):
    text = ""
    cursor = 0
    while True:
        page = client.request("GET", f"instances/{instance}/logs?after={cursor}&limit=64")
        text += "".join(item["text"] for item in page["items"])
        cursor = page["cursor"]
        if not page["hasMore"]:
            return text, cursor


def input_line(client, instance, text):
    state = client.request("GET", f"instances/{instance}/process")
    receipt = client.request("POST", f"instances/{instance}/terminal/input", {"sessionId": state["sessionId"], "input": text + "\r\n", "confirmed": True})
    check(receipt["deliveryState"] == "queued", "Terminal input was not durably queued")
    return receipt


def copy_source(source, destination):
    for current, directories, files in os.walk(source, followlinks=False):
        directories[:] = [directory for directory in directories if directory not in ("node_modules", "data", "logs", "temp")]
        for name in [*directories, *files]:
            path = Path(current) / name
            check(not path.is_symlink() and not path.lstat().st_file_attributes & 0x400, "Source fixture contains a reparse point")
    shutil.copytree(source, destination, ignore=shutil.ignore_patterns("node_modules", "data", "logs", "temp"))
    shutil.copyfile(ROOT / "tests/phase03/process-fixture.cjs", destination / "phase03-process-fixture.cjs")


def install_runtimes(web, root, cache):
    catalog = web.request("GET", "runtimes/catalog")["items"]
    selected = sorted((item for item in catalog if item["provider"] in ("node", "git", "pnpm", "redis_windows")), key=lambda item: (item["provider"] != "node", item["provider"]))
    inbox = root / "inbox"
    inbox.mkdir(exist_ok=True)
    installed = {}
    for manifest in selected:
        archive = PREVIOUS.find_archive(cache, manifest)
        name = manifest["integrity"]["sha256"] + ".archive"
        shutil.copyfile(archive, inbox / name)
        result = task(web, "runtimes/import", {"manifestId": manifest["id"], "fileName": name, "confirmed": True})
        installed[manifest["provider"]] = result["result"]["runtimeIds"][0]
        outcome("actual_runtime", provider=manifest["provider"], version=manifest["version"])
    return installed


def run(args, base):
    root = base / "私有 后台"
    projects = {}
    if not args.sources_only:
        for provider in ("trss", "miao"):
            project = base / f"真实 {provider} 中文 项目"
            copy_source(args.projects / provider, project)
            package = json.loads((project / "package.json").read_text("utf8"))
            check(package["name"] == provider + "-yunzai", "The imported source is not the real selected framework")
            projects[provider] = project
    with owned(args.server, ["--data-dir", root, "--port", "0"], base / "server.log") as owner:
        web = Client(ready(owner, base / "server.log", timeout=60))
        credential = secrets.token_urlsafe(26)
        web.request("POST", "auth/setup", {"token": (root / "bootstrap.secret").read_text().strip(), "password": credential})
        runtime_ids = install_runtimes(web, root, args.cache)
        local = Local(root)
        captures = {}
        if args.install_sources:
            for provider in ("trss", "miao"):
                destination = base / f"API checkout {provider} 月见"
                request = {"name": f"API {provider}", "framework": provider, "projectPath": str(destination),
                           "gitRuntimeId": runtime_ids["git"], "nodeRuntimeId": runtime_ids["node"], "pnpmRuntimeId": runtime_ids["pnpm"],
                           "bridgeRequested": False, "confirmed": True}
                if args.prepare_dependencies:
                    request["prepareDependencies"] = True
                expects_addon = args.prepare_native_addons and provider == "miao"
                if expects_addon:
                    denied = local.request("POST", "instances/plan", {**request, "prepareDependencies": False, "prepareNativeAddons": True}, status=422)
                    check(denied["code"] == "NATIVE_ADDON_UNSUPPORTED", "Native addon opt-in bypassed dependency preconditions")
                    request["prepareNativeAddons"] = True
                if args.install_bridge:
                    denied = local.request("POST", "instances/plan", {**request, "installBridge": True}, status=400)
                    check(denied["code"] == "VALIDATION_ERROR", "Bridge installation bypassed explicit Bridge consent")
                    request.update(bridgeRequested=True, installBridge=True)
                plan = task(local, "instances/plan", request)["result"]
                details = plan["review"]["details"]
                accepted = local.request("POST", "instances/install", {"planId": plan["planId"], "confirmed": True}, status=202)
                install_task, _ = PREVIOUS.terminal(local, accepted["taskId"], timeout=300)
                check(install_task["state"] == "succeeded", f"{provider} checkout task did not succeed: {install_task['error']}")
                installed = install_task["result"]
                status = "installed_scripts_disabled" if args.prepare_dependencies else "not_installed"
                check(installed["complete"] is False and installed["dependenciesStatus"] == status,
                      "An incomplete install must report its observed dependency phase")
                check(installed["startStatus"] == "requires_review", "Checkout or pnpm completion is not framework health")
                if args.prepare_dependencies:
                    lock = destination / "pnpm-lock.yaml"
                    check(details["dependenciesSupported"] and details["dependencyLockSha256"] == PREVIOUS.digest(lock),
                          "Installed lock does not match its reviewed digest")
                    check(installed["checkpoint"]["phase"] == "dependencies_present_scripts_disabled"
                          and installed["checkpoint"]["scriptsExecuted"] is False and (destination / "node_modules").is_dir(),
                          "The dependency checkpoint does not match the actual tree")
                if expects_addon:
                    pin = plan["review"]["nativeAddon"]
                    binary = destination / "node_modules/.pnpm/sqlite3@6.0.1/node_modules/sqlite3/build/Release/node_sqlite3.node"
                    native = installed["nativeAddon"]
                    check(native["artifact"] == pin and pin["package"] == "sqlite3@6.0.1", "The addon receipt differs from the reviewed artifact")
                    check(binary.stat().st_size == pin["binaryBytes"] and PREVIOUS.digest(binary) == pin["binarySha256"], "Published binary differs from the reviewed SHA-256")
                    check(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", native["sqliteVersion"]), "SQLite query did not report its actual version")
                    outcome("api_sqlite_native_addon", **native, lifecycle_scripts=False, framework_ready=False)
                else:
                    check("nativeAddon" not in installed, "Legacy or unsupported install unexpectedly prepared a native addon")
                if args.install_bridge:
                    pin = plan["review"]["bridgeArtifact"]
                    bridge = local.request("GET", f"instances/{installed['instanceId']}/bridge")
                    config = bridge["configuration"]
                    check(config == installed["bridgeConfiguration"] and config["enabled"] and config["version"] == pin["version"], "Reviewed Bridge configuration not persisted")
                    check(config["artifactSha256"] == pin["sha256"] and not config["advancedMonitoring"], "Bridge hash/monitoring does not match the reviewed plan")
                    check(bridge["listenerAvailable"] and bridge["runtime"] is None, "Bridge setup unexpectedly claimed runtime readiness")
                    outcome("api_bridge_installed", provider=provider, version=config["version"], sha256=config["artifactSha256"], connected=False, advanced_monitoring=False)
                else:
                    check("bridgeConfiguration" not in installed, "Install enabled Bridge without explicit review")
                check(installed["inspection"]["git"]["commit"] == plan["review"]["details"]["framework"]["commit"], "Checkout did not match reviewed commit")
                if provider == "miao":
                    check("miao-plugin" in installed["inspection"]["plugins"], "Miao companion plugin was omitted")
                task(local, f"instances/{installed['instanceId']}/forget", {"confirmed": True})
                outcome("api_source_checkout", provider=provider, reviewed_commit=installed["inspection"]["git"]["commit"],
                        required_plugins=installed["checkpoint"]["pluginCommits"], complete=False, dependencies=status)
            if args.sources_only:
                local.request("POST", "owner/shutdown", {"confirmed": True})
                check(owner.wait(timeout=20) == 0, "Source-only owner shutdown failed")
                return
        instances = {}
        for provider, project in projects.items():
            before = PREVIOUS.digest(project / "app.js")
            imported = task(local, "instances/import", {"name": f"月见 {provider}", "projectPath": str(project), "gitRuntimeId": runtime_ids["git"], "confirmed": True})["result"]
            instance = imported["instanceId"]
            instances[provider] = instance
            check(PREVIOUS.digest(project / "app.js") == before, "Read-only import changed framework core")
            outcome("actual_source_import", provider=provider, inspection=imported["inspection"], source_unchanged=True)
            duplicate = local.request("POST", "instances/import", {"name": "重复", "projectPath": str(project).upper(), "gitRuntimeId": runtime_ids["git"], "confirmed": True}, status=202)
            rejected, _ = PREVIOUS.terminal(local, duplicate["taskId"])
            check(rejected["state"] == "failed" and rejected["error"]["code"] == "INSTANCE_EXISTS", "Case alias was registered twice")
            local.request("PUT", f"instances/{instance}/bindings", {"bindings": [{"provider": name, "runtimeId": runtime} for name, runtime in runtime_ids.items()]})
            config = local.request("GET", f"instances/{instance}/configuration")
            config["entrypoint"] = "phase03-process-fixture.cjs"
            config["environment"] = {"TEST_INSTANCE": provider}
            config["database"]["mode"] = "managed"
            config["logs"] = {"maxBytes": 65536, "maxRows": 1000}
            config["restart"]["stopTimeoutMs"] = 2000
            local.request("PUT", f"instances/{instance}/configuration", {"configuration": config, "confirmed": True})
            web.request("GET", f"instances/{instance}/configuration", status=403)
            web.request("POST", f"instances/{instance}/start", {"confirmed": True}, status=403, key="web-execution-denied")
            for relative in ("../escape", "config/config/redis.yaml", ".git/config", "data/dump.rdb"):
                local.request("POST", f"instances/{instance}/files/read", {"path": relative, "confirmed": True}, status=400 if relative.startswith("..") else 403)
        starts = {provider: task(local, f"instances/{instance}/start", {"confirmed": True})["result"] for provider, instance in instances.items()}
        ports = [starts[provider]["databasePort"] for provider in instances]
        check(len(set(ports)) == 2, "Two managed databases share a port")
        outcome("independent_owned_sessions", states=starts, database_ports_isolated=True, fixture_not_actual_framework=True)
        for provider, instance in instances.items():
            local.request("POST", f"instances/{instance}/start", {"confirmed": True}, status=409)
            captures["terminalInput"] = input_line(local, instance, "中文输入")
            wait_for(lambda: "input:中文输入:" + provider in logs(local, instance)[0])
            input_line(local, instance, "save")
            wait_for(lambda: "database-save:+OK" in logs(local, instance)[0])
            state = local.request("GET", f"instances/{instance}/process")
            captures["terminalResize"] = local.request("POST", f"instances/{instance}/terminal/resize", {"sessionId": state["sessionId"], "columns": 90, "rows": 25, "confirmed": True})
            metrics = local.request("GET", f"instances/{instance}/metrics")
            check(metrics["residentBytes"] > 0 and metrics["uptimeMs"] > 0 and metrics["processes"], "Metrics were not sampled from a real process")
            outcome("actual_terminal_and_metrics", provider=provider, metrics=metrics)
            captures["metrics"] = metrics
        trss = instances["trss"]
        terminal_route = f"instances/{trss}/terminal/input"
        terminal_body = {"sessionId": starts["trss"]["sessionId"], "input": "receipt-once\r\n", "confirmed": True}
        with contextlib.closing(sqlite3.connect(root / "state/manager.sqlite")) as database:
            database.execute("CREATE TRIGGER fixture_terminal_audit_failure BEFORE INSERT ON events WHEN NEW.event_type='instance.terminalInput' BEGIN SELECT RAISE(ABORT,'injected terminal audit failure'); END;")
            database.commit()
        local.request("POST", terminal_route, {**terminal_body, "input": "must-not-send\r\n"}, key="audit-before-send", status=500)
        with contextlib.closing(sqlite3.connect(root / "state/manager.sqlite")) as database:
            database.execute("DROP TRIGGER fixture_terminal_audit_failure")
            database.execute("CREATE TRIGGER fixture_terminal_receipt_failure BEFORE UPDATE ON idempotency WHEN OLD.key='receipt-uncertain' BEGIN SELECT RAISE(ABORT,'injected terminal receipt failure'); END;")
            database.commit()
        uncertain = local.request("POST", terminal_route, terminal_body, key="receipt-uncertain")
        check(uncertain["deliveryState"] == "unknown", "Failed delivery receipt was reported as confirmed")
        wait_for(lambda: "input:receipt-once:trss" in logs(local, trss)[0])
        with contextlib.closing(sqlite3.connect(root / "state/manager.sqlite")) as database:
            database.execute("DROP TRIGGER fixture_terminal_receipt_failure")
            database.commit()
        check(local.request("POST", terminal_route, terminal_body, key="receipt-uncertain") == uncertain, "Uncertain input was replayed")
        input_line(local, trss, "delivery-barrier")
        wait_for(lambda: "input:delivery-barrier:trss" in logs(local, trss)[0])
        terminal_text = logs(local, trss)[0]
        check(terminal_text.count("input:receipt-once:trss") == 1 and "must-not-send" not in terminal_text, "Terminal fault injection duplicated or prematurely sent input")
        outcome("terminal_transaction_faults", failed_audit_not_sent=True, uncertain_receipt_retained=True, actual_input_count=1)
        if args.desktop:
            subprocess.run([sys.executable, "-B", "-X", "utf8", ROOT / "apps/desktop/tests/instance-smoke.py",
                            "--desktop", args.desktop, "--data-dir", root, "--test-root", base,
                            "--owner-executable", args.server,
                            *[argument for instance in instances.values() for argument in ("--instance-id", instance)]],
                           check=True, timeout=120)
        before, cursor = logs(local, trss)
        pid = starts["trss"]["process"]["pid"]
        del local
        time.sleep(0.6)
        local = Local(root)
        resumed = local.request("GET", f"instances/{trss}/logs?after={cursor}&limit=64")
        check(resumed["items"] and local.request("GET", f"instances/{trss}/process")["process"]["pid"] == pid, "Client disconnect stopped its instance or lost logs")
        outcome("client_reconnect", live_process_continued=True, new_log_chunks=len(resumed["items"]), gui_checked_separately=bool(args.desktop))
        restarted = task(local, f"instances/{trss}/restart", {"confirmed": True})["result"]
        check(restarted["process"]["creationToken"] != starts["trss"]["process"]["creationToken"], "Restart did not create a new owned process")
        input_line(local, trss, "load")
        wait_for(lambda: "database-load:trss" in logs(local, trss)[0])
        check(local.request("GET", f"instances/{instances['miao']}/process")["process"] == starts["miao"]["process"], "Restart interfered with the other instance")
        outcome("restart_and_rdb", new_session=restarted["sessionId"], persisted_chinese_value=True, second_instance_unchanged=True)
        input_line(local, trss, "flood")
        time.sleep(1)
        rotated = local.request("GET", f"instances/{trss}/logs?after=0&limit=64")
        check(rotated["gap"], "Rotation did not report a replay gap")
        with contextlib.closing(sqlite3.connect(root / "state/manager.sqlite")) as database:
            retained = database.execute("SELECT COUNT(*),SUM(bytes) FROM instance_logs WHERE instance_id=?", (trss,)).fetchone()
            check(retained[0] <= 1000 and retained[1] <= 65536, "Persistent log retention exceeded the configured bound")
        outcome("bounded_logs", retained_rows=retained[0], retained_bytes=retained[1], gap=True)
        node_id = runtime_ids["node"]
        local.request("PUT", "runtime-bindings", {"bindings": []})
        for instance in instances.values():
            local.request("PUT", f"instances/{instance}/bindings", {"bindings": []})
        referenced = web.request("GET", f"runtimes/{node_id}")["references"]
        check(referenced == 2, "Runtime leases disappeared when explicit bindings changed")
        web.request("POST", f"runtimes/{node_id}/uninstall", {"confirmed": True}, key="leased-runtime-denied", status=409)
        outcome("runtime_leases", active_leases=referenced, runtime_removal_denied=True)
        for instance in instances.values():
            task(local, f"instances/{instance}/stop", {"confirmed": True})
        check(web.request("GET", f"runtimes/{node_id}")["references"] == 0, "Stopped sessions retained runtime leases")
        fixture_path = "phase03-process-fixture.cjs"
        current = local.request("POST", f"instances/{trss}/files/read", {"path": fixture_path, "confirmed": True})
        update = current["content"] + "\n"
        edited = local.request("POST", f"instances/{trss}/files/write", {"path": fixture_path, "expectedSha256": current["sha256"], "content": update, "confirmed": True})
        captures["fileRead"], captures["fileWrite"] = current, edited
        captures["fileList"] = local.request("POST", f"instances/{trss}/files/list", {"path": ".", "confirmed": True})
        check(edited["sha256"] == hashlib.sha256(update.encode()).hexdigest(), "Edited file digest does not describe actual bytes")
        local.request("POST", f"instances/{trss}/files/write", {"path": fixture_path, "expectedSha256": current["sha256"], "content": current["content"], "confirmed": True}, status=409)
        config = local.request("GET", f"instances/{trss}/configuration")
        config["arguments"] = ["crash"]
        config["database"]["mode"] = "disabled"
        config["restart"].update(enabled=True, maxAttempts=2, baseDelayMs=100, maxDelayMs=200)
        local.request("PUT", f"instances/{trss}/configuration", {"configuration": config, "confirmed": True})
        local.request("PUT", f"instances/{trss}/bindings", {"bindings": [{"provider": "node", "runtimeId": node_id}]})
        task(local, f"instances/{trss}/start", {"confirmed": True})
        protected = wait_for(lambda: (state if (state := local.request("GET", f"instances/{trss}/process"))["reason"] == "crash_loop" else None))
        check(protected["state"] == "failed" and protected["desiredState"] == "stopped", "Crash loop kept restarting")
        outcome("crash_loop", max_automatic_restarts=2, final_state=protected)
        captures["task"] = task(local, f"instances/{trss}/stop", {"confirmed": True})
        task(local, f"instances/{trss}/forget", {"confirmed": True})
        check(projects["trss"].is_dir() and (projects["trss"] / "app.js").exists(), "Forgetting an instance removed project data")
        check((root / "databases" / trss / "data/dump.rdb").exists(), "Forgetting removed database data")
        outcome("forget", files_removed=False, private_database_preserved=True)
        miao = instances["miao"]
        local.request("PUT", f"instances/{miao}/bindings", {"bindings": [{"provider": name, "runtimeId": runtime} for name, runtime in runtime_ids.items()]})
        with contextlib.closing(socket.socket()) as conflict:
            conflict.bind(("127.0.0.1", 0))
            conflict.listen()
            config = local.request("GET", f"instances/{miao}/configuration")
            config["database"]["port"] = conflict.getsockname()[1]
            local.request("PUT", f"instances/{miao}/configuration", {"configuration": config, "confirmed": True})
            request = local.request("POST", f"instances/{miao}/start", {"confirmed": True}, status=202)
            failed, _ = PREVIOUS.terminal(local, request["taskId"])
            check(failed["state"] == "failed" and failed["error"]["code"] == "DATABASE_PORT_UNAVAILABLE", "Existing listener did not block managed database startup")
            check(conflict.fileno() >= 0, "External listener was closed")
        config = local.request("GET", f"instances/{miao}/configuration")
        config["database"]["port"] = 0
        local.request("PUT", f"instances/{miao}/configuration", {"configuration": config, "confirmed": True})
        request = local.request("POST", f"instances/{miao}/start", {"confirmed": True}, status=202)
        local.request("POST", f"tasks/{request['taskId']}/cancel", {})
        PREVIOUS.terminal(local, request["taskId"])
        wait_for(lambda: local.request("GET", f"instances/{miao}/process")["state"] == "stopped")
        wait_for(lambda: not any(item["state"] in ("pending", "running", "cancel_requested") for item in local.request("GET", "tasks?limit=100")["items"]))
        outcome("conflict_and_start_cancellation", external_listener_preserved=True, cancelled_start_stopped=True)
        if args.sdk_script:
            capture = {
                **captures,
                "configuration": local.request("GET", f"instances/{instances['miao']}/configuration"),
                "process": local.request("GET", f"instances/{instances['miao']}/process"),
                "logs": local.request("GET", f"instances/{instances['miao']}/logs?after=0&limit=64"),
                "capabilities": local.request("GET", "capabilities"),
            }
            evidence = base / "sdk-responses.json"
            evidence.write_text(json.dumps(capture), "utf8")
            subprocess.run([args.node, args.sdk_script, evidence], check=True, timeout=30)
            viewer = Client(web.port)
            viewer.request("POST", "auth/login", {"password": credential, "readOnly": True})
            subprocess.run([args.node, ROOT / "tests/phase03/sdk-http-live.mjs"], check=True, timeout=40,
                           env=dict(os.environ, TSUKIMI_TEST_ORIGIN=web.origin, TSUKIMI_TEST_COOKIE=web.cookie,
                                    TSUKIMI_TEST_CSRF=web.csrf, TSUKIMI_TEST_INSTANCE_TASK_ID=captures["task"]["id"],
                                    TSUKIMI_TEST_INSTANCE_ID=miao, TSUKIMI_TEST_VIEWER_COOKIE=viewer.cookie,
                                    TSUKIMI_TEST_VIEWER_CSRF=viewer.csrf))
        crash_session = task(local, f"instances/{miao}/start", {"confirmed": True})["result"]
        input_line(local, miao, "load")
        wait_for(lambda: "database-load:miao" in logs(local, miao)[0])
        owner.kill()
        owner.wait(timeout=5)
    with owned(args.server, ["--data-dir", root, "--port", "0"], base / "server-reopen.log") as owner:
        ready(owner, base / "server-reopen.log", timeout=60)
        local = Local(root)
        miao = instances["miao"]
        recovered = local.request("GET", f"instances/{miao}/process")
        check(recovered["state"] == "unknown" and recovered["reason"] == "owner_interrupted", "Owner crash was mislabeled as a normal stop")
        check(logs(local, miao)[0], "Logs did not persist across owner replacement")
        new_session = task(local, f"instances/{miao}/start", {"confirmed": True})["result"]
        check(new_session["process"] != crash_session["process"], "Owner recovery reused a stale process identity")
        input_line(local, miao, "save")
        wait_for(lambda: "database-save:+OK" in logs(local, miao)[0])
        local.request("POST", "owner/shutdown", {"confirmed": True})
        check(owner.wait(timeout=20) == 0, "Graceful owner shutdown failed")
        check(not (root / "discovery.json").exists(), "Orderly owner shutdown retained discovery credentials")
        with contextlib.closing(sqlite3.connect(root / "state/manager.sqlite")) as database:
            state = database.execute("SELECT observed_state FROM instances WHERE id=?", (miao,)).fetchone()[0]
            reason = database.execute("SELECT reason FROM instance_processes WHERE instance_id=? ORDER BY generation DESC LIMIT 1", (miao,)).fetchone()[0]
            check(state == "stopped" and reason == "owner_stopped", f"Graceful stop did not confirm database shutdown: {reason}")
            check(database.execute("SELECT COUNT(*) FROM runtime_leases").fetchone()[0] == 0, "Owner shutdown retained active leases")
        outcome("persistent_owner_reopen", no_duplicate_process=True, logs_persisted=True, crash_reason="owner_interrupted", orderly_shutdown_reason=reason)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--projects", type=Path)
    parser.add_argument("--temp-parent", type=Path)
    parser.add_argument("--server", type=Path, default=ROOT / "target/debug/tsukimi-server.exe")
    parser.add_argument("--sdk-script", type=Path)
    parser.add_argument("--node", default="node")
    parser.add_argument("--install-sources", action="store_true")
    parser.add_argument("--prepare-dependencies", action="store_true")
    parser.add_argument("--prepare-native-addons", action="store_true")
    parser.add_argument("--install-bridge", action="store_true")
    parser.add_argument("--sources-only", action="store_true")
    parser.add_argument("--desktop", type=Path)
    args = parser.parse_args()
    if args.sources_only and not args.install_sources:
        parser.error("--sources-only requires --install-sources")
    if args.prepare_dependencies and not args.install_sources:
        parser.error("--prepare-dependencies requires --install-sources")
    if args.prepare_native_addons and not args.prepare_dependencies:
        parser.error("--prepare-native-addons requires --prepare-dependencies")
    if args.install_bridge and not args.prepare_dependencies:
        parser.error("--install-bridge requires --prepare-dependencies")
    if args.projects is None and not args.sources_only:
        parser.error("--projects is required unless --sources-only is selected")
    for field in ("cache", "projects", "server"):
        path = getattr(args, field)
        if path is not None:
            setattr(args, field, path.resolve(strict=True))
    if args.desktop:
        args.desktop = args.desktop.resolve(strict=True)
    parent = (args.temp_parent or Path(tempfile.gettempdir())).resolve(strict=True)
    base = Path(tempfile.mkdtemp(prefix="月见 phase03 ", dir=parent)).resolve(strict=True)

    def clear_private_readonly(function, filename, error):
        candidate = Path(filename)
        check(base in candidate.resolve(strict=True).parents, "Cleanup file escaped the private test tree")
        check(not candidate.is_symlink() and not candidate.lstat().st_file_attributes & 0x400, "Cleanup refuses reparse points")
        if not isinstance(error, PermissionError) or not candidate.is_file():
            raise error
        candidate.chmod(stat.S_IREAD | stat.S_IWRITE)
        function(filename)

    try:
        run(args, base)
    finally:
        for attempt in range(40):
            check(base.parent == parent and base.name.startswith("月见 phase03 ") and not base.is_symlink(), "Unexpected cleanup target")
            check(base.resolve(strict=True) == base, "Test root identity changed before cleanup")
            try:
                shutil.rmtree(base, onexc=clear_private_readonly)
                outcome("cleanup", only_private_test_tree_removed=True, retries=attempt)
                break
            except PermissionError:
                if attempt == 39:
                    raise
                time.sleep(0.3)


if __name__ == "__main__":
    main()
