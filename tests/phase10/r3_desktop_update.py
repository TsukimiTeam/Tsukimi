"""Drive the real embedded WebView2 updater against a private, signed loopback feed."""

import argparse
import contextlib
import ctypes
from ctypes import wintypes
import hashlib
import http.server
import json
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time

from framework_defaults import Local, ROOT, check, image_path, outcome, wait_for

sys.path.insert(0, str(ROOT / "apps/desktop/tests"))
import smoke

GUI, DAEMON = "tsukimi-desktop.exe", "tsukimi-daemon.exe"
SIGN = r"""
const { generateKeyPairSync, sign } = require('node:crypto');
const { readFileSync } = require('node:fs');
const { publicKey, privateKey } = generateKeyPairSync('ed25519');
const manifests = JSON.parse(readFileSync(0, 'utf8'));
const signatures = manifests.map(manifest => sign(null, Buffer.concat([
  Buffer.from('tsukimi:desktop-update:v1\0'), Buffer.from(manifest)
]), privateKey).toString('hex'));
process.stdout.write(JSON.stringify({ key: publicKey.export({format:'jwk'}).x, signatures }));
"""


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def releases(options):
    definitions = [("bad-signature", "installed", "0.1.1"), ("bad-bytes", "installed", "0.1.1"),
                   ("occupied", "installed", "0.1.1"), ("wrong-version", "installed", "0.1.2"),
                   ("cancel", "installed", "0.1.1"), ("interrupt", "installed", "0.1.1"), ("installed", "installed", "0.1.1"),
                   ("portable", "portable", "0.1.1")]
    images = [{"bytes": (options.candidate / name).stat().st_size, "sha256": digest(options.candidate / name)} for name in (GUI, DAEMON)]
    now = int(time.time())
    documents = [json.dumps({"format": "tsukimi.desktop-update.v1", "channel": "stable", "target": "x86_64-pc-windows-msvc",
                             "flavor": flavor, "version": version, "issuedAt": now - 10, "expiresAt": now + 3600,
                             "protocolVersion": 1, "schemaVersion": 15, "desktop": images[0], "daemon": images[1]},
                            separators=(",", ":")) for _, flavor, version in definitions]
    signed = json.loads(subprocess.check_output([options.node, "-e", SIGN], input=json.dumps(documents).encode()))
    import base64
    key = base64.urlsafe_b64decode(signed["key"] + "=").hex()
    return key, {tag: (f"/r3/{flavor}/", version, doc.encode(), signature.encode())
                 for (tag, flavor, version), doc, signature in zip(definitions, documents, signed["signatures"], strict=True)}


@contextlib.contextmanager
def feed(options):
    key, signed = releases(options)

    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            mode = self.server.mode
            prefix, version, manifest, signature = signed[mode]
            data = None
            if self.path == prefix + "manifest.json":
                data = manifest
            elif self.path == prefix + "manifest.sig":
                data = signature if mode != "bad-signature" else (b"1" if signature.startswith(b"0") else b"0") + signature[1:]
            elif self.path in (f"{prefix}{version}/{GUI}", f"{prefix}{version}/{DAEMON}"):
                data = (options.candidate / self.path.rsplit("/", 1)[1]).read_bytes()
                if mode == "bad-bytes" and self.path.endswith(GUI):
                    data = data[:-1] + bytes([data[-1] ^ 1])
            if data is None:
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            try:
                if mode in ("cancel", "interrupt") and self.path.endswith(GUI):
                    self.wfile.write(data[:65536])
                    self.wfile.flush()
                    self.server.started.set()
                    self.server.resume.wait(timeout=45)
                    self.wfile.write(data[65536:])
                else:
                    self.wfile.write(data)
            except (ConnectionResetError, BrokenPipeError, ConnectionAbortedError):
                pass

        def log_message(self, *args):
            pass

    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        server.mode = "bad-signature"
        server.started, server.resume = threading.Event(), threading.Event()
        threading.Thread(target=server.serve_forever, daemon=True).start()
        environment = dict(os.environ, TSUKIMI_R3_TEST_FEED=f"http://127.0.0.1:{server.server_port}/r3/", TSUKIMI_R3_TEST_PUBLIC_KEY=key)
        try:
            yield server, environment
        finally:
            server.resume.set()
            server.shutdown()


