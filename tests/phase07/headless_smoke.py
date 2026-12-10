"""Run the isolated server alone with no Node search path and a fresh owner root."""

import argparse
from contextlib import closing
import http.client
import importlib.util
import json
import os
from pathlib import Path
import platform
import re
import secrets
import shutil
import subprocess
import tempfile
import time


def require(condition, reason):
    if not condition:
        raise RuntimeError(reason)


def request(port, path, body=None, cookie=None):
    headers = {"Origin": f"http://127.0.0.1:{port}"}
    if cookie:
        headers["Cookie"] = cookie
    if body is not None:
        headers["Content-Type"] = "application/json"
    with closing(http.client.HTTPConnection("127.0.0.1", port, timeout=3)) as connection:
        connection.request("GET" if body is None else "POST", path,
                           body=None if body is None else json.dumps(body), headers=headers)
        response = connection.getresponse()
        data = response.read(128 * 1024 + 1)
        require(len(data) <= 128 * 1024, "The isolated HTTP response exceeded its test budget")
        return response.status, response.headers, data


def isolated_port(child, log):
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        require(child.poll() is None, f"The fixture server exited before listening (exit={child.returncode})")
        with log.open("rb") as output:
            observed = output.read(32 * 1024)
        address = re.search(rb"(?m)^listening=http://127\.0\.0\.1:([0-9]{1,5})\r?$", observed)
        if address:
            port = int(address.group(1))
            require(1 <= port <= 65535, "The fixture reported an invalid loopback port")
            return port
        time.sleep(0.05)
    raise TimeoutError("The isolated headless server did not reach loopback readiness")


def shutdown(child, state):
    if os.name == "nt":
        spec = importlib.util.spec_from_file_location("headless_ipc", Path(__file__).resolve().parents[1] / "phase03/e2e.py")
        probe = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(probe)
        require(probe.Local(state).request("POST", "owner/shutdown", {"confirmed": True}) == {"stopping": True},
                "The local owner did not accept the shutdown request")
    else:
        child.terminate()
    require(child.wait(timeout=20) == 0, "The fixture server did not exit cleanly")
    require(not (state / "discovery.json").exists(), "The isolated owner retained IPC discovery after shutdown")


def exercise(source, directory):
    executable = directory / ("tsukimi-server.exe" if os.name == "nt" else "tsukimi-server")
    shutil.copy2(source, executable)
    empty_path = directory / "empty-path"
    empty_path.mkdir()
    environment = {key: os.environ[key] for key in ("SystemRoot", "SystemDrive", "WINDIR", "HOME", "USERPROFILE")
                   if key in os.environ}
    environment.update(PATH=str(empty_path), TEMP=str(directory), TMP=str(directory), TMPDIR=str(directory))
    log = directory / "server.log"
    state = directory / "private data"
    args = [executable, "--host", "127.0.0.1", "--port", "0", "--data-dir", str(state)]
    with log.open("xb") as output:
        child = subprocess.Popen(args, cwd=directory, env=environment, stdin=subprocess.DEVNULL,
                                 stdout=output, stderr=subprocess.STDOUT,
                                 creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        try:
            port = isolated_port(child, log)
            status, headers, home = request(port, "/")
            require(status == 200 and "text/html" in headers.get("Content-Type", "")
                    and b"Tsukimi" in home and b'/assets/' in home,
                    "The embedded production page did not load")
            require(headers.get("Content-Security-Policy"), "The embedded page has no CSP")
            status, _, _ = request(port, "/api/v1/health")
            require(status == 401, "Web health was available without authorization")
            status, _, _ = request(port, "/api/v1/instances")
            require(status == 401, "The isolated server exposed instances without authorization")
            bootstrap = state / "bootstrap.secret"
            require(bootstrap.is_file() and 1 <= bootstrap.stat().st_size <= 256,
                    "The fresh private root did not provide a bootstrap credential")
            setup = {"token": bootstrap.read_text(encoding="ascii").strip(), "password": secrets.token_bytes(24).hex()}
            status, issued, _ = request(port, "/api/v1/auth/setup", body=setup)
            cookie = issued.get("Set-Cookie", "")
            require(status == 200 and cookie and not bootstrap.exists(), "Fresh fixture login setup failed")
            status, _, health = request(port, "/api/v1/health", cookie=cookie.split(";", 1)[0])
            require(status == 200 and json.loads(health).get("protocolVersion") == 1,
                    "The authenticated health route failed")
            shutdown(child, state)
        finally:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(timeout=15)
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.wait(timeout=5)
    return {"loopbackOnly": True, "nodeOnPath": False, "embeddedHtmlBytes": len(home), "csp": True,
            "authenticatedHealth": 200, "anonymousHealth": 401, "anonymousInstances": 401, "childExit": child.returncode,
            "gracefulShutdown": True, "shutdownTransport": "native-ipc" if os.name == "nt" else "SIGTERM"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True, type=Path)
    args = parser.parse_args()
    if hasattr(os, "getuid"):
        require(os.getuid() != 0, "Run the headless smoke as an ordinary user")
    with tempfile.TemporaryDirectory(prefix="tsukimi headless phase07 ") as temporary:
        root = Path(temporary).resolve(strict=True)
        result = exercise(args.server.resolve(strict=True), root)
    require(not root.exists(), "The fixture temporary directory was not removed")
    print(json.dumps({"platform": platform.system(), "arch": platform.machine(), "tempRootRemoved": True, **result}, sort_keys=True))


if __name__ == "__main__":
    main()
