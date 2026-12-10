"""Real Phase 03 HTTP authorization checks against an isolated current-user owner."""

import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess


ROOT = Path(__file__).resolve().parents[3]


def load(name, relative):
    specification = importlib.util.spec_from_file_location(name, ROOT / relative)
    module = importlib.util.module_from_spec(specification)
    specification.loader.exec_module(module)
    return module


DESKTOP = load("desktop_smoke", "apps/desktop/tests/smoke.py")
BASE = load("base_acceptance", "tests/phase01/e2e.py")
NATIVE = load("instance_acceptance", "tests/phase03/e2e.py")


def run(args, base):
    if args.desktop:
        forbidden_root = base / "默认构建不得创建"
        rejected = subprocess.run(
            [args.desktop, "--test-hidden", "--data-dir", forbidden_root],
            stdin=subprocess.DEVNULL, capture_output=True, timeout=15,
            creationflags=subprocess.CREATE_NO_WINDOW,
        )
        BASE.check(rejected.returncode != 0 and not forbidden_root.exists(),
                   "Default desktop accepted its development-only hidden switch")
        BASE.outcome("default_desktop", hidden_probe_rejected=True, data_root_created=False,
                     exit_code=rejected.returncode)
    server = base / "tsukimi-server.exe"
    shutil.copyfile(args.server, server)
    with server.open("rb") as binary:
        BASE.outcome("server_binary", sha256=hashlib.file_digest(binary, "sha256").hexdigest())
    root = base / "真实 HTTP 后台"
    project = base / "未执行第三方代码的检查目录"
    project.mkdir()
    log = base / "server.log"
    with BASE.owned(server, ["--data-dir", root, "--port", "0"], log) as child:
        admin = BASE.Client(BASE.ready(child, log))
        credential = secrets.token_urlsafe(32)
        admin.request("POST", "auth/setup", {
            "token": (root / "bootstrap.secret").read_text("utf8").strip(),
            "password": credential,
        })
        viewer = BASE.Client(admin.port)
        viewer.request("POST", "auth/login", {"password": credential, "readOnly": True})
        local = NATIVE.Local(root)
        discovered = json.loads((root / "discovery.json").read_text("utf8"))
        BASE.check(local.request("GET", "owner/state") == {"stopping": False}, "Unexpected owner state")
        accepted = local.request("POST", "instances/inspect", {
            "projectPath": str(project), "gitRuntimeId": "f" * 32, "confirmed": True,
        }, status=202)
        task_id = accepted["taskId"]
        failed = NATIVE.wait_for(lambda: (result if (result := local.request("GET", "tasks/" + task_id))["state"] == "failed" else None))
        BASE.check(failed["kind"] == "instance.inspect" and failed["error"],
                   "The real unavailable-runtime check did not report a task failure")
        BASE.outcome("real_local_task", state=failed["state"], kind=failed["kind"],
                     source="empty owned directory, no installed runtime", third_party_execution=False)
        environment = os.environ.copy()
        environment.update({
            "TSUKIMI_TEST_ORIGIN": admin.origin,
            "TSUKIMI_TEST_COOKIE": admin.cookie,
            "TSUKIMI_TEST_CSRF": admin.csrf,
            "TSUKIMI_TEST_VIEWER_COOKIE": viewer.cookie,
            "TSUKIMI_TEST_VIEWER_CSRF": viewer.csrf,
            "TSUKIMI_TEST_INSTANCE_TASK_ID": task_id,
        })
        sdk = subprocess.run([args.node, ROOT / "tests/phase03/sdk-http-live.mjs"], cwd=ROOT,
                             env=environment, capture_output=True, text=True, encoding="utf8",
                             timeout=60, creationflags=subprocess.CREATE_NO_WINDOW)
        print(sdk.stdout, end="", flush=True)
        if sdk.returncode != 0:
            print(sdk.stderr, end="", flush=True)
        sdk.check_returncode()
        local_page = local.request("GET", "events?after=0&limit=100")
        BASE.check(any(item["taskId"] == task_id for item in local_page["items"]),
                   "Local task emitted no actual durable events")
        for role, client in (("admin", admin), ("viewer", viewer)):
            page = client.request("GET", "events?after=0&limit=1")
            BASE.check(not page["items"] and page["cursor"] > 0,
                       "Filtered page failed to advance its raw event cursor")
            with client.stream(0) as reader:
                marker = base / (role + " 仅元数据目录")
                marker.mkdir()
                visible = admin.request("POST", "instances", {
                    "name": "仅元数据 WS 验收", "framework": "contract-only", "projectPath": str(marker), "overrides": {},
                }, status=201, key=secrets.token_hex(16))
                visible_id = visible["id"]
                observed = False
                for _attempt in range(20):
                    message = BASE.frame(reader)
                    BASE.check(message["kind"] != "closed", "Actual WebSocket closed before the public marker")
                    if message["kind"] == "event":
                        event = message["event"]
                        BASE.check(event["taskId"] != task_id, "WebSocket disclosed a local instance task event")
                        if event["type"] == "instance.registered" and event["instanceId"] == visible_id:
                            observed = True
                            break
                BASE.check(observed, "WebSocket did not reach the later metadata marker")
            BASE.outcome("event_authorization", actor=role, hidden_task_events=True,
                         empty_page_cursor_advanced=True, websocket_later_visible_marker=True)
        BASE.check(local.request("POST", "owner/shutdown", {"confirmed": True}) == {"stopping": True},
                   "Owner shutdown acknowledgement was lost")
        BASE.check(child.wait(timeout=20) == 0 and not (root / "discovery.json").exists(),
                   "Owned server did not complete normal shutdown")
        receipt = json.loads((root / "owner.shutdown.result.json").read_text("utf8"))
        BASE.check(receipt == {"serverPid": discovered["serverPid"], "ownerGeneration": discovered["ownerGeneration"],
                               "status": "succeeded", "errorCode": None}, "Final owner shutdown receipt did not match its generation")
        BASE.outcome("real_owner_shutdown", acknowledged=True, discovery_removed=True, exit_code=0,
                     same_generation_final_success_receipt=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", type=Path, required=True)
    parser.add_argument("--node", type=Path, required=True)
    parser.add_argument("--desktop", type=Path)
    args = parser.parse_args()
    for name in ("server", "node", "desktop"):
        value = getattr(args, name)
        if value is not None:
            setattr(args, name, value.resolve(strict=True))
    with DESKTOP.private_test_tree() as base:
        run(args, base)
    print("private_test_tree_removed=true", flush=True)


if __name__ == "__main__":
    main()