def identity(root):
    return json.loads((root / "discovery.json").read_text("utf8"))["serverPid"]


def health(root, version):
    try:
        return Local(root).request("GET", "health")["version"] == version
    except (OSError, RuntimeError):
        return False


def stop(root, expected):
    pid = identity(root)
    with smoke.daemon_handle(pid, expected) as handle:
        Local(root).request("POST", "owner/shutdown", {"confirmed": True})
        check(smoke.wait(handle, 45000) == 0, "Known test daemon did not stop")
    check(json.loads((root / "owner.shutdown.result.json").read_text("utf8"))["status"] == "succeeded", "Test stop lost its clean receipt")


def initialize(daemon, root, marker=True):
    with subprocess.Popen([daemon, "--data-dir", root], creationflags=subprocess.CREATE_NO_WINDOW,
                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as process:
        try:
            wait_for(lambda: health(root, "0.1.0"), 35)
            client = Local(root)
            settings = client.request("GET", "settings")
            client.request("PUT", "settings", {"revision": settings["revision"], "onboardingComplete": True, "locale": "en"})
            if marker:
                (root / "test-channel.json").write_bytes(b"tsukimi.desktop-update.test.v1")
            stop(root, daemon)
            check(process.wait(timeout=10) == 0, "Initial daemon exited abnormally")
        finally:
            if process.poll() is None:
                process.kill()


def controls(window, action, expected=""):
    powershell = Path(os.environ["SystemRoot"], "System32/WindowsPowerShell/v1.0/powershell.exe")
    script = Path(__file__).with_name("r3-update-controls.ps1")
    env = dict(os.environ, TSUKIMI_R3_CONTROL_FILE=str(script), TSUKIMI_R3_CONTROL_EXPECTED=expected)
    source = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ErrorActionPreference='Stop'; "
    source += "& ([scriptblock]::Create((Get-Content -LiteralPath $env:TSUKIMI_R3_CONTROL_FILE -Raw -Encoding UTF8))) "
    source += f"-Window {int(window)} -Action {action} -Expected $env:TSUKIMI_R3_CONTROL_EXPECTED"
    result = subprocess.run([powershell, "-NoProfile", "-NonInteractive", "-Command", source], env=env,
                            capture_output=True, timeout=55, creationflags=subprocess.CREATE_NO_WINDOW)
    check(result.returncode == 0, f"WebView2 UI automation {action}: {result.stderr.decode('utf8', errors='replace')}")


def record(root):
    candidates = list(root.glob("desktop-updates/*/active.json"))
    if not candidates:
        return None, {}
    check(len(candidates) == 1, "Unexpected multiple update namespaces")
    try:
        return candidates[0].parent, json.loads(candidates[0].read_text("utf8"))
    except (OSError, ValueError):
        return None, {}


def launched_gui(expected):
    windows = []

    @smoke.CALLBACK
    def inspect(window, _):
        title = smoke.title(window)
        if "Connected to the local daemon" in title or "已连接本地守护进程" in title:
            owner = wintypes.DWORD()
            smoke.window_pid(window, ctypes.byref(owner))
            try:
                if image_path(owner.value) == expected.resolve(strict=True):
                    windows.append(window)
            except OSError:
                pass
        return True

    smoke.enum_windows(inspect, 0)
    return windows[0] if windows else None


@contextlib.contextmanager
def occupied_database(path):
    create_file = smoke.bind(smoke.kernel, "CreateFileW", wintypes.HANDLE, wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD,
                             ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE)
    handle = create_file(str(path), 0x40000000, 7, None, 3, 0, None)
    check(handle not in (None, ctypes.c_void_p(-1).value), "Could not open dedicated occupancy handle")
    try:
        yield
    finally:
        smoke.close_handle(handle)


def launch(gui, arguments, env, log):
    with log.open("ab") as output:
        return subprocess.Popen([gui, *arguments], cwd=gui.parent, env=env, stdout=output,
                                stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW)


def attempt(window, server, mode):
    server.mode = mode
    controls(window, "check")
    controls(window, "apply")


def failure(window, root, code):
    wait_for(lambda: record(root)[1].get("lastError") == code, 115)
    controls(window, "phase", "Update failed|更新失败")
    current = record(root)[1]
    check(current["active"] is None and current["pending"] is None, "Failed update exposed an active generation")


def sqlite_state(path):
    with contextlib.closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)) as database:
        check(database.execute("PRAGMA quick_check").fetchone() == ("ok",), "SQLite quick_check failed")
        version, = database.execute("PRAGMA user_version").fetchone()
        value, = database.execute("SELECT value FROM settings WHERE singleton=1").fetchone()
        return version, json.loads(value)["onboardingComplete"]


