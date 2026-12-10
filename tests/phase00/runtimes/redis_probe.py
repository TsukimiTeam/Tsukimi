"""Exercise a pinned portable Redis build on Windows x64 using disposable data."""

import argparse
import ctypes
from ctypes import wintypes
import datetime as dt
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import platform
import re
import secrets
import shutil
import socket
import subprocess
import tempfile
import time
import zipfile


PACKAGE = "Redis-8.12.1-Windows-x64-msys2"
DIGEST = "4483fe095a9c72f1f2cded83e219a35e24d54edd2b5e36b25474823b5ba92723"
ARCHIVE_BYTES = 16_071_001
LIBRARIES = (
    "msys-2.0.dll", "msys-crypto-4.dll", "msys-gcc_s-seh-1.dll",
    "msys-ssl-4.dll", "msys-stdc++-6.dll",
)


def emit(check, **observed):
    print(json.dumps({"check": check, **observed}, ensure_ascii=True), flush=True)


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def unpack(archive, binary_dir):
    with archive.open("rb") as source:
        snapshot = source.read(ARCHIVE_BYTES + 1)
    require(len(snapshot) == ARCHIVE_BYTES, "Unexpected Redis ZIP length")
    digest = hashlib.sha256(snapshot).hexdigest()
    require(digest == DIGEST, "Redis ZIP checksum mismatch")
    with io.BytesIO(snapshot) as content, zipfile.ZipFile(content) as package:
        require(len(package.infolist()) < 64, "Unexpected ZIP member count")
        for member in ("redis-server.exe", *LIBRARIES):
            info = package.getinfo(f"{PACKAGE}/{member}")
            require(info.file_size < 32 * 1024 * 1024, "Oversize ZIP member")
            with package.open(info) as source, (binary_dir / member).open("xb") as target:
                shutil.copyfileobj(source, target)
        emit("verified-archive", sha256=digest, bytes=len(snapshot), extraction_source="verified-memory-snapshot",
             members=len(package.infolist()), extracted=sorted(item.name for item in binary_dir.iterdir()))


