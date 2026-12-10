"""Exercise a closed Win32 window, a job-owned worker and a ConPTY child."""

import argparse
import contextlib
import ctypes
from ctypes import wintypes
from datetime import datetime, timezone
import json
import msvcrt
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
import time
import uuid


def bind(dll, name, result, *arguments):
    entry = getattr(dll, name)
    entry.argtypes = arguments
    entry.restype = result
    return entry


kernel = ctypes.WinDLL("kernel32", use_last_error=True)
user = ctypes.WinDLL("user32", use_last_error=True)
open_process = bind(kernel, "OpenProcess", wintypes.HANDLE, wintypes.DWORD, wintypes.BOOL, wintypes.DWORD)
close_handle = bind(kernel, "CloseHandle", wintypes.BOOL, wintypes.HANDLE)
wait_handle = bind(kernel, "WaitForSingleObject", wintypes.DWORD, wintypes.HANDLE, wintypes.DWORD)
exit_code = bind(kernel, "GetExitCodeProcess", wintypes.BOOL, wintypes.HANDLE, ctypes.POINTER(wintypes.DWORD))
terminate = bind(kernel, "TerminateProcess", wintypes.BOOL, wintypes.HANDLE, wintypes.UINT)
query_image = bind(kernel, "QueryFullProcessImageNameW", wintypes.BOOL, wintypes.HANDLE, wintypes.DWORD,
                   wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD))
pipe_server = bind(kernel, "GetNamedPipeServerProcessId", wintypes.BOOL, wintypes.HANDLE, ctypes.POINTER(wintypes.DWORD))
create_window = bind(user, "CreateWindowExW", wintypes.HWND, wintypes.DWORD, wintypes.LPCWSTR, wintypes.LPCWSTR,
                     wintypes.DWORD, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wintypes.HWND,
                     wintypes.HMENU, wintypes.HINSTANCE, wintypes.LPVOID)
send_message = bind(user, "SendMessageW", wintypes.LPARAM, wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM)
is_window = bind(user, "IsWindow", wintypes.BOOL, wintypes.HWND)

WAIT_TIMEOUT = 258
SCRIPT = Path(__file__).resolve()
HIDDEN = subprocess.CREATE_NO_WINDOW


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def wincheck(result):
    if not result:
        raise ctypes.WinError(ctypes.get_last_error())
    return result


@contextlib.contextmanager
def verified_process(pid, executable, can_terminate=False):
    handle = wincheck(open_process(0x100000 | 0x1000 | int(can_terminate), False, pid))
    try:
        length = wintypes.DWORD(32768)
        path = ctypes.create_unicode_buffer(length.value)
        wincheck(query_image(handle, 0, path, ctypes.byref(length)))
        require(os.path.samefile(path.value, executable), "unexpected process image for recorded PID")
        yield handle
    finally:
        wincheck(close_handle(handle))


def await_exit(handle):
    require(wait_handle(handle, 5000) == 0, "managed process did not exit in five seconds")
    code = wintypes.DWORD()
    wincheck(exit_code(handle, ctypes.byref(code)))
    return code.value


def request(nonce, server_pid, operation):
    require(uuid.UUID(hex=nonce).hex == nonce and operation in (b"S", b"Q"), "invalid probe request")
    name = rf"\\.\pipe\tsukimi-phase00-{nonce}"
    deadline = time.monotonic() + 6
    while True:
        try:
            channel = open(name, "r+b", buffering=0)
            break
        except OSError as error:
            if error.winerror not in (2, 231) and error.errno != 2:
                raise
            if time.monotonic() >= deadline:
                raise TimeoutError("private pipe did not become available") from error
            time.sleep(0.025)
    with channel:
        owner = wintypes.DWORD()
        wincheck(pipe_server(msvcrt.get_osfhandle(channel.fileno()), ctypes.byref(owner)))
        require(owner.value == server_pid, "unexpected named pipe server PID")
        channel.write(operation)
        response = bytearray()
        while len(response) < 128:
            byte = channel.read(1)
            if byte == b"\n":
                return response.decode("ascii")
            require(bool(byte), "pipe closed before response")
            response.extend(byte)
        raise ValueError("response exceeds the probe protocol limit")


def window_client(executable, nonce, ready_file):
    window = wincheck(create_window(0, "STATIC", "Tsukimi Phase 00", 0x00CF0000,
                                    0, 0, 200, 80, None, None, None, None))
    daemon = None
    release_daemon = False
    try:
        with ready_file.with_suffix(".log").open("wb") as log:
            daemon = subprocess.Popen([executable, "daemon", nonce], cwd=executable.parent,
                                      stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                                      creationflags=HIDDEN)
        status = request(nonce, daemon.pid, b"S").split()
        require(len(status) == 3 and status[:2] == ["v1", str(daemon.pid)], "invalid daemon handshake")
        temporary = ready_file.with_suffix(".pending")
        temporary.write_text(json.dumps([daemon.pid, int(status[2])]), encoding="ascii")
        temporary.replace(ready_file)
        require(sys.stdin.readline().strip() == "close", "controller closed before handoff")
        send_message(window, 0x0010, 0, 0)
        require(not is_window(window), "window survived WM_CLOSE")
        release_daemon = True
        print("window_created=true wm_close_destroyed=true")
    finally:
        if is_window(window):
            send_message(window, 0x0010, 0, 0)
        if daemon and not release_daemon and daemon.poll() is None:
            daemon.kill()
            daemon.wait(timeout=5)


