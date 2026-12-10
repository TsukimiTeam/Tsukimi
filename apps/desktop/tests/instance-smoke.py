"""Attach hidden real WebViews to running Phase 03 fixtures without stopping their owner."""

import argparse
import contextlib
import ctypes
from ctypes import wintypes
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import time


ROOT = Path(__file__).resolve().parents[3]


def load(name, relative):
    specification = importlib.util.spec_from_file_location(name, ROOT / relative)
    module = importlib.util.module_from_spec(specification)
    specification.loader.exec_module(module)
    return module


DESKTOP = load("desktop_probe", "apps/desktop/tests/smoke.py")
NATIVE = load("instance_probe", "tests/phase03/e2e.py")
require = DESKTOP.require


def wait_for(predicate, timeout=30):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = predicate()
        if result:
            return result
        time.sleep(0.05)
    raise TimeoutError("The actual instance WebView did not produce the expected fresh log evidence")


def within(path, parent):
    require(path.is_absolute() and path.resolve(strict=True) == path,
            "Only resolved absolute Phase 03 test paths are accepted")
    require(path.is_relative_to(parent), "Path escaped the explicit parent Phase 03 test tree")
    current = path
    while current != parent:
        require(not current.lstat().st_file_attributes & 0x400,
                "Phase 03 test paths must not contain reparse points")
        current = current.parent


@contextlib.contextmanager
def read_only_owner(pid, expected):
    handle = DESKTOP.open_process(0x100000 | 0x1000, False, pid)
    require(handle, "Cannot open the parent test owner for identity verification")
    try:
        size = wintypes.DWORD(32768)
        image = ctypes.create_unicode_buffer(size.value)
        require(DESKTOP.query_image(handle, 0, image, ctypes.byref(size)), "Cannot verify the parent owner image")
        require(os.path.samefile(image.value, expected), "Discovery does not describe the explicit parent owner executable")
        yield handle
    finally:
        DESKTOP.close_handle(handle)


def identity(state):
    require(state["state"] == "running" and state["desiredState"] == "running" and state["process"],
            "The selected instance is not a running owned process")
    return {field: state[field] for field in ("sessionId", "generation", "process", "databaseProcess")}


def latest_sequence(local, identifier, session, after=0):
    cursor = after
    observed = after
    for _page in range(200):
        page = local.request("GET", f"instances/{identifier}/logs?after={cursor}&limit=64")
        require(page["cursor"] >= cursor, "Actual log cursor moved backwards")
        for entry in page["items"]:
            if entry["sessionId"] == session and entry["text"]:
                observed = max(observed, entry["seq"])
        cursor = page["cursor"]
        if not page["hasMore"]:
            return observed
    raise RuntimeError("The test fixture log history exceeded the bounded acceptance scan")


def probe_window(gui, identifier, expected, after, closed_to_tray=False):
    require(gui.poll() is None, "Owned GUI exited before actual instance SDK responses")
    windows = []

    @DESKTOP.CALLBACK
    def inspect(window, _context):
        process = wintypes.DWORD()
        DESKTOP.window_pid(window, ctypes.byref(process))
        if process.value == gui.pid:
            windows.append((window, DESKTOP.title(window)))
        return True

    DESKTOP.enum_windows(inspect, 0)
    pattern = re.compile(r"^Tsukimi instance-probe:([a-f0-9]{32}):([a-f0-9]{32}):(\d+):(\d+)( · Hidden to tray)?$")
    for window, title in windows:
        require("instance-probe-failed" not in title, "WebView instance process/log requests failed")
        matched = pattern.fullmatch(title)
        if not matched:
            continue
        require(matched[1] == identifier and matched[2] == expected["sessionId"] and
                int(matched[3]) == expected["generation"], "The WebView observed a replaced instance session")
        require(not DESKTOP.window_visible(window), "A visible debug window was opened")
        sequence = int(matched[4])
        if sequence > after and bool(matched[5]) == closed_to_tray:
            return window, sequence
    return None


def check_parent(local, root, discovered, handle, identifier, expected):
    require(DESKTOP.wait(handle, 0) == 258, "The parent owner exited during GUI-only verification")
    require(json.loads((root / "discovery.json").read_text("utf8")) == discovered,
            "GUI-only verification changed the owner discovery identity")
    require(local.request("GET", "owner/state") == {"stopping": False}, "GUI verification requested owner shutdown")
    require(identity(local.request("GET", f"instances/{identifier}/process")) == expected,
            "The instance process identity changed across GUI lifecycle actions")


