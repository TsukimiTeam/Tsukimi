"""Exercise production runtime APIs with real reviewed upstream archives."""

import argparse
import contextlib
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import secrets
import shutil
import sqlite3
import subprocess
import tempfile
import time


ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("phase01_acceptance", ROOT / "tests/phase01/e2e.py")
FOUNDATION = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(FOUNDATION)
check, outcome, owned, ready, Client = [getattr(FOUNDATION, name) for name in
                                       ("check", "outcome", "owned", "ready", "Client")]


def terminal(client, task_id, timeout=240):
    deadline = time.monotonic() + timeout
    stages = set()
    while time.monotonic() < deadline:
        task = client.request("GET", "tasks/" + task_id)
        stages.add(task["progress"].get("stage", "pending"))
        if task["state"] in ("succeeded", "failed", "cancelled", "interrupted"):
            return task, sorted(stages)
        time.sleep(0.08)
    raise TimeoutError(f"Task {task_id} did not terminate")


def submit(client, route, body):
    return client.request("POST", route, body, status=202, key=secrets.token_hex(16))["taskId"]


def success(client, task_id):
    task, stages = terminal(client, task_id)
    check(task["state"] == "succeeded", f"Task failed: {json.dumps(task['error'])}; progress={json.dumps(task['progress'])}; stages={stages}")
    return task, stages


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def find_archive(cache, manifest):
    for archive in cache.iterdir():
        if archive.is_file() and archive.stat().st_size == manifest["archiveBytes"]:
            if digest(archive) == manifest["integrity"]["sha256"]:
                return archive
    raise FileNotFoundError(f"No verified upstream archive for {manifest['id']}")


def cleanup_private_test_tree(base, temporary_parent):
    for attempt in range(30):
        check(base.parent == temporary_parent and base.name.startswith("月见 phase02 ") and not base.is_symlink(), "Unexpected cleanup target")
        check(base.resolve(strict=True) == base, "Test root changed before cleanup")
        try:
            shutil.rmtree(base)
            outcome("cleanup", private_test_tree_removed=not base.exists(), retries=attempt)
            return
        except PermissionError:
            if attempt == 29:
                raise
            time.sleep(0.3)


