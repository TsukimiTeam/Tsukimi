"""Exercise install cancellation, checkout/pnpm failure, and occupied destinations via production IPC."""

import argparse
import socketserver
import tempfile
import threading
from pathlib import Path

import framework_defaults as api
from r1_desktop_install import GitRelay


def run(server, cache, parent):
    with tempfile.TemporaryDirectory(prefix="月见 R1 faults ", dir=parent, ignore_cleanup_errors=False) as directory:
        base = Path(directory).resolve(strict=True)
        assert base.parent == parent and not base.is_symlink()
        root = base / "后台"
        with api.isolated_owner(server, root, base / "owner.log") as (owner, client), socketserver.ThreadingTCPServer(("127.0.0.1", 0), GitRelay) as relay:
            relay.daemon_threads = True
            relay.fail_companion = False
            relay.gate = threading.Event()
            relay.entered = threading.Event()
            threading.Thread(target=relay.serve_forever, daemon=True).start()
            try:
                tools = api.import_runtimes(client, root, cache, ("node", "git", "pnpm"))
                settings = client.request("GET", "network/settings")
                settings["manager"]["sourceProxies"]["git"] = {"mode": "manual", "endpoint": {
                    "url": f"http://127.0.0.1:{relay.server_address[1]}", "credentialId": None}}
                client.request("PUT", "network/settings", settings)
                for scenario in ("cancel", "checkout", "dependencies", "occupied"):
                    path = base / (scenario + " 中文 项目")
                    relay.entered.clear()
                    relay.gate.clear()
                    spec = {"projectPath": str(path), "framework": "trss", "name": scenario, "confirmed": True,
                            "prepareDependencies": scenario == "dependencies", "bridgeRequested": False,
                            **{key + "RuntimeId": value for key, value in tools.items()}}
                    plan = api.task(client, "instances/plan", spec)["result"]["planId"]
                    if scenario == "occupied":
                        path.mkdir()
                        (path / "keep.txt").write_bytes(b"original user bytes")
                    task_id = client.request("POST", "instances/install", {"planId": plan, "confirmed": True}, status=202)["taskId"]
                    if scenario != "occupied":
                        assert relay.entered.wait(timeout=30), "Bound Git did not reach the selected proxy"
                        if scenario == "cancel":
                            client.request("POST", f"tasks/{task_id}/cancel", {})
                        else:
                            conflict = "app.js" if scenario == "checkout" else "node_modules"
                            with (path / conflict).open("xb") as stream:
                                stream.write(b"keep this file")
                    if scenario != "cancel":
                        relay.gate.set()
                    result, stages = api.INSTANCE.PREVIOUS.terminal(client, task_id, timeout=200)
                    relay.gate.set()
                    error = result["error"] or {}
                    assert result["state"] == ("cancelled" if scenario == "cancel" else "failed"), result
                    assert not result["result"] and not client.request("GET", "instances?limit=50")["items"]
                    if scenario == "occupied":
                        assert error["code"] == "TARGET_EXISTS" and (path / "keep.txt").read_bytes() == b"original user bytes"
                    else:
                        assert not path.exists(), "Incomplete destination is still in the user's way"
                    if scenario in ("checkout", "dependencies"):
                        assert any((item / conflict).is_file() and (item / conflict).read_bytes() == b"keep this file" for item in base.glob(".ts-failed-*"))
                        assert ("checking_out_pinned_sources" if scenario == "checkout" else "installing_reviewed_frozen_dependencies") in stages
                    api.outcome("production_install_fault", scenario=scenario, task_id=task_id, state=result["state"], error=error,
                                stages=stages, registrations=0, retained_directories=len(list(base.glob(".ts-failed-*"))))
                client.request("POST", "owner/shutdown", {"confirmed": True})
                assert owner.wait(timeout=25) == 0
            finally:
                relay.gate.set()
                relay.shutdown()
        assert not list(base.rglob(".ts-git-*")), "A per-attempt Git directory leaked after the jobs ended"


if __name__ == "__main__":
    arguments = argparse.ArgumentParser(description=__doc__)
    for key in ("server", "cache", "temp-parent"):
        arguments.add_argument("--" + key, required=True, type=Path)
    options = arguments.parse_args()
    run(*(value.resolve(strict=True) for value in (options.server, options.cache, options.temp_parent)))