def run(desktop, data_dir, test_root, owner_executable, instance_ids):
    temporary_parent = Path(tempfile.gettempdir()).resolve(strict=True)
    within(test_root, temporary_parent)
    require(test_root.name.startswith("月见 phase03 "), "Only the explicit Phase 03 native acceptance tree is permitted")
    within(data_dir, test_root)
    require(data_dir != test_root, "The manager data directory must remain inside the dedicated test tree")
    require(0 < len(instance_ids) <= 8 and len(set(instance_ids)) == len(instance_ids), "Expected unique bounded instance identifiers")
    require(all(re.fullmatch(r"[a-f0-9]{32}", identifier) for identifier in instance_ids), "Invalid instance identifier")
    discovered = json.loads((data_dir / "discovery.json").read_text("utf8"))
    local = NATIVE.Local(data_dir)
    require(local.request("GET", "owner/state") == {"stopping": False},
            "The parent owner was not running normally before GUI verification")
    with read_only_owner(discovered["serverPid"], owner_executable) as handle, DESKTOP.private_test_tree() as private:
        executable = private / "tsukimi-desktop.exe"
        shutil.copyfile(desktop, executable)
        for identifier in instance_ids:
            instance = local.request("GET", "instances/" + identifier)
            within(Path(instance["projectPath"]), test_root)
            configuration = local.request("GET", f"instances/{identifier}/configuration")
            require(configuration["entrypoint"] == "phase03-process-fixture.cjs",
                    "This helper only accepts the explicitly configured no-account process fixture")
            expected = identity(local.request("GET", f"instances/{identifier}/process"))
            baseline = latest_sequence(local, identifier, expected["sessionId"])
            for cycle in (1, 2):
                check_parent(local, data_dir, discovered, handle, identifier, expected)
                startup = subprocess.STARTUPINFO()
                startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
                startup.wShowWindow = 0
                with tempfile.TemporaryFile(dir=private) as log:
                    gui = subprocess.Popen([executable, "--test-hidden", "--test-instance-id", identifier,
                                            "--data-dir", data_dir], stdin=subprocess.DEVNULL, stdout=log,
                                           stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW,
                                           startupinfo=startup)
                    try:
                        window, observed = wait_for(lambda: probe_window(gui, identifier, expected, baseline))
                        check_parent(local, data_dir, discovered, handle, identifier, expected)
                        if cycle == 1:
                            require(DESKTOP.send_message(window, 0x0010, 0, 0), "Cannot close the owned fixture GUI")
                            _, hidden_sequence = wait_for(lambda: probe_window(gui, identifier, expected, observed,
                                                                               closed_to_tray=True), timeout=8)
                            check_parent(local, data_dir, discovered, handle, identifier, expected)
                            print(json.dumps({"check": "webview_instance_close", "frameworkSource": instance["framework"],
                                              "fixture_not_actual_framework": True, "sessionId": expected["sessionId"],
                                              "same_process_identity": True, "close_hides_to_tray": True,
                                              "actual_sdk_process_and_logs": True, "beforeSeq": observed,
                                              "hiddenSeq": hidden_sequence, "visible_debug_window": False}), flush=True)
                            observed = hidden_sequence
                        else:
                            print(json.dumps({"check": "webview_instance_reopen", "frameworkSource": instance["framework"],
                                              "fixture_not_actual_framework": True, "sessionId": expected["sessionId"],
                                              "same_process_identity": True, "same_owner_discovery": True,
                                              "actual_sdk_process_and_logs": True, "whileGuiAbsentSeq": baseline,
                                              "reopenedSeq": observed, "visible_debug_window": False}), flush=True)
                        DESKTOP.invoke_menu(window, "Exit GUI, keep daemon")
                        require(gui.wait(timeout=8) == 0, "GUI-only menu did not exit normally")
                        baseline = wait_for(lambda: (sequence if (sequence := latest_sequence(
                            local, identifier, expected["sessionId"], observed)) > observed else None))
                        check_parent(local, data_dir, discovered, handle, identifier, expected)
                        print(json.dumps({"check": "webview_instance_gui_absent", "cycle": cycle,
                                          "frameworkSource": instance["framework"], "fixture_not_actual_framework": True,
                                          "instance_continued": True, "owner_continued": True,
                                          "newSeq": baseline, "gui_exit": 0}), flush=True)
                    finally:
                        if gui.poll() is None:
                            gui.kill()
                            gui.wait(timeout=5)
    print("instance_webview_private_tree_removed=true; parent_owner_and_instances_left_running=true", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--desktop", type=Path, required=True)
    parser.add_argument("--data-dir", type=Path, required=True)
    parser.add_argument("--test-root", type=Path, required=True)
    parser.add_argument("--owner-executable", type=Path, required=True)
    parser.add_argument("--instance-id", action="append", required=True)
    args = parser.parse_args()
    run(*(path.resolve(strict=True) for path in (args.desktop, args.data_dir, args.test_root, args.owner_executable)), args.instance_id)


if __name__ == "__main__":
    main()
