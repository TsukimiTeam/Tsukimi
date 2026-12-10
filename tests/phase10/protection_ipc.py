"""Verify installation relay and plugin protection settings across a native owner restart."""
import argparse
import importlib.util
import os
from pathlib import Path
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("instance_acceptance", ROOT / "tests/phase03/e2e.py")
INSTANCE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(INSTANCE)


def main(daemon):
    os.environ.pop("TSUKIMI_PLUGIN_REGISTRY_POLICY", None)
    with tempfile.TemporaryDirectory(prefix="tsukimi-protection-") as directory:
        base = Path(directory)
        root = base / "owner"
        relay = {"prefix": "http://127.0.0.1:7193/private/"}
        for generation in range(2):
            with INSTANCE.owned(daemon, ["--data-dir", root], base / f"owner-{generation}.log") as owner:
                deadline = time.monotonic() + 15
                while not (root / "discovery.json").exists():
                    if owner.poll() is not None or time.monotonic() >= deadline:
                        raise RuntimeError(f"Private owner failed to start (exit {owner.poll()})")
                    time.sleep(0.05)
                local = INSTANCE.Local(root)
                local.request("GET", "health")
                available = {c["id"] for c in local.request("GET", "capabilities")["items"]
                             if c["status"] == "available"}
                assert {"plugins.protection", "network.installRelay"} <= available
                settings = local.request("GET", "network/settings")
                status = local.request("GET", "plugins/market/protection?after=0&limit=10")
                assert status["automatic"] == (generation == 0)
                assert not status["registryConfigured"] and status["items"] == []
                assert settings["manager"].get("githubInstallRelay") == (None if generation == 0 else relay)
                settings["manager"]["githubInstallRelay"] = relay if generation == 0 else None
                local.request("PUT", "network/settings", settings)
                local.request("PUT", "plugins/market/protection", {"automatic": generation == 1})
                local.request("POST", "owner/shutdown", {"confirmed": True})
                assert owner.wait(timeout=10) == 0
    print("Native IPC verified both capabilities, default settings, update, restart and reset.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("daemon", type=Path)
    main(parser.parse_args().daemon.resolve(strict=True))
