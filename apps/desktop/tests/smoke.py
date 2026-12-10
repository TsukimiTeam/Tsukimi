import argparse
import contextlib
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time


def bind(dll, name, restype, *argtypes):
    function = getattr(dll, name)
    function.argtypes = argtypes
    function.restype = restype
    return function


kernel = ctypes.WinDLL("kernel32", use_last_error=True)
user = ctypes.WinDLL("user32", use_last_error=True)
open_process = bind(kernel, "OpenProcess", wintypes.HANDLE, wintypes.DWORD, wintypes.BOOL, wintypes.DWORD)
close_handle = bind(kernel, "CloseHandle", wintypes.BOOL, wintypes.HANDLE)
wait = bind(kernel, "WaitForSingleObject", wintypes.DWORD, wintypes.HANDLE, wintypes.DWORD)
terminate = bind(kernel, "TerminateProcess", wintypes.BOOL, wintypes.HANDLE, wintypes.UINT)
query_image = bind(kernel, "QueryFullProcessImageNameW", wintypes.BOOL, wintypes.HANDLE,
                   wintypes.DWORD, wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD))
window_pid = bind(user, "GetWindowThreadProcessId", wintypes.DWORD, wintypes.HWND, ctypes.POINTER(wintypes.DWORD))
window_text = bind(user, "GetWindowTextW", ctypes.c_int, wintypes.HWND, wintypes.LPWSTR, ctypes.c_int)
window_visible = bind(user, "IsWindowVisible", wintypes.BOOL, wintypes.HWND)
get_menu = bind(user, "GetMenu", wintypes.HMENU, wintypes.HWND)
get_submenu = bind(user, "GetSubMenu", wintypes.HMENU, wintypes.HMENU, ctypes.c_int)
menu_count = bind(user, "GetMenuItemCount", ctypes.c_int, wintypes.HMENU)
menu_id = bind(user, "GetMenuItemID", wintypes.UINT, wintypes.HMENU, ctypes.c_int)
menu_text = bind(user, "GetMenuStringW", ctypes.c_int, wintypes.HMENU, wintypes.UINT, wintypes.LPWSTR, ctypes.c_int, wintypes.UINT)
send_message = bind(user, "PostMessageW", wintypes.BOOL, wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM)
CALLBACK = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
enum_windows = bind(user, "EnumWindows", wintypes.BOOL, CALLBACK, wintypes.LPARAM)
owner_window = bind(user, "GetWindow", wintypes.HWND, wintypes.HWND, wintypes.UINT)
dialog_item = bind(user, "GetDlgItem", wintypes.HWND, wintypes.HWND, ctypes.c_int)
window_class = bind(user, "GetClassNameW", ctypes.c_int, wintypes.HWND, wintypes.LPWSTR, ctypes.c_int)
send_timeout = bind(user, "SendMessageTimeoutW", ctypes.c_ssize_t, wintypes.HWND, wintypes.UINT,
                    wintypes.WPARAM, wintypes.LPARAM, wintypes.UINT, wintypes.UINT,
                    ctypes.POINTER(ctypes.c_size_t))


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


@contextlib.contextmanager
def private_test_tree():
    parent = Path(tempfile.gettempdir()).resolve(strict=True)
    created = Path(tempfile.mkdtemp(prefix="tsukimi-desktop-test-", dir=parent))
    root = created.resolve(strict=True)
    require(created.is_absolute() and created == root, "test tree must have an absolute non-reparsed path")
    parent = root.parent.resolve(strict=True)
    identity = root.stat(follow_symlinks=False)
    try:
        yield root
    finally:
        deadline = time.monotonic() + 15
        attempts = 0
        while True:
            attempts += 1
            require(root.is_absolute() and root.parent.resolve(strict=True) == parent,
                    "cleanup path escaped the created test parent")
            try:
                resolved = root.resolve(strict=True)
                require(resolved == created, "cleanup target was replaced or re-parsed")
                observed = root.stat(follow_symlinks=False)
                require((observed.st_dev, observed.st_ino) == (identity.st_dev, identity.st_ino),
                        "cleanup target no longer matches the created test directory")
                shutil.rmtree(root)
                require(not os.path.lexists(root), "cleanup did not remove the private test tree")
                print(json.dumps({"private_tree_cleanup_attempts": attempts}))
                break
            except OSError as error:
                if isinstance(error, FileNotFoundError) and not os.path.lexists(root):
                    break
                if error.winerror not in (2, 3, 5, 32, 33, 145) or time.monotonic() >= deadline:
                    raise
                time.sleep(0.2)