def loaded_modules(pid):
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    psapi = ctypes.WinDLL("psapi", use_last_error=True)
    kernel.OpenProcess.argtypes = (wintypes.DWORD, wintypes.BOOL, wintypes.DWORD)
    kernel.OpenProcess.restype = wintypes.HANDLE
    kernel.CloseHandle.argtypes = (wintypes.HANDLE,)
    psapi.EnumProcessModulesEx.argtypes = (
        wintypes.HANDLE, ctypes.POINTER(wintypes.HMODULE), wintypes.DWORD,
        ctypes.POINTER(wintypes.DWORD), wintypes.DWORD,
    )
    psapi.GetModuleBaseNameW.argtypes = (
        wintypes.HANDLE, wintypes.HMODULE, wintypes.LPWSTR, wintypes.DWORD,
    )
    handle = kernel.OpenProcess(0x410, False, pid)
    if not handle:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        modules = (wintypes.HMODULE * 512)()
        used = wintypes.DWORD()
        if not psapi.EnumProcessModulesEx(handle, modules, ctypes.sizeof(modules), ctypes.byref(used), 3):
            raise ctypes.WinError(ctypes.get_last_error())
        require(used.value <= ctypes.sizeof(modules), "Module snapshot overflow")
        names = []
        for module in modules[:used.value // ctypes.sizeof(wintypes.HMODULE)]:
            buffer = ctypes.create_unicode_buffer(512)
            if not psapi.GetModuleBaseNameW(handle, module, buffer, len(buffer)):
                raise ctypes.WinError(ctypes.get_last_error())
            names.append(buffer.value.casefold())
        return sorted(names)
    finally:
        kernel.CloseHandle(handle)


def read_reply(reader):
    line = reader.readline(8192)
    if not line:
        return None
    require(line.endswith(b"\r\n"), "Malformed response")
    kind, content = line[:1], line[1:-2]
    if kind in (b"+", b"-", b":"):
        return kind + content
    length = int(content)
    require(0 <= length <= 8192, "Unexpected RESP length")
    if kind == b"*":
        return [read_reply(reader) for _ in range(length)]
    require(kind == b"$", "Unsupported RESP type")
    value = reader.read(length)
    require(len(value) == length and reader.read(2) == b"\r\n", "Incomplete RESP bulk string")
    return value


def request(connection, reader, *args):
    words = [arg.encode("utf-8") for arg in args]
    payload = b"".join(b"$%d\r\n" % len(word) + word + b"\r\n" for word in words)
    connection.sendall(b"*%d\r\n" % len(words) + payload)
    return read_reply(reader)


def connect_child(process, port):
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        require(process.poll() is None, f"Redis exited before readiness ({process.returncode})")
        try:
            return socket.create_connection(("127.0.0.1", port), timeout=1)
        except OSError:
            time.sleep(0.1)
    raise TimeoutError("Redis loopback readiness deadline exceeded")


def flow_owners(connection):
    class TcpRow(ctypes.Structure):
        _fields_ = [(name, wintypes.DWORD) for name in
                    ("state", "local_address", "local_port", "remote_address", "remote_port", "pid")]

    query = ctypes.WinDLL("iphlpapi", use_last_error=True).GetExtendedTcpTable
    query.argtypes = (ctypes.c_void_p, ctypes.POINTER(wintypes.DWORD), wintypes.BOOL,
                      wintypes.ULONG, wintypes.ULONG, wintypes.ULONG)
    query.restype = wintypes.DWORD
    size = wintypes.DWORD()
    result = query(None, ctypes.byref(size), False, socket.AF_INET, 5, 0)
    require(result == 122, "Unable to size Windows TCP owner table")
    for _ in range(4):
        require(0 < size.value <= 16 * 1024 * 1024, "TCP table outside safety limit")
        buffer = ctypes.create_string_buffer(size.value)
        result = query(buffer, ctypes.byref(size), False, socket.AF_INET, 5, 0)
        if result != 122:
            break
    require(result == 0, f"Could not read TCP owner table ({result})")
    count = wintypes.DWORD.from_buffer(buffer).value
    start = ctypes.sizeof(wintypes.DWORD)
    require(start + count * ctypes.sizeof(TcpRow) <= len(buffer), "Invalid TCP table length")
    remote_address, remote_port = connection.getpeername()
    local_address, local_port = connection.getsockname()
    server_address = int.from_bytes(socket.inet_aton(remote_address), "little")
    client_address = int.from_bytes(socket.inet_aton(local_address), "little")
    rows = (TcpRow * count).from_buffer(buffer, start)
    return {row.pid for row in rows
            if (row.state, row.local_address, row.remote_address, row.local_port, row.remote_port)
            == (5, server_address, client_address, socket.htons(remote_port), socket.htons(local_port))}


def verify_flow(process, connection, timeout=2):
    deadline = time.monotonic() + timeout
    while process.poll() is None and time.monotonic() < deadline:
        owners = flow_owners(connection)
        if owners:
            require(owners == {process.pid}, "Connected TCP flow does not belong to the Redis child")
            return
        time.sleep(0.05)
    raise RuntimeError("Could not attest the connected TCP flow to the live Redis child")


def canonical_windows_path(reported, portable_root):
    if re.fullmatch(r"[A-Za-z]:/.*", reported):
        return Path(reported).resolve(strict=True)
    posix = re.fullmatch(r"/(?:cygdrive/)?([A-Za-z])/(.+)", reported)
    if posix:
        return Path(f"{posix[1]}:/{posix[2]}").resolve(strict=True)
    parts = PurePosixPath(reported).parts
    require(parts and parts[0] == "/" and all(part not in ("", ".", "..") and not any(
        delimiter in part for delimiter in ("\\", ":")) for part in parts[1:]), "Invalid MSYS mounted path")
    return portable_root.joinpath(*parts[1:]).resolve(strict=True)


def run_cycle(cycle, executable, workspace, data_dir, value):
    with socket.socket() as reservation:
        reservation.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
        reservation.bind(("127.0.0.1", 0))
        port = reservation.getsockname()[1]
    password = secrets.token_hex(32)
    config_dir = "./" + data_dir.name if cycle == 1 else data_dir.as_posix()
    marker_name = f"phase00-{secrets.token_hex(16)}.conf"
    marker_timeout = str(120 + secrets.randbelow(32000))
    with (data_dir / marker_name).open("x", encoding="ascii") as marker:
        marker.write(f"timeout {marker_timeout}\n")
    config = "\n".join((
        "bind 127.0.0.1", f"port {port}", "protected-mode yes", "daemonize no",
        f"requirepass {password}", f'dir "{config_dir}"', f"include {marker_name}", "dbfilename probe.rdb",
        'save ""', "appendonly no", 'logfile ""', "",
    ))
    environment = {key: os.environ[key] for key in ("SystemRoot", "SystemDrive", "TEMP", "TMP", "WINDIR")
                   if key in os.environ}
    environment.update(PATH=str(Path(os.environ["SystemRoot"]) / "System32"), LANG="C.UTF-8", LC_ALL="C.UTF-8")
    with tempfile.TemporaryFile(mode="w+b", dir=workspace) as logfile:
        process = subprocess.Popen(
            [executable, "-"], cwd=workspace, env=environment, stdin=subprocess.PIPE,
            stdout=logfile, stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW,
        )
        try:
            process.stdin.write(config.encode("utf-8"))
            process.stdin.close()
            with connect_child(process, port) as connection, connection.makefile("rb") as reader:
                connection.settimeout(5)
                verify_flow(process, connection)
                emit("tcp-owner", cycle=cycle, established_server_pid=process.pid, matches_live_child=True)
                denied = request(connection, reader, "PING")
                require(isinstance(denied, bytes) and denied.startswith(b"-NOAUTH"), "Unauthenticated PING accepted")
                require(request(connection, reader, "AUTH", password) == b"+OK", "Authentication failed")
                require(request(connection, reader, "PING") == b"+PONG", "PING failed")
                version = request(connection, reader, "INFO", "server")
                require(b"redis_version:8.12.1\r\n" in version, "Unexpected server version")
                actual_dir = request(connection, reader, "CONFIG", "GET", "dir")
                require(isinstance(actual_dir, list) and len(actual_dir) == 2 and actual_dir[0] == b"dir",
                        "Unexpected CONFIG GET response")
                path = actual_dir[1].decode("utf-8")
                require(canonical_windows_path(path, workspace.parent) == data_dir.resolve(strict=True),
                        "Redis directory is not our private canonical data directory")
                require(request(connection, reader, "CONFIG", "GET", "timeout") == [b"timeout", marker_timeout.encode()],
                        "Redis did not read the private directory marker")
                path_style = "drive" if path[1:3] == ":/" else "posix" if path.startswith("/") else "other"
                emit("authenticated-foreground", cycle=cycle, version="8.12.1", unauthenticated=denied.decode(),
                     ping="PONG", config_input="relative" if cycle == 1 else "drive-forward-slashes",
                     reported_path_style=path_style, reported_basename=data_dir.name, canonical_directory_matches=True,
                     private_directory_marker_matches=True)
                names = loaded_modules(process.pid)
                managed = sorted(set(names) & {"clr.dll", "coreclr.dll", "mscoree.dll", "hostfxr.dll", "hostpolicy.dll"})
                require("msys-2.0.dll" in names and not managed, "Unexpected native/module snapshot")
                emit("loaded-modules", cycle=cycle, msys=[name for name in names if name.startswith("msys-")],
                     dotnet_host_or_clr=managed)
                if cycle == 1:
                    require(request(connection, reader, "SET", "phase00:roundtrip", value) == b"+OK", "SET failed")
                    emit("set", reply="OK")
                require(request(connection, reader, "GET", "phase00:roundtrip") == value.encode("utf-8"), "GET mismatch")
                emit("get", cycle=cycle, matched_generated_unicode_value=True)
                require(request(connection, reader, "SHUTDOWN", "SAVE") is None, "SHUTDOWN SAVE did not close connection")
            require(process.wait(timeout=10) == 0, f"Unexpected Redis exit code {process.returncode}")
            snapshot = data_dir / "probe.rdb"
            with snapshot.open("rb") as saved:
                require(saved.read(5) == b"REDIS", "Missing RDB signature")
            emit("graceful-stop", cycle=cycle, exit_code=process.returncode, rdb_bytes=snapshot.stat().st_size)
        finally:
            if not process.stdin.closed:
                process.stdin.close()
            if process.poll() is None:
                process.kill()
                process.wait(timeout=10)
            logfile.seek(0)
            output = logfile.read(16384).decode("utf-8", errors="replace")
            lines = [line for line in output.splitlines() if any(marker in line for marker in
                     ("Ready to accept connections", "DB saved on disk", "DB loaded from disk", "User requested shutdown"))]
            emit("redis-log-excerpts", cycle=cycle, lines=lines)
            if process.returncode or not lines:
                redacted = output.replace(password, "[redacted]").replace(str(workspace), "[temp]")
                emit("redis-diagnostic", lines=redacted.splitlines()[-8:])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    require(os.name == "nt" and platform.machine().upper() in {"AMD64", "X86_64"}, "Windows x64 required")
    emit("host", date=dt.datetime.now().astimezone().isoformat(timespec="seconds"),
         os=platform.platform(), python=platform.python_version(),
         token_has_enabled_administrators_sid=bool(ctypes.windll.shell32.IsUserAnAdmin()))
    with tempfile.TemporaryDirectory(prefix="tsukimi-redis-") as temp_dir:
        workspace = Path(temp_dir) / "月见 验证"
        binary_dir = workspace / "程序"
        binary_dir.mkdir(parents=True)
        data_dir = workspace / "持久化 数据"
        data_dir.mkdir()
        unpack(args.archive, binary_dir)
        value = "月见-" + secrets.token_hex(12)
        for cycle in (1, 2):
            run_cycle(cycle, binary_dir / "redis-server.exe", workspace, data_dir, value)
    emit("completed", generated_temp_tree_removed=not Path(temp_dir).exists())


if __name__ == "__main__":
    main()
