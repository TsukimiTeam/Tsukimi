"""Native process acceptance. All processes, ports and data are owned by this run."""

import argparse
import base64
import contextlib
import hashlib
import http.client
import json
import os
from pathlib import Path
import secrets
import socket
import struct
import subprocess
import tempfile
import time


ROOT = Path(__file__).resolve().parents[2]
PREFIX = "/api/v1/"


def check(value, message):
    if not value:
        raise AssertionError(message)


def outcome(name, **details):
    print(json.dumps({"check": name, **details}), flush=True)


@contextlib.contextmanager
def owned(binary, args, log):
    with log.open("xb") as output:
        child = subprocess.Popen([binary, *args], stdin=subprocess.DEVNULL, stdout=output,
                                 stderr=subprocess.STDOUT, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        try:
            yield child
        finally:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.wait(timeout=5)


def wait_for(test, timeout=12):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = test()
        if result:
            return result
        time.sleep(0.04)
    raise TimeoutError("Expected observable result did not arrive")


def ready(child, log, timeout=12):
    def locate():
        lines = log.read_text("utf-8", errors="replace").splitlines()
        if child.poll() is not None:
            raise RuntimeError("Owned process exited before ready: " + " ".join(lines[-3:])[:300])
        return next((int(line.rsplit(":", 1)[1]) for line in lines if line.startswith("listening=http://127.0.0.1:")), None)
    try:
        return wait_for(locate, timeout=timeout)
    except TimeoutError as error:
        lines = log.read_text("utf-8", errors="replace").splitlines()
        raise TimeoutError(f"Owned process was not ready after {timeout}s; exit={child.poll()}; log=" + " ".join(lines[-3:])[:300]) from error


class Client:
    def __init__(self, port):
        self.port = port
        self.origin = f"http://127.0.0.1:{port}"
        self.cookie = ""
        self.csrf = ""

    def request(self, verb, path, body=None, status=200, extra=None, key=None):
        headers = {"Origin": self.origin, "Content-Type": "application/json"}
        if self.cookie:
            headers["Cookie"] = self.cookie
            headers["X-CSRF-Token"] = self.csrf
        if key:
            headers["Idempotency-Key"] = key
        headers.update(extra or {})
        with contextlib.closing(http.client.HTTPConnection("127.0.0.1", self.port, timeout=8)) as conn:
            conn.request(verb, PREFIX + path, None if body is None else json.dumps(body), headers)
            response = conn.getresponse()
            data = json.loads(response.read(1 << 20))
            check(response.status == status, f"{verb} {path}: expected {status}, got {response.status}, code={data.get('code')}")
            if status >= 400:
                check(data.get("requestId") == response.getheader("X-Request-Id") and
                      all(field in data for field in ("code", "message", "detail", "retryable", "suggestedActions")), "invalid error envelope")
            if status == 200 and path in ("auth/setup", "auth/login"):
                cookie = response.getheader("Set-Cookie")
                check("HttpOnly" in cookie and "SameSite=Strict" in cookie, "unsafe session flags")
                self.cookie = cookie.split(";", 1)[0]
                self.csrf = data["csrfToken"]
            return data

    def task(self, identifier, state):
        def reached():
            task = self.request("GET", "tasks/" + identifier)
            return task if task["state"] == state else None
        return wait_for(reached)

    @contextlib.contextmanager
    def stream(self, cursor):
        key = base64.b64encode(secrets.token_bytes(16)).decode()
        with socket.create_connection(("127.0.0.1", self.port), timeout=6) as stream:
            request = (f"GET {PREFIX}events/ws?after={cursor} HTTP/1.1\r\nHost: 127.0.0.1:{self.port}\r\n"
                       f"Origin: {self.origin}\r\nCookie: {self.cookie}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n"
                       f"Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n")
            stream.sendall(request.encode("ascii"))
            with stream.makefile("rb") as reader:
                check(b" 101 " in reader.readline(1024), "WebSocket handshake rejected")
                headers = http.client.parse_headers(reader)
                accept = base64.b64encode(hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()).decode()
                check(headers.get("Sec-WebSocket-Accept") == accept, "bad WebSocket accept")
                yield reader


def frame(reader):
    start = reader.read(2)
    if not start or start[0] & 15 == 8:
        return {"kind": "closed"}
    check(len(start) == 2 and start[0] == 0x81 and start[1] < 128, "unexpected frame")
    size = start[1]
    if size == 126:
        size = struct.unpack(">H", reader.read(2))[0]
    elif size == 127:
        size = struct.unpack(">Q", reader.read(8))[0]
    check(size < 65536, "oversize server frame")
    return json.loads(reader.read(size))


def next_kind(reader, kind):
    for _ in range(20):
        message = frame(reader)
        if message["kind"] == kind:
            return message
        check(message["kind"] != "closed", "stream unexpectedly closed")
    raise AssertionError("expected WebSocket data missing")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target/debug")
    parser.add_argument("--sdk-script", type=Path, help="compiled SDK real-server smoke script")
    args = parser.parse_args()
    suffix = ".exe" if os.name == "nt" else ""
    server, daemon, cli = [(args.bin_dir / (name + suffix)).resolve(strict=True) for name in ("tsukimi-server", "tsukimi-daemon", "tsukimi")]
    with tempfile.TemporaryDirectory(prefix="tsukimi-01-") as temp:
        base = Path(temp).resolve()
        root = base / "月见 data"
        options = ["--data-dir", root]
        server_options = [*options, "--port", "0", "--enable-test-tasks"]
        password = secrets.token_urlsafe(26)
        with owned(server, server_options, base / "server-1.log") as first:
            admin = Client(ready(first, base / "server-1.log"))
            admin.request("GET", "health", status=401)
            admin.request("GET", "events/ws", status=401)
            admin.request("GET", "health", extra={"Host": "invalid.test"}, status=403)
            admin.request("GET", "health", extra={"Origin": "http://invalid.test"}, status=403)
            admin.request("GET", "health", extra={"X-Tsukimi-Protocol": "2"}, status=426)
            admin.request("POST", "auth/setup", {"token":"unusable", "password":password}, status=401)
            bootstrap = root / "bootstrap.secret"
            setup = {"token":bootstrap.read_text().strip(), "password":password}
            admin.request("POST", "auth/setup", {**setup, "password":"short"}, status=422)
            admin.request("POST", "auth/setup?token=forbidden", setup, status=400)
            admin.request("POST", "auth/setup", setup, extra={"Content-Type":"text/plain"}, status=415)
            admin.request("POST", "auth/setup", setup, extra={"Origin":"null"}, status=403)
            admin.request("POST", "auth/setup", setup)
            check(not bootstrap.exists(), "bootstrap secret retained")
            admin.request("POST", "auth/setup", setup, status=409)
            admin.request("POST", "auth/login", {"password":secrets.token_urlsafe(30)}, status=401)
            check(admin.request("GET", "health")["protocolVersion"] == 1, "health version mismatch")
            attached = subprocess.run([cli, "health", *options], capture_output=True, check=True, timeout=12)
            check(json.loads(attached.stdout)["body"]["status"] == "ok", "CLI did not attach")
            rival = subprocess.run([daemon, *options], capture_output=True, timeout=8)
            check(rival.returncode != 0 and b"exclusively own" in rival.stderr, "second owner not rejected")
            outcome("authentication_and_owner", anonymous=401, host=403, origin=403, wrong_version=426,
                    weak_password=422, url_credential=400, content_type=415, wrong_password=401,
                    setup_reuse=409, cli="ok", double_owner="rejected")
            admin.request("PUT", "settings", {"locale":"en"}, extra={"X-CSRF-Token":"unusable"}, key="csrf", status=403)
            patch = {"locale":"en", "theme":"dark", "onboardingComplete":True}
            updated = admin.request("PUT", "settings", patch, key="settings-v1")
            check(admin.request("PUT", "settings", patch, key="settings-v1") == updated, "idempotent replay changed response")
            admin.request("PUT", "settings", {"theme":"light"}, key="settings-v1", status=409)
            for index, preference in enumerate(("../escape", "path//child", "AUX", r"\\host\share")):
                admin.request("PUT", "settings", {"runtimeRoot":preference}, key=f"unsafe-root-{index}", status=400)
            preferred = admin.request("PUT", "settings", {"runtimeRoot":"运行 环境/node"}, key="safe-root")
            check(preferred["runtimeRoot"] == "运行 环境/node", "valid Unicode root preference lost")
            project = base / "项目"
            project.mkdir()
            instance = admin.request("POST", "instances", {"name":"月见", "framework":"trss", "projectPath":str(project), "overrides":{"locale":"zh-CN"}}, 201, key="register")
            check(instance["observedState"] == "unknown" and not list(project.iterdir()), "registration wrote to project or faked runtime state")
            viewer = Client(admin.port)
            viewer.request("POST", "auth/login", {"password":password, "readOnly":True})
            viewer.request("GET", "settings", status=403)
            viewer.request("PUT", "settings", patch, key="no-write", status=403)
            check(viewer.request("GET", "snapshot")["settings"] is None, "viewer snapshot leaked settings")
            restricted = viewer.request("GET", "instances/" + instance["id"])
            check(restricted["effectiveSettings"] is None and restricted["overrides"] == {}, "viewer instance leaked settings")
            check(not any(e["type"] == "settings.updated" for e in viewer.request("GET", "events?after=0&limit=100")["items"]), "viewer events leaked settings")
            outcome("settings_and_registration", idempotent=True, conflict=409, csrf=403, viewer_write=403,
                    unsafe_roots_rejected=4, unicode_root_preserved=True, project_files_changed=False)
            if args.sdk_script:
                subprocess.run(["node", args.sdk_script.resolve(strict=True)], check=True, timeout=30, env=dict(os.environ,
                               TSUKIMI_TEST_ORIGIN=admin.origin, TSUKIMI_TEST_COOKIE=admin.cookie, TSUKIMI_TEST_CSRF=admin.csrf))
                outcome("generated_sdk", health="ok")
            cursor = admin.request("GET", "snapshot")["cursor"]
            with admin.stream(cursor) as reader:
                job = admin.request("POST", "tasks/probe", {"blocks":256,"delayMs":20}, 202, key="job")["taskId"]
                event = next_kind(reader, "event")["event"]
                check(event["taskId"] == job and event["seq"] > cursor, "wrong WebSocket event")
            admin.task(job, "running")
            admin.request("POST", f"tasks/{job}/cancel", {}, key="cancel")
            admin.task(job, "cancelled")
            with admin.stream(event["seq"]) as reader:
                check(next_kind(reader, "event")["event"]["seq"] > event["seq"], "resume failed")
            retry = admin.request("POST", f"tasks/{job}/retry", {}, 202, key="retry")["taskId"]
            task = admin.task(retry,"succeeded")
            check(task["attempt"] == 2 and task["progress"]["completed"] == 256 and len(task["result"]["sha256"]) == 64, "no completed computation")
            with viewer.stream(admin.request("GET", "snapshot")["cursor"]) as reader:
                viewer.request("POST", "auth/logout", {})
                next_kind(reader, "closed")
            viewer.request("GET", "health", status=401)
            outcome("task_events", cancelled=True, retry_attempt=2, completed_blocks=256, websocket_resume=True, revoked_socket_closed=True)
            for number in range(105):
                admin.request("PUT", "settings", {"theme":"dark" if number%2==0 else "light"}, key=f"backpressure-{number}")
            with admin.stream(0) as reader:
                check(next_kind(reader, "resync")["reason"] == "replay_window_exceeded", "missing bounded replay resync")
            admin.request("GET", "events?after=90000000", status=409)
            interrupted = admin.request("POST", "tasks/probe", {"blocks":4096,"delayMs":50}, 202, key="interrupted")["taskId"]
            admin.task(interrupted,"running")
            first.kill()
            first.wait(timeout=5)
        with owned(server, [*options, "--port", "0"], base / "server-2.log") as second:
            reopened = Client(ready(second, base / "server-2.log"))
            reopened.request("GET", "health", extra={"Cookie":admin.cookie}, status=401)
            reopened.request("POST", "auth/login", {"password":password})
            check(not (root / "bootstrap.secret").exists(), "setup re-opened")
            settings = reopened.request("GET", "settings")
            check(settings["locale"] == "en" and settings["onboardingComplete"], "settings not persisted")
            check(reopened.request("GET", "instances/" + instance["id"])["id"] == instance["id"], "registration not persisted")
            reopened.task(interrupted,"interrupted")
            reopened.request("POST", "tasks/probe", {}, 403, key="production")
            outcome("restart", settings="persisted", registry="persisted", old_session=401, lost_task="interrupted", disabled_probe=403, overflow="resync")
        with owned(daemon, options, base / "daemon.log") as process:
            def cli_ready():
                check(process.poll() is None,"native daemon exited")
                result = subprocess.run([cli, "health", *options], capture_output=True, timeout=12)
                return result.returncode == 0 and json.loads(result.stdout)["body"]["status"] == "ok"
            wait_for(cli_ready)
            outcome("standalone_daemon", native_cli="ok")
    outcome("cleanup", temporary_root_removed=not base.exists())


if __name__ == "__main__":
    main()