def execute(cache, base, server, sdk_script, node, puppeteer_modules):
    root = base / "月见 运行 环境"
    with owned(server, ["--data-dir", root, "--port", "0"], base / "server.log") as child:
        client = Client(ready(child, base / "server.log"))
        client.request("GET", "runtimes/catalog", status=401)
        credential = secrets.token_urlsafe(26)
        client.request("POST", "auth/setup", {"token": (root / "bootstrap.secret").read_text().strip(), "password": credential})
        viewer = Client(client.port)
        viewer.request("POST", "auth/login", {"password": credential, "readOnly": True})
        for route in ("runtimes/catalog", "runtimes/platform", "runtimes", "network/settings", "runtime-bindings"):
            viewer.request("GET", route, status=403)
        capabilities = client.request("GET", "capabilities")
        check(any(item["id"] == "runtime.install" and item["status"] == "available" for item in capabilities["items"]), "production install is gated as a probe")
        client.request("POST", "tasks/probe", {}, key="probe-disabled", status=403)
        client.request("POST", "runtimes/register", {"provider": "node", "ownership": "custom", "executablePath": str(server), "confirmed": True}, key="web-execution-denied", status=403)
        report = client.request("GET", "runtimes/platform")
        check(report["os"] == "windows" and report["writable"], "Unexpected platform report")
        outcome("platform", report=report)
        catalog = client.request("GET", "runtimes/catalog")["items"]
        catalog.sort(key=lambda item: {"node": 0, "git": 1, "pnpm": 2, "redis_windows": 3, "browser": 4}.get(item["provider"], 9))
        plan = client.request("POST", "runtimes/plan", {"manifestIds": [item["id"] for item in catalog]}, key="plan")
        check(plan["downloadBytes"] == sum(item["archiveBytes"] for item in catalog), "Invented plan byte count")
        outcome("install_plan", download_bytes=plan["downloadBytes"], expanded_bytes=plan["expandedBytes"], strategy=plan["installStrategy"])
        client.request("POST", "runtimes/install", {"manifestIds": [catalog[0]["id"]], "confirmed": False}, key="unconfirmed", status=400)
        inbox = root / "inbox"
        inbox.mkdir(exist_ok=True)
        runtime_ids = {}
        for manifest in catalog:
            original = find_archive(cache, manifest)
            imported = inbox / (manifest["integrity"]["sha256"] + ".archive")
            shutil.copyfile(original, imported)
            body = {"manifestId": manifest["id"], "fileName": imported.name, "confirmed": True}
            if manifest["provider"] == "node":
                with imported.open("r+b") as stream:
                    stream.seek(imported.stat().st_size // 2)
                    previous = stream.read(1)
                    stream.seek(-1, 1)
                    stream.write(bytes([previous[0] ^ 1]))
                rejected = submit(client, "runtimes/import", body)
                failed, _ = terminal(client, rejected)
                check(failed["state"] == "failed", "Corrupt archive was accepted")
                check(failed["error"]["code"] == "ARCHIVE_CHECKSUM_MISMATCH", f"Corrupt archive did not reach digest verification: {failed['error']}")
                check(not client.request("GET", "runtimes")["items"], "Failed installation registered a runtime")
                shutil.copyfile(original, imported)
                retry = submit(client, f"tasks/{rejected}/retry", {})
                installed, stages = success(client, retry)
                check(installed["attempt"] == 2, "Retry did not create a new attempt")
                outcome("checksum_rejection_and_retry", error=failed["error"], retry_attempt=2)
            else:
                installed, stages = success(client, submit(client, "runtimes/import", body))
            runtime_id = installed["result"]["runtimeIds"][0]
            runtime_ids[manifest["provider"]] = runtime_id
            runtime = client.request("GET", "runtimes/" + runtime_id)
            check(runtime["health"]["healthy"], "Provider health did not pass")
            check(runtime["provider"] == manifest["provider"], "Wrong registered provider")
            check(digest(original) == manifest["integrity"]["sha256"], "Source archive changed")
            health, _ = success(client, submit(client, f"runtimes/{runtime_id}/health", {"confirmed": True}))
            check(health["result"]["health"]["healthy"], "Independent runtime recheck failed")
            outcome("real_provider_installed", provider=manifest["provider"], version=runtime["version"], stages=stages, health=runtime["health"])
        node_id = runtime_ids["node"]
        repaired, _ = success(client, submit(client, f"runtimes/{node_id}/repair", {"confirmed": True}))
        replacement = repaired["result"]["runtimeId"]
        check(replacement != node_id and repaired["result"]["previousRetained"], "Repair overwrote the existing generation")
        check(client.request("GET", f"runtimes/{node_id}")["health"]["healthy"], "Repair damaged the old generation")
        exported, _ = success(client, submit(client, f"runtimes/{replacement}/export", {"confirmed": True}))
        artifact = exported["result"]
        check(digest(root / artifact["relativePath"]) == artifact["sha256"], "Offline export did not preserve verified archive bytes")
        with contextlib.closing(sqlite3.connect(root / "state/manager.sqlite")) as database:
            database.execute("CREATE TRIGGER phase02_removal_failure BEFORE INSERT ON events WHEN NEW.event_type='runtime.removed' BEGIN SELECT RAISE(ABORT,'Phase02 injected removal event failure'); END")
            database.commit()
        removal = submit(client, f"runtimes/{replacement}/uninstall", {"confirmed": True})
        failed_removal, _ = terminal(client, removal)
        check(failed_removal["state"] == "failed", "Removal transaction injection did not fail")
        check(client.request("GET", f"runtimes/{replacement}")["health"] is None, "Failed removal retained stale healthy state")
        with contextlib.closing(sqlite3.connect(root / "state/manager.sqlite")) as database:
            database.execute("DROP TRIGGER phase02_removal_failure")
            database.commit()
        success(client, submit(client, f"tasks/{removal}/retry", {}))
        client.request("GET", f"runtimes/{replacement}", status=404)
        outcome("repair_export_uninstall", new_generation=True, previous_retained=True, export_bytes=artifact["bytes"], export_sha256=artifact["sha256"], redistribution_allowed=artifact["redistributionAllowed"])
        browser_id = runtime_ids["browser"]
        interrupted = submit(client, f"runtimes/{browser_id}/repair", {"confirmed": True})
        deadline = time.monotonic() + 90
        while time.monotonic() < deadline:
            task = client.request("GET", f"tasks/{interrupted}")
            if task["progress"].get("stage") == "extract":
                break
            check(task["state"] not in ("failed", "succeeded", "cancelled", "interrupted"), "Repair terminated before extraction cancellation could be exercised")
            time.sleep(0.02)
        else:
            raise TimeoutError("Did not observe actual extraction")
        client.request("POST", f"tasks/{interrupted}/cancel", {}, key="cancel-extract")
        cancelled, _ = terminal(client, interrupted)
        check(cancelled["state"] == "cancelled", "Active extraction cancellation did not finish")
        check(len(client.request("GET", "runtimes")["items"]) == len(runtime_ids), "Cancelled extraction committed an unexpected generation")
        health, _ = success(client, submit(client, f"runtimes/{browser_id}/health", {"confirmed": True}))
        check(health["result"]["health"]["healthy"], "Cancellation damaged the existing browser")
        outcome("active_extract_cancel", state=cancelled["state"], previous_browser_healthy=True, no_extra_generation=True)
        project = base / "登记 项目"
        project.mkdir()
        instance = client.request("POST", "instances", {"name": "引用保护", "framework": "unstarted", "projectPath": str(project)}, status=201, key="instance")
        binding = {"bindings": [{"provider": "node", "runtimeId": node_id}]}
        client.request("PUT", "runtime-bindings", binding, key="global-binding")
        inherited = client.request("GET", f"instances/{instance['id']}/bindings")
        check(inherited["bindings"] == [] and inherited["effectiveBindings"] == binding["bindings"], "Global binding was not inherited")
        client.request("PUT", f"instances/{instance['id']}/bindings", binding, key="instance-binding")
        check(client.request("GET", f"runtimes/{node_id}")["references"] == 2, "Reference count did not persist")
        client.request("POST", f"runtimes/{node_id}/uninstall", {"confirmed": True}, key="protected-remove", status=409)
        client.request("POST", f"runtimes/{node_id}/repair", {"confirmed": True}, key="protected-repair", status=409)
        outcome("reference_protection", inherited=True, references=2, uninstall_status=409, repair_status=409, project_untouched=not any(project.iterdir()))
        settings = client.request("GET", "network/settings")
        settings["manager"]["proxy"] = {"mode": "direct", "endpoint": None}
        updated = client.request("PUT", "network/settings", settings, key="direct-network")
        check(updated["runtime"] == settings["runtime"], "Manager proxy mutated robot policy")
        bad = json.loads(json.dumps(updated))
        bad["manager"]["proxy"] = {"mode": "manual", "endpoint": {"url": "http://user:secret@127.0.0.1:7890", "credentialId": None}}
        client.request("PUT", "network/settings", bad, key="reject-userinfo", status=400)
        node_manifest = next(item for item in catalog if item["provider"] == "node")
        queued = submit(client, "runtimes/install", {"manifestIds": [node_manifest["id"]], "confirmed": True})
        client.request("POST", f"tasks/{queued}/cancel", {}, key="cancel-existing")
        cancelled, _ = terminal(client, queued)
        check(cancelled["state"] in ("cancelled", "succeeded"), "Cancellation failed to reach terminal state")
        check(client.request("GET", f"runtimes/{node_id}")["health"]["healthy"], "Cancellation damaged old runtime")
        outcome("cancel_preserves_environment", state=cancelled["state"], previous_runtime_healthy=True)
        outcome("production_api", inventory=len(client.request("GET", "runtimes")["items"]), dev_probe_disabled=True, viewer_denied=True)
        if sdk_script:
            subprocess.run([node, sdk_script.resolve(strict=True)], check=True, timeout=90,
                           env=dict(os.environ, TSUKIMI_TEST_ORIGIN=client.origin,
                                    TSUKIMI_TEST_COOKIE=client.cookie, TSUKIMI_TEST_CSRF=client.csrf))
        if puppeteer_modules:
            manifests = {item["provider"]: item for item in catalog}
            actual_node = client.request("GET", f"runtimes/{runtime_ids['node']}")
            actual_browser = client.request("GET", f"runtimes/{runtime_ids['browser']}")
            node_executable = root / actual_node["location"] / manifests["node"]["entrypoints"]["node"]
            browser_executable = root / actual_browser["location"] / manifests["browser"]["entrypoints"]["browser"]
            screenshot = base / "puppeteer-browser.png"
            subprocess.run([node_executable, ROOT / "tests/phase02/puppeteer.cjs", browser_executable,
                            puppeteer_modules.resolve(strict=True), screenshot], check=True, timeout=90,
                           env=dict(os.environ, PUPPETEER_EXECUTABLE_PATH=str(browser_executable),
                                    PUPPETEER_SKIP_DOWNLOAD="true"),
                           creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
            check(screenshot.is_file() and screenshot.stat().st_size > 1000, "Puppeteer screenshot absent")
            destination = ROOT / "docs/evidence/phase-02/puppeteer-browser.png"
            shutil.copyfile(screenshot, destination)
            browser_report = json.loads(screenshot.with_suffix(".json").read_text("utf-8"))
            check(browser_report["browserClosed"] and browser_report["driver"]["version"] == "26.0.0", "Puppeteer driver did not finish cleanly")
            check(browser_report["screenshot"]["sha256"] == digest(destination), "Puppeteer report and screenshot differ")
            destination.with_suffix(".json").write_text(json.dumps(browser_report, ensure_ascii=False, indent=2) + "\n", "utf-8")
            outcome("managed_puppeteer", node_version=actual_node["version"], browser_version=actual_browser["version"], screenshot_sha256=digest(destination))
    startup_started = time.monotonic()
    with owned(server, ["--data-dir", root, "--port", "0"], base / "server-restart.log") as child:
        reopened = Client(ready(child, base / "server-restart.log", timeout=60))
        startup_elapsed = round(time.monotonic() - startup_started, 3)
        reopened.request("POST", "auth/login", {"password": credential})
        check(reopened.request("GET", f"runtimes/{node_id}")["references"] == 2, "Runtime references lost after restart")
        check(reopened.request("GET", "network/settings")["manager"]["proxy"]["mode"] == "direct", "Network settings lost")
        outcome("restart", runtime_inventory=True, references=True, network_settings=True, startup_seconds=startup_elapsed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--server", type=Path, default=ROOT / "target/debug/tsukimi-server.exe")
    parser.add_argument("--sdk-script", type=Path)
    parser.add_argument("--node", default="node")
    parser.add_argument("--puppeteer-modules", type=Path)
    args = parser.parse_args()
    cache, server = args.cache.resolve(strict=True), args.server.resolve(strict=True)
    temporary_parent = Path(tempfile.gettempdir()).resolve(strict=True)
    base = Path(tempfile.mkdtemp(prefix="月见 phase02 ", dir=temporary_parent)).resolve(strict=True)
    try:
        execute(cache, base, server, args.sdk_script, args.node, args.puppeteer_modules)
    finally:
        cleanup_private_test_tree(base, temporary_parent)


if __name__ == "__main__":
    main()