@contextlib.contextmanager
def daemon_handle(pid, expected):
    handle = open_process(0x100000 | 0x1000 | 1, False, pid)
    require(handle, "cannot open test daemon")
    try:
        size = wintypes.DWORD(32768)
        image = ctypes.create_unicode_buffer(size.value)
        require(query_image(handle, 0, image, ctypes.byref(size)), "cannot verify daemon image")
        require(os.path.samefile(image.value, expected), "unexpected daemon image")
        yield handle
    finally:
        close_handle(handle)


def ready_window(process):
    found = []

    @CALLBACK
    def inspect(window, _context):
        owner = wintypes.DWORD()
        window_pid(window, ctypes.byref(owner))
        if owner.value == process.pid:
            title = ctypes.create_unicode_buffer(512)
            window_text(window, title, len(title))
            if "已连接本地守护进程" in title.value or "Connected to the local daemon" in title.value:
                found.append(window)
        return True

    enum_windows(inspect, 0)
    return found[0] if found else None


def title(window):
    text = ctypes.create_unicode_buffer(512)
    window_text(window, text, len(text))
    return text.value


def invoke_menu(window, label):
    def locate(menu):
        for position in range(menu_count(menu)):
            nested = get_submenu(menu, position)
            if nested:
                found = locate(nested)
                if found is not None:
                    return found
            text = ctypes.create_unicode_buffer(512)
            menu_text(menu, position, text, len(text), 0x400)
            if label in text.value:
                identifier = menu_id(menu, position)
                require(identifier not in (0, 0xffffffff), "invalid native menu command")
                return identifier
        return None

    menu = get_menu(window)
    require(menu, "owned test window has no native lifecycle menu")
    identifier = locate(menu)
    require(identifier is not None, "expected native lifecycle action is absent")
    require(send_message(window, 0x0111, identifier, 0), "cannot invoke the owned native lifecycle menu")


def until(predicate, message, seconds=12):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        result = predicate()
        if result:
            return result
        time.sleep(0.08)
    raise RuntimeError(message)


def confirmation(process, parent):
    found = []

    @CALLBACK
    def inspect(window, _context):
        owner = wintypes.DWORD()
        window_pid(window, ctypes.byref(owner))
        if owner.value == process.pid and owner_window(window, 4) == parent and window_visible(window):
            class_name = ctypes.create_unicode_buffer(64)
            window_class(window, class_name, len(class_name))
            if class_name.value == "#32770" and "Confirm shutdown" in title(window):
                found.append(window)
        return True

    enum_windows(inspect, 0)
    return found[0] if found else None


def respond(process, window, accept, from_close=False):
    if from_close:
        require(send_message(window, 0x0010, 0, 0), "cannot close the owned test HWND")
    else:
        invoke_menu(window, "Stop all and exit")
    dialog = until(lambda: confirmation(process, window), "owned native stop confirmation did not appear")
    default_button = ctypes.c_size_t()
    require(send_timeout(dialog, 0x400, 0, 0, 2, 1000, ctypes.byref(default_button)),
            "cannot determine the native confirmation default")
    require(default_button.value == 0x534B0007, "the default native response must be No")
    identifier = 6 if accept else 7
    button = dialog_item(dialog, identifier)
    require(button and send_message(dialog, 0x0111, identifier, button), "cannot choose owned dialog response")
    until(lambda: confirmation(process, window) is None, "confirmation did not close")


