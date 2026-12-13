"""Exercise the default Windows install layout using a private LocalAppData fixture."""

import argparse
import contextlib
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import shutil
import subprocess

from smoke import (
    CALLBACK, bind, daemon_handle, enum_windows, private_test_tree, ready_window, require, respond,
    send_message, terminate, title, until, user, wait, window_pid, window_visible,
)

enum_child_windows = bind(user, "EnumChildWindows", wintypes.BOOL,
                          wintypes.HWND, CALLBACK, wintypes.LPARAM)


@contextlib.contextmanager
def launch(image, local):
    with subprocess.Popen([image], cwd=image.parent, env={**os.environ, "LOCALAPPDATA": str(local)},
                          stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                          stderr=subprocess.DEVNULL, creationflags=subprocess.CREATE_NO_WINDOW) as gui:
        try:
            yield gui
        finally:
            if gui.poll() is None:
                gui.kill()
                gui.wait(timeout=5)


def installed_gui(image, daemon, local, data):
    handle = None
    discovery = data / "discovery.json"
    with launch(image, local) as gui, contextlib.ExitStack() as handles:
        observed = None

        def connected():
            nonlocal handle, observed
            if handle is None and discovery.is_file():
                try:
                    observed = json.loads(discovery.read_text(encoding="utf8"))
                except PermissionError:
                    pass
                else:
                    handle = handles.enter_context(daemon_handle(observed["serverPid"], daemon))
            require(gui.poll() is None, "installed desktop exited during startup")
            window = ready_window(gui)
            return window if handle and window and window_visible(window) else None

        try:
            window = until(connected, "installed desktop did not open with its default data root", 35)
            require(send_message(window, 0x0010, 0, 0), "could not close the installed window")
            until(lambda: not window_visible(window), "installed window did not hide to tray")
            with launch(image, local) as duplicate:
                require(duplicate.wait(timeout=12) == 0, "duplicate launch did not relay to the original GUI")
                until(lambda: window_visible(window), "duplicate launch did not restore the window")
            require(wait(handle, 0) == 258, "repeat launch stopped the original daemon")
            respond(gui, window, accept=True)
            require(gui.wait(timeout=45) == 0 and wait(handle, 5000) == 0, "installed app did not stop cleanly")
            require(not discovery.exists() and (data / "state/manager.sqlite").is_file(),
                    "installed app did not retain its database in the expected root")
            receipt = json.loads((data / "owner.shutdown.result.json").read_text(encoding="utf8"))
            require(receipt["status"] == "succeeded" and receipt["ownerGeneration"] == observed["ownerGeneration"],
                    "unexpected daemon shutdown receipt")
        finally:
            if handle is not None and wait(handle, 0) == 258:
                require(terminate(handle, 1) and wait(handle, 5000) == 0, "owned test daemon survived")


def missing_daemon_dialog(desktop, local):
    with launch(desktop, local) as gui:
        found = []
        messages = []

        @CALLBACK
        def check_message(control, _):
            if "DESKTOP_STARTUP_DAEMON" in title(control):
                messages.append(control)
            return True

        @CALLBACK
        def collect(window, _):
            pid = wintypes.DWORD()
            window_pid(window, ctypes.byref(pid))
            if pid.value == gui.pid and window_visible(window) and "Startup failed" in title(window):
                messages.clear()
                enum_child_windows(window, check_message, 0)
                if messages:
                    found.append(window)
            return True

        def find():
            require(gui.poll() is None, "desktop exited without reporting its startup failure")
            enum_windows(collect, 0)
            return found[0] if found else None

        dialog = until(find, "native startup error dialog did not appear")
        require(send_message(dialog, 0x0010, 0, 0), "could not dismiss the startup error")
        require(gui.wait(timeout=8) == 1, "startup error did not exit with status 1")


def run(desktop, daemon):
    with private_test_tree() as root:
        local = root / "LocalAppData"
        install = local / "Tsukimi"
        install.mkdir(parents=True)
        image = install / "tsukimi-desktop.exe"
        sibling = install / "tsukimi-daemon.exe"
        shutil.copyfile(desktop, image)
        shutil.copyfile(daemon, sibling)
        data = local / "TsukimiData"
        installed_gui(image, sibling, local, data)
        require(not (install / "owner.lock").exists() and not (install / "state").exists(),
                "default installation directory received private manager state")
        print(json.dumps({"default_install_layout": True, "separate_private_data": True,
                          "visible_webview": True, "duplicate_restored_window": True}), flush=True)

        incomplete = root / "incomplete-package"
        incomplete.mkdir()
        image = incomplete / image.name
        shutil.copyfile(desktop, image)
        missing_daemon_dialog(image, local)
        print(json.dumps({"missing_daemon_startup_dialog": True}), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("desktop", type=Path)
    parser.add_argument("daemon", type=Path)
    args = parser.parse_args()
    run(args.desktop.resolve(strict=True), args.daemon.resolve(strict=True))
