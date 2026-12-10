"""Production IPC deployment, pin rejection and no-Bridge lifecycle on Windows.

Starts an explicit process fixture inside copies of real pinned sources. The
separate framework smoke exercises the actual upstream bot/loader.
"""

import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import secrets
import shutil
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("phase03", ROOT / "tests/phase03/e2e.py")
PHASE03 = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PHASE03)
check, outcome, owned, ready, Client, Local, task = [getattr(PHASE03, name) for name in
    ("check", "outcome", "owned", "ready", "Client", "Local", "task")]


def configure(client, route, revision, action, status=200, key=None, **options):
    return client.request("PUT", route, {"revision": revision, "action": action, "confirmed": True, **options},
                          status=status, key=key or secrets.token_hex(16))


def run(args, base):
    project = base / "框架 源码"
    PHASE03.copy_source(args.projects / "trss", project)
    pinned = json.loads((ROOT / "packages/manager-bridge/framework-pins.json").read_text("utf8"))["trss"]["files"]
    for filename, digest in pinned.items():
        check(PHASE03.PREVIOUS.digest(project / filename) == digest, "Source fixture differs from reviewed upstream pin")
    root = base / "私有 Daemon"
    captures = {}
    with owned(args.server, ["--data-dir", root, "--port", "0"], base / "server.log") as owner:
        web = Client(ready(owner, base / "server.log"))
        credential = secrets.token_urlsafe(26)
        web.request("POST", "auth/setup", {"token": (root / "bootstrap.secret").read_text().strip(), "password": credential})
        runtime_ids = PHASE03.install_runtimes(web, root, args.cache)
        local = Local(root)
        imported = task(local, "instances/import", {"name": "Phase 04 deployment fixture", "projectPath": str(project),
            "gitRuntimeId": runtime_ids["git"], "confirmed": True})["result"]
        instance = imported["instanceId"]
        route = f"instances/{instance}/bridge"
        identity = json.loads((root / "discovery.json").read_text("utf8"))
        captures["initial"] = local.request("GET", route)
        check(captures["initial"]["configuration"]["artifactSha256"] is None and captures["initial"]["runtime"] is None,
              "Bridge was installed or connected without consent")
        web.request("GET", route, status=403)
        web.request("GET", route + "/history", status=403)
        check(configure(web, route, 0, "install", status=403)["code"] == "LOCAL_AUTHORIZATION_REQUIRED", "Web can modify Bridge")
        configured = configure(local, route, 0, "install", key="bridge-install", advancedMonitoring=False)
        check(configured == configure(local, route, 0, "install", key="bridge-install", advancedMonitoring=False), "Install replay was not stable")
        captures["installed"] = configured
        check(configured["enabled"] and not configured["advancedMonitoring"] and configured["version"] == "0.1.0", "Bridge pin was not enabled")
        check(configure(local, route, 0, "disable", status=409)["code"] == "REVISION_CONFLICT", "Stale revision wrote Bridge configuration")
        check(configure(local, route, 1, "rollback", status=409)["code"] == "BRIDGE_ROLLBACK_UNAVAILABLE", "Uninstalled historical bundle was advertised for rollback")
        artifact = root / "bridge/artifacts" / (configured["artifactSha256"] + ".mjs")
        check(PHASE03.PREVIOUS.digest(artifact) == configured["artifactSha256"], "Installed Bridge artifact digest differs")
        check(not (project / "plugins/tsukimi-manager-bridge").exists(), "Bridge wrote to the framework plugin directory")
        outcome("production_bridge_install", pinned=True, unchanged_project=True, replay=True, web_denied=True, rollback_unavailable=True)

        local.request("PUT", f"instances/{instance}/bindings", {"bindings": [{"provider": name, "runtimeId": version}
            for name, version in runtime_ids.items()]})
        config = local.request("GET", f"instances/{instance}/configuration")
        config["entrypoint"] = "phase03-process-fixture.cjs"
        config["environment"] = {"TEST_INSTANCE": "trss"}
        config["database"]["mode"] = "managed"
        config["restart"]["stopTimeoutMs"] = 2000
        local.request("PUT", f"instances/{instance}/configuration", {"configuration": config, "confirmed": True})
        result = task(local, f"instances/{instance}/start", {"confirmed": True})["result"]
        PHASE03.input_line(local, instance, "save")
        PHASE03.wait_for(lambda: "database-save:+OK" in PHASE03.logs(local, instance)[0])
        active = local.request("GET", route)
        check(active["runtime"]["sessionId"] == result["sessionId"], "Bridge did not reserve the owned session")
        check(not active["runtime"]["fresh"] and active["runtime"]["snapshot"] is None, "Fixture without upstream loader claimed actual online state")
        captures["connecting"] = active
        disabled = configure(local, route, 1, "revoke")
        check(not disabled["enabled"] and local.request("GET", route)["runtime"]["state"] == "revoked", "Revocation did not immediately invalidate the token")
        check(local.request("GET", f"instances/{instance}/process")["sessionId"] == result["sessionId"], "Revoking Bridge changed the base process")
        task(local, f"instances/{instance}/stop", {"confirmed": True})
        configure(local, route, 2, "enable")

        loader = project / "lib/plugins/loader.js"
        original = loader.read_bytes()
        loader.write_bytes(original + b"\n")
        second = task(local, f"instances/{instance}/start", {"confirmed": True})["result"]
        check(second["sessionId"] != result["sessionId"], "New process reused a session")
        check(local.request("GET", route)["lastErrorCode"] == "BRIDGE_FRAMEWORK_UNSUPPORTED", "Changed framework core was not downgraded")
        PHASE03.input_line(local, instance, "load")
        PHASE03.wait_for(lambda: "database-load:trss" in PHASE03.logs(local, instance)[0])
        task(local, f"instances/{instance}/stop", {"confirmed": True})
        loader.write_bytes(original)
        captures["uninstalled"] = configure(local, route, 3, "uninstall")
        check(captures["uninstalled"]["artifactSha256"] is None and artifact.exists(), "Uninstall changed shared cache or left an active pin")
        for filename, digest in pinned.items():
            check(PHASE03.PREVIOUS.digest(project / filename) == digest, "Source file changed by Bridge lifecycle")
        captures["history"] = PHASE03.wait_for(lambda: (page if (page := local.request("GET", route + "/history?limit=100"))["items"] else None))
        check(any(item["kind"] == "revoked" for item in captures["history"]["items"]), "Revocation was not recorded")
        outcome("production_bridge_lifecycle", process_fixture=True, reserved_session=True, preloader_no_fake_readiness=True,
                immediate_revoke=True, base_database_and_logs=True, changed_pin_fallback=True, uninstall_detached=True)
        local.request("POST", "owner/shutdown", {"confirmed": True})
        check(owner.wait(timeout=20) == 0, "Graceful owner shutdown failed")
        receipt = json.loads((root / "owner.shutdown.result.json").read_text("utf8"))
        check(receipt["status"] == "succeeded" and receipt["ownerGeneration"] == identity["ownerGeneration"], "Shutdown receipt is not for the original owner")

    with owned(args.server, ["--data-dir", root, "--port", "0"], base / "reopen.log") as owner:
        ready(owner, base / "reopen.log", timeout=60)
        local = Local(root)
        check(local.request("GET", route)["configuration"] == captures["uninstalled"], "Bridge settings did not survive restart")
        check(local.request("GET", route)["runtime"] is None, "Owner restart restored an obsolete Bridge credential")
        check(local.request("GET", route + "/history")["items"] == captures["history"]["items"], "Persisted Bridge history changed on restart")
        local.request("POST", "owner/shutdown", {"confirmed": True})
        check(owner.wait(timeout=20) == 0, "Reopened owner did not shut down")
        outcome("bridge_reopen", history_persisted=True, no_credential_restored=True)
    if args.node:
        capture = base / "bridge-api.json"
        capture.write_text(json.dumps(captures), encoding="utf8")
        subprocess.run([args.node, ROOT / "tests/phase04/sdk-live.mjs", capture], check=True, timeout=40)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--projects", type=Path, required=True)
    parser.add_argument("--server", type=Path, default=ROOT / "target/debug/tsukimi-server.exe")
    parser.add_argument("--node", type=Path)
    args = parser.parse_args()
    for field in ("cache", "projects", "server"):
        setattr(args, field, getattr(args, field).resolve(strict=True))
    parent = Path(tempfile.gettempdir()).resolve(strict=True)
    base = Path(tempfile.mkdtemp(prefix="月见 phase04 API ", dir=parent)).resolve(strict=True)
    try:
        run(args, base)
    finally:
        for attempt in range(30):
            check(base.parent == parent and base.name.startswith("月见 phase04 API ") and not base.is_symlink(), "Unexpected cleanup target")
            check(base.resolve(strict=True) == base, "Private test tree identity changed")
            try:
                shutil.rmtree(base)
                outcome("cleanup", only_private_test_tree_removed=True, retries=attempt)
                break
            except PermissionError:
                if attempt == 29:
                    raise
                time.sleep(0.25)


if __name__ == "__main__":
    main()