def fresh_client(nonce, pid, operation):
    return subprocess.check_output([sys.executable, SCRIPT, "client", nonce, str(pid), operation],
                                   text=True, timeout=9, creationflags=HIDDEN).strip()


def lifecycle(executable, crash):
    nonce = uuid.uuid4().hex
    ready_file = executable.parent / f"{nonce}.json"
    gui = subprocess.Popen([sys.executable, SCRIPT, "window", executable, nonce, ready_file],
                           stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                           text=True, creationflags=HIDDEN)
    try:
        deadline = time.monotonic() + 10
        while not ready_file.exists():
            if gui.poll() is not None or time.monotonic() >= deadline:
                raise RuntimeError("GUI failed before handoff")
            time.sleep(0.025)
        daemon_pid, worker_pid = json.loads(ready_file.read_text(encoding="ascii"))
        with (verified_process(daemon_pid, executable, can_terminate=True) as daemon,
              verified_process(worker_pid, executable) as worker):
            try:
                ui_output, _ = gui.communicate("close\n", timeout=5)
                require(gui.returncode == 0 and "wm_close_destroyed=true" in ui_output, ui_output)
                require(wait_handle(daemon, 0) == wait_handle(worker, 0) == WAIT_TIMEOUT,
                        "daemon or worker terminated after closing the window")
                require(fresh_client(nonce, daemon_pid, "S") == f"v1 {daemon_pid} {worker_pid}",
                        "reconnection reached a different instance")
                print(f"gui_pid={gui.pid} daemon_pid={daemon_pid} worker_pid={worker_pid} "
                      "wm_close_destroyed=true gui_exit=0 reconnected_same_processes=true")
                started = time.monotonic()
                if crash:
                    wincheck(terminate(daemon, 79))
                else:
                    require(fresh_client(nonce, daemon_pid, "Q") == "stopped", "cooperative shutdown failed")
                daemon_exit = await_exit(daemon)
                worker_exit = await_exit(worker)
                require(daemon_exit == (79 if crash else 0), "unexpected daemon exit code")
                if not crash:
                    require(worker_exit == 0, "worker exited unsuccessfully")
                elapsed = round((time.monotonic() - started) * 1000)
                print(f"mode={'crash' if crash else 'stop'} daemon_exit={daemon_exit} "
                      f"worker_exit={worker_exit} both_handles_signalled_ms={elapsed}")
            finally:
                if wait_handle(daemon, 0) == WAIT_TIMEOUT:
                    wincheck(terminate(daemon, 80))
                    await_exit(daemon)
                await_exit(worker)
    finally:
        if gui.poll() is None:
            gui.kill()
            gui.wait(timeout=5)
        if not ready_file.exists() and gui.stdout:
            print(gui.stdout.read().strip())
        log_path = ready_file.with_suffix(".log")
        if log_path.exists():
            print(log_path.read_text(encoding="utf-8").strip())


def suite(executable):
    print(f"utc={datetime.now(timezone.utc).isoformat(timespec='seconds')} "
          f"windows={platform.version()} arch={platform.machine()} python={platform.python_version()}")
    with tempfile.TemporaryDirectory(prefix="tsukimi-phase00-win-") as root:
        working = Path(root) / "月见 空间"
        working.mkdir()
        copy = working / "probe.exe"
        shutil.copyfile(executable.resolve(strict=True), copy)
        lifecycle(copy, crash=False)
        lifecycle(copy, crash=True)
        result = subprocess.run([copy, "conpty"], cwd=working, timeout=12, creationflags=HIDDEN,
                                capture_output=True, encoding="utf-8")
        if result.returncode:
            raise RuntimeError(result.stderr.strip())
        print(result.stdout.strip())
    print("private_directory_removed=true")


def verify():
    manifest = SCRIPT.with_name("Cargo.toml")
    with tempfile.TemporaryDirectory(prefix="tsukimi-phase00-win-build-") as target:
        for tool in ("rustc", "cargo"):
            subprocess.run([tool, "--version"], check=True, timeout=10)
        fmt = ["cargo", "fmt", "--manifest-path", manifest, "--all", "--", "--check"]
        print("cargo fmt --all -- --check", flush=True)
        subprocess.run(fmt, check=True, timeout=60)
        for action in ("clippy", "test", "build"):
            options = ["--locked", "--offline", "--target-dir", target]
            if action in ("clippy", "test"):
                options += ["--all-targets", "--all-features"]
            if action == "clippy":
                options += ["--", "-D", "warnings"]
            print(f"cargo {action} {' '.join(options).replace(target, '<temporary-target>')}", flush=True)
            subprocess.run(["cargo", action, "--manifest-path", manifest, *options], check=True, timeout=180)
        suite(Path(target) / "debug" / "tsukimi-win32-probe.exe")
    print("build_directory_removed=true")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="mode", required=True)
    modes.add_parser("suite").add_argument("executable", type=Path)
    modes.add_parser("verify")
    window_parser = modes.add_parser("window")
    window_parser.add_argument("executable", type=Path)
    window_parser.add_argument("nonce")
    window_parser.add_argument("ready_file", type=Path)
    client = modes.add_parser("client")
    client.add_argument("nonce")
    client.add_argument("pid", type=int)
    client.add_argument("operation", choices=("S", "Q"))
    args = parser.parse_args()
    if args.mode == "verify":
        verify()
    elif args.mode == "suite":
        suite(args.executable)
    elif args.mode == "window":
        window_client(args.executable, args.nonce, args.ready_file)
    else:
        print(request(args.nonce, args.pid, args.operation.encode("ascii")))