def run(options, work, flavor, server, env):
    profile = work / flavor
    install = profile / "隔离 程序"
    install.mkdir(parents=True)
    for name in (GUI, DAEMON):
        shutil.copyfile(options.base / name, install / name)
    gui, daemon = install / GUI, install / DAEMON
    root = profile / "私有 数据"
    arguments = ["--data-dir", root]
    if flavor == "portable":
        (install / "tsukimi.portable").touch(exist_ok=False)
        root = install / "data"
        arguments = []
    initialize(daemon, root)
    original_hashes = [digest(path) for path in (gui, daemon)]
    process = launch(gui, arguments, env, profile / "desktop.log")
    selected_gui, selected_daemon = gui, daemon
    try:
        window = wait_for(lambda: smoke.ready_window(process), 45)
        controls(window, "open")
        if flavor == "installed":
            incumbent = identity(root)
            server.mode = "bad-signature"
            controls(window, "check")
            controls(window, "phase", "Update failed|更新失败")
            check(identity(root) == incumbent and not record(root)[1], "Invalid signature altered the owner or journal")
            attempt(window, server, "bad-bytes")
            failure(window, root, "DESKTOP_UPDATE_ARTIFACT")
            check(identity(root) == incumbent, "Wrong artifact stopped the incumbent")
            outcome("r3_update_signature_and_sha", signature_refused=True, same_length_tamper_refused=True, incumbent_untouched=True)
            with occupied_database(root / "state/manager.sqlite"):
                attempt(window, server, "occupied")
                failure(window, root, "DESKTOP_UPDATE_SNAPSHOT_UNAVAILABLE")
            check(wait_for(lambda: health(root, "0.1.0"), 35), "Old daemon did not recover from occupied snapshot")
            attempt(window, server, "wrong-version")
            failure(window, root, "DESKTOP_UPDATE_PROBE_FAILED")
            check(health(root, "0.1.0") and sqlite_state(root / "state/manager.sqlite") == (14, True), "Old pair or original schema was not retained")
            outcome("r3_desktop_rollback", occupied_database_refused=True, signed_mismatched_daemon_refused=True, old_daemon_running=True, live_schema=15)
            incumbent = identity(root)
            attempt(window, server, "cancel")
            check(server.started.wait(timeout=35), "Expected a partially streamed download to cancel")
            controls(window, "cancel")
            controls(window, "phase", "Update download cancelled|更新下载已取消")
            check(record(root)[1].get("lastError") == "DESKTOP_UPDATE_CANCELLED" and identity(root) == incumbent, "Cancel changed the daemon or was not journaled")
            server.resume.set()
            server.started, server.resume = threading.Event(), threading.Event()
            outcome("r3_desktop_download_cancelled", cancelled_in_vue=True, daemon_generation_unchanged=True)
            attempt(window, server, "interrupt")
            check(server.started.wait(timeout=35), "Expected partial download on local feed")
            controls(window, "phase", "Downloading candidate binaries…|正在下载候选程序…")
            incumbent = identity(root)
            check(record(root)[1]["pending"] is not None, "Missing durable pre-activation journal")
            process.kill()
            process.wait(timeout=10)
            server.resume.set()
            process = launch(gui, arguments, env, profile / "desktop.log")
            window = wait_for(lambda: smoke.ready_window(process), 45)
            controls(window, "open")
            controls(window, "phase", "Previous update was interrupted|上次更新已中断")
            check(identity(root) == incumbent and record(root)[1]["active"] is None, "Interrupted candidate changed the current owner")
            outcome("r3_desktop_interruption", actual_gui_terminated=True, prior_daemon_generation_retained=True, failure_visible_in_vue=True)
        attempt(window, server, flavor)
        check(process.wait(timeout=110) == 0, "Desktop did not exit normally to activate the candidate")
        store, journal = record(root)
        check(journal["active"]["version"] == "0.1.1" and journal["pending"] is None and journal["lastError"] is None,
              "Candidate was not the only committed selection")
        stage = store / journal["active"]["id"]
        selected_gui, selected_daemon = stage / GUI, stage / DAEMON
        wait_for(lambda: health(root, "0.1.1"), 55)
        check(image_path(identity(root)) == selected_daemon.resolve(strict=True), "Probed or incumbent daemon falsely reported live version")
        updated = wait_for(lambda: launched_gui(selected_gui), 45)
        controls(updated, "open")
        controls(updated, "phase", "Update activated|更新已激活")
        controls(updated, "check")
        controls(updated, "phase", "No newer verified release|没有更新的已验签版本")
        snapshot = json.loads((stage / "snapshot.json").read_text("utf8"))
        check(snapshot["beforeSchema"] == 14 and snapshot["afterSchema"] == 15
              and digest(stage / "manager-before.sqlite") == snapshot["sha256"]
              and sqlite_state(stage / "manager-before.sqlite") == (14, True)
              and sqlite_state(root / "state/manager.sqlite") == (15, True), "Snapshot or real live migration did not verify")
        check((stage / "probe/ui-ready.json").read_text("utf8") == "0.1.1" and original_hashes == [digest(path) for path in (gui, daemon)], "Probe GUI was not ready or base pair was replaced")
        outcome("r3_desktop_activated", flavor=flavor, from_version="0.1.0", to_version="0.1.1", management_schema="14->15",
                embedded_webview=True, live_daemon_selected=True, previous_pair_intact=True, verified_snapshot=True,
                desktop_sha256=digest(selected_gui), daemon_sha256=digest(selected_daemon))
    finally:
        visible = launched_gui(selected_gui)
        if visible:
            smoke.invoke_menu(visible, "Exit GUI, keep daemon")
        if process.poll() is None:
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=10)
        if (root / "discovery.json").exists():
            expected = image_path(identity(root))
            check(expected in (daemon.resolve(), selected_daemon.resolve()), "Refusing to touch an unrelated owner")
            stop(root, expected)
    if flavor == "installed":
        clone = profile / "closed schema clone"
        initialize(daemon, clone, marker=False)
        shutil.copyfile(root / "state/manager.sqlite", clone / "state/manager.sqlite")
        downgrade = subprocess.run([daemon, "--data-dir", clone], capture_output=True, creationflags=subprocess.CREATE_NO_WINDOW, timeout=25)
        check(downgrade.returncode != 0 and b"SCHEMA_TOO_NEW" in downgrade.stderr and sqlite_state(clone / "state/manager.sqlite") == (15, True),
              "Old daemon allowed a migrated database to open")
        outcome("r3_desktop_unsafe_downgrade_refused", input="private clone only", schema=15, old_binary_exit=downgrade.returncode)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("base", "candidate", "node", "temp-parent"):
        parser.add_argument(f"--{key}", type=Path, required=True)
    parser.add_argument("--flavor", choices=("installed", "portable"), action="append")
    args = parser.parse_args()
    for key in ("base", "candidate", "node", "temp_parent"):
        setattr(args, key, getattr(args, key).resolve(strict=True))
    test_root = Path(tempfile.mkdtemp(prefix="月见 r3 desktop ", dir=args.temp_parent))
    check(test_root.resolve(strict=True) == test_root and test_root.parent == args.temp_parent, "Invalid test directory")
    print(f"testWorkspace={test_root}", flush=True)
    with feed(args) as (server, environment):
        for test_flavor in args.flavor or ("installed", "portable"):
            run(args, test_root, test_flavor, server, environment)