def run(desktop, daemon, cli):
    with private_test_tree() as root:
        for source, name in [(desktop, "tsukimi-desktop.exe"), (daemon, "tsukimi-daemon.exe"), (cli, "tsukimi.exe")]:
            shutil.copyfile(source, root / name)
        data = root / "月见 data"
        discovered = None
        handle_context = contextlib.ExitStack()
        own_daemon = None
        try:
            for cycle in range(2):
                startup = subprocess.STARTUPINFO()
                startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
                startup.wShowWindow = 0
                with tempfile.TemporaryFile(dir=root) as log:
                    gui = subprocess.Popen([root / "tsukimi-desktop.exe", "--test-hidden", "--data-dir", data],
                                           stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                                           creationflags=subprocess.CREATE_NO_WINDOW, startupinfo=startup)
                    try:
                        deadline = time.monotonic() + 30
                        window = None
                        while time.monotonic() < deadline:
                            if (data / "discovery.json").exists() and own_daemon is None:
                                discovered = json.loads((data / "discovery.json").read_text())
                                own_daemon = handle_context.enter_context(
                                    daemon_handle(discovered["serverPid"], root / "tsukimi-daemon.exe"))
                            require(gui.poll() is None, "desktop exited before the shared SDK completed health")
                            window = ready_window(gui)
                            if window:
                                break
                            time.sleep(0.1)
                        require(window, "no WebView title acknowledging the real shared SDK request")
                        latest = json.loads((data / "discovery.json").read_text())
                        require(latest == discovered, "new GUI replaced daemon discovery identity")
                        if cycle == 0:
                            require(send_message(window, 0x0010, 0, 0), "cannot close owned test window")
                            hide_deadline = time.monotonic() + 8
                            while time.monotonic() < hide_deadline:
                                require(gui.poll() is None, "close unexpectedly exited instead of hiding to tray")
                                if "Hidden to tray" in title(window) and not window_visible(window):
                                    break
                                time.sleep(0.05)
                            require("Hidden to tray" in title(window) and not window_visible(window), "close did not confirm tray hiding")
                            require(wait(own_daemon, 0) == 258, "daemon stopped when window was hidden")
                            print(json.dumps({"cycle": 1, "real_webview_sdk_health": True, "close_hides_to_tray": True,
                                              "gui_continued": True, "daemon_continued": True, "visible_debug_window": False}), flush=True)
                            invoke_menu(window, "Exit GUI, keep daemon")
                            require(gui.wait(timeout=8) == 0, "explicit GUI-only exit did not complete normally")
                            require(wait(own_daemon, 0) == 258, "daemon exited with GUI-only menu action")
                        else:
                            print(json.dumps({"cycle": 2, "real_webview_sdk_health": True,
                                              "new_gui_attached_same_owner": True, "same_discovery": True}), flush=True)
                            respond(gui, window, accept=True)
                            require(gui.wait(timeout=125) == 0, "orderly stop did not finish before GUI exit")
                            require(wait(own_daemon, 5000) == 0, "daemon survived the explicit stop-all action")
                            require(not (data / "discovery.json").exists(), "orderly stop left an owner discovery record")
                            receipt = json.loads((data / "owner.shutdown.result.json").read_text("utf8"))
                            require(receipt == {"serverPid": discovered["serverPid"], "ownerGeneration": discovered["ownerGeneration"],
                                                "status": "succeeded", "errorCode": None},
                                    "desktop exit did not match the original owner's final shutdown success receipt")
                            print(json.dumps({"cycle": 2, "native_stop_all_menu": True, "native_confirm_default_no": True,
                                              "owner_shutdown_acknowledged": True,
                                              "discovery_removed": True, "daemon_exited": True, "gui_exit": 0,
                                              "same_generation_final_success_receipt": True}), flush=True)
                            continue
                        response = subprocess.check_output(
                            [root / "tsukimi.exe", "health", "--data-dir", data], timeout=8,
                            creationflags=subprocess.CREATE_NO_WINDOW)
                        require(json.loads(response)["status"] == 200, "CLI health failed after GUI exit")
                        print(json.dumps({"cycle": cycle + 1, "real_webview_sdk_health": True,
                                          "explicit_gui_exit": 0, "daemon_survived": True,
                                          "same_discovery": True, "cli_health": 200}), flush=True)
                    finally:
                        if gui.poll() is None:
                            gui.kill()
                            gui.wait(timeout=5)
        finally:
            if own_daemon is not None and wait(own_daemon, 0) == 258:
                require(terminate(own_daemon, 0), "cannot stop owned test daemon")
                require(wait(own_daemon, 5000) == 0, "test daemon did not exit")
            handle_context.close()
    print("private_test_tree_removed=true")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("desktop", type=Path)
    parser.add_argument("daemon", type=Path)
    parser.add_argument("cli", type=Path)
    args = parser.parse_args()
    run(*(path.resolve(strict=True) for path in (args.desktop, args.daemon, args.cli)))
