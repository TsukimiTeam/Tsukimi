"""Native UI and scoped transport fault tests for the pinned Windows installer."""

import os
from pathlib import Path
import select
import socket
import socketserver
import stat
import subprocess
import sys
import threading
import time


class GitRelay(socketserver.BaseRequestHandler):
    def handle(self):
        self.request.settimeout(15)
        with self.request.makefile("rb", buffering=0) as headers:
            first = headers.readline(256).split()
            if len(first) != 3 or first[0] != b"CONNECT" or first[1] not in (
                    b"github.com:443", b"gitee.com:443", b"gitcode.com:443"):
                return
            for _ in range(32):
                if headers.readline(4096) == b"\r\n":
                    break
            else:
                return
        host = first[1].split(b":")[0].decode("ascii")
        if getattr(self.server, "gate", None) is not None:
            self.server.entered.set()
            if not self.server.gate.wait(timeout=30):
                return
        failing = self.server.fail_companion and self.server.companion.is_dir()
        if failing and (host != "github.com" or self.server.stalled.is_set()):
            self.request.sendall(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            return
        try:
            with socket.create_connection((host, 443), timeout=12) as upstream:
                self.request.sendall(b"HTTP/1.1 200 Connection established\r\n\r\n")
                count = 0
                while readable := select.select([upstream, self.request], [], [], 90)[0]:
                    for source in readable:
                        chunk = source.recv(65536)
                        if not chunk:
                            return
                        if source is upstream:
                            count += len(chunk)
                            if failing and count > 512 * 1024:
                                self.server.stalled.set()
                                time.sleep(53)
                                return
                        (self.request if source is upstream else upstream).sendall(chunk)
        except OSError:
            return


def database_port_conflict(driver, client, instance):
    route = f"instances/{instance}"
    with socket.socket() as listener:
        listener.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
        listener.bind(("127.0.0.1", 0))
        listener.listen(2)
        listener.settimeout(4)
        config = client.request("GET", route + "/configuration")
        config["database"]["port"] = listener.getsockname()[1]
        client.request("PUT", route + "/configuration", {"configuration": config, "confirmed": True})
        task_id = client.request("POST", route + "/start", {"confirmed": True}, status=202)["taskId"]
        failed, _ = driver.INSTANCE.PREVIOUS.terminal(client, task_id)
        state = client.request("GET", route + "/process")
        assert failed["state"] == "failed" and failed["error"]["code"] == "DATABASE_PORT_UNAVAILABLE", failed["error"]
        assert state["state"] != "running" and not state["process"] and not state["databaseProcess"], state["state"]
        with socket.create_connection(listener.getsockname(), timeout=2), listener.accept()[0]:
            pass
        config = client.request("GET", route + "/configuration")
        config["database"]["port"] = 0
        client.request("PUT", route + "/configuration", {"configuration": config, "confirmed": True})
        driver.outcome("actual_redis_port_conflict", error=failed["error"]["code"], foreign_listener_preserved=True, owned_processes=0)


def block_one_browser_launch(driver, root, project):
    driver.wait_for(lambda: (project / "data/r1-before-launch").exists(), timeout=100)
    private_tree = root.resolve(strict=True)
    runtimes = private_tree / "runtimes/browser"
    browser, = runtimes.rglob("chrome-headless-shell.exe")
    saved_image = browser.with_name("chrome-headless-shell.r1-withheld.exe")
    driver.check(project.parent == private_tree.parent and project.parent.name.startswith("月见 phase10-defaults ")
                 and project.resolve(strict=True) == project and browser.resolve(strict=True) == browser
                 and runtimes in browser.parents and saved_image.resolve() == saved_image
                 and all(not path.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT
                         for path in (browser, *(parent for parent in browser.parents if private_tree in parent.parents), private_tree)),
                 "Fault injection requires a newly imported, ordinary Chromium file inside the private test tree")
    digest = driver.INSTANCE.PREVIOUS.digest(browser)
    browser.rename(saved_image)
    try:
        (project / "data/r1-image-withheld").touch(exist_ok=False)
        driver.wait_for(lambda: (project / "data/r1-launch-refused").exists(), timeout=45)
        driver.check(not (project / "data/phase10-miao-renderer.png").exists(),
                     "Screenshot was produced while the reviewed executable was unavailable")
    finally:
        saved_image.rename(browser)
    driver.check(driver.INSTANCE.PREVIOUS.digest(browser) == digest, "The restored executable differs from the imported Chromium")
    (project / "data/r1-image-restored").touch(exist_ok=False)


def create_from_gui(driver, desktop, root, project, client, timeout):
    sys.path.insert(0, str(driver.ROOT / "apps/desktop/tests"))
    from smoke import invoke_menu, ready_window, until

    powershell = Path(os.environ["SystemRoot"], "System32/WindowsPowerShell/v1.0/powershell.exe")
    script = Path(__file__).with_name("r1-desktop.ps1")
    check, outcome = driver.check, driver.outcome
    policy = client.request("GET", "network/settings")
    check(not project.exists() and not client.request("GET", "instances?limit=50")["items"], "GUI test must start with no project or registrations")
    with socketserver.ThreadingTCPServer(("127.0.0.1", 0), GitRelay) as relay:
        relay.daemon_threads = True
        relay.stalled = threading.Event()
        relay.companion = project / "plugins/miao-plugin"
        relay.fail_companion = True
        threading.Thread(target=relay.serve_forever, daemon=True).start()
        network = client.request("GET", "network/settings")
        network["manager"].setdefault("sourceProxies", {})["git"] = {"mode": "manual", "endpoint": {
            "url": f"http://127.0.0.1:{relay.server_address[1]}", "credentialId": None}}
        client.request("PUT", "network/settings", network)
        try:
            with subprocess.Popen([desktop, "--data-dir", root], cwd=desktop.parent, stdin=subprocess.DEVNULL,
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=subprocess.CREATE_NO_WINDOW) as gui:
                try:
                    window = until(lambda: ready_window(gui), "WebView2 SDK not connected", 50)

                    def controls(action):
                        subprocess.run([powershell, "-NoProfile", "-NonInteractive", "-File", script, "-Window", str(window),
                                        "-Action", action, "-Project", project], check=True, timeout=180,
                                       creationflags=subprocess.CREATE_NO_WINDOW)

                    def installation(attempt):
                        return driver.wait_for(lambda: next((item for item in client.request("GET", "tasks?limit=100")["items"]
                                                      if item["kind"] == "instance.install" and item["attempt"] == attempt), None), timeout=25)

                    controls("create")
                    original = installation(1)
                    failed, stages = driver.INSTANCE.PREVIOUS.terminal(client, original["id"], timeout=timeout)
                    error = failed["error"] or {}
                    outcome("gui_companion_fault", task_id=original["id"], state=failed["state"], error=error, stages=stages)
                    check(failed["state"] == "failed" and relay.stalled.is_set() and error.get("retryable") is True
                          and "1:official:GIT_NETWORK_TIMEOUT" in error["message"] and "2:mirror:" in error["message"]
                          and "3:official:" in error["message"] and "plugins/miao-plugin" in error["message"], "Expected one timeout and three Git attempts")
                    retained, = project.parent.glob(".ts-failed-*")
                    check(not project.exists() and not client.request("GET", "instances?limit=50")["items"], "Failed checkout was published")
                    check(not list(retained.rglob("shallow.lock")) and not list(retained.rglob(".ts-git-*")), "A failed Git attempt escaped staging")
                    relay.fail_companion = False
                    controls("retry")
                    retried = installation(2)
                    check(retried["retryOf"] == original["id"], "GUI did not retry the failed task")
                    completed, stages = driver.INSTANCE.PREVIOUS.terminal(client, retried["id"], timeout=timeout)
                    check(completed["state"] == "succeeded", f"GUI retry failed: {completed['error']}")
                    result = completed["result"]
                    check(result["complete"] is False and result["startStatus"] == "configured_for_manual_start"
                          and result["bridgeConfiguration"]["enabled"] and result["nativeAddon"]["sqliteVersion"] == "3.52.0", "Incomplete prepared result")
                    pins = result["checkpoint"]
                    check(pins["commit"] == driver.MIAO_COMMIT and pins["pluginCommits"] == ["7eb13927ec6cc9b3d55516a61adfcd5de353656f"]
                          and pins["dependencyLockSha256"] == driver.MIAO_LOCK and driver.INSTANCE.PREVIOUS.digest(project / "pnpm-lock.yaml") == driver.MIAO_LOCK,
                          "Checkout or frozen dependency digest changed")
                    check((retained / ".git/HEAD").is_file() and not (retained / "node_modules").exists(), "Retry reused or destroyed the previous checkout")
                    outcomes = client.request("GET", "tasks?limit=100")["items"]
                    plan, = [item for item in outcomes if item["kind"] == "instance.plan"]
                    outcome("gui_cold_install_retry", plan_task=plan["id"], plan_id=plan["result"]["planId"], task_id=retried["id"],
                            retry_of=original["id"], attempt=2, instance_id=result["instanceId"], commit=pins["commit"], plugins=pins["pluginCommits"],
                            lock=pins["dependencyLockSha256"], stages=stages, sqlite="3.52.0", complete=result["complete"])
                    return result["instanceId"]
                finally:
                    if gui.poll() is None:
                        window = ready_window(gui)
                        if window:
                            invoke_menu(window, "Exit GUI, keep daemon")
                        try:
                            gui.wait(timeout=12)
                        except subprocess.TimeoutExpired:
                            gui.kill()
        finally:
            relay.shutdown()
            client.request("PUT", "network/settings", policy)
