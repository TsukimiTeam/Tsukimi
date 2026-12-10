import argparse
import json
import os
import platform
import re
import secrets
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path


def expect_equal(actual, expected):
    if actual != expected:
        raise ValueError("unexpected database response (values withheld)")


def command(client, *parts):
    encoded = [part.encode() for part in parts]
    client.write(f"*{len(parts)}\r\n".encode() + b"".join(
        f"${len(value)}\r\n".encode() + value + b"\r\n" for value in encoded))
    client.flush()
    line = client.readline(1024)
    if line.startswith(b"$"):
        size = int(line[1:-2])
        if not 0 <= size <= 1024:
            raise ValueError("unexpected bulk reply size")
        bulk = client.read(size)
        expect_equal(client.read(2), b"\r\n")
        return bulk
    return line.rstrip(b"\r\n")


def capture_log(stream, tail):
    with stream:
        while chunk := stream.read(4096):
            tail.extend(chunk)
            if len(tail) > 16384:
                del tail[:-16384]


def safe_excerpt(tail, replacements):
    text = tail.decode("utf-8", errors="replace")
    lines = text.splitlines()
    if len(tail) >= 16384:
        lines = lines[1:]
    lines = [line for line in lines if not re.search(r"requirepass|masterauth|password|secret", line, re.I)]
    text = "\n".join(lines)
    for value, label in replacements:
        text = text.replace(value, label)
    return text[-2048:]


def database_check(binary):
    nonce = secrets.token_hex(32)
    value = "月见-" + secrets.token_hex(12)
    with tempfile.TemporaryDirectory(prefix="tsuki-v-", dir="/tmp") as directory:
        root = Path(directory)
        root.chmod(0o700)
        config = root / "probe.conf"
        with os.fdopen(os.open(config, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w", encoding="ascii") as output:
            output.write(f'port 0\nunixsocket probe.sock\nunixsocketperm 600\nrequirepass {nonce}\n'
                         'daemonize no\nsave ""\nprotected-mode yes\ndbfilename probe.rdb\n')
        for cycle in range(2):
            with subprocess.Popen([binary, config.name], cwd=root, stdin=subprocess.DEVNULL,
                                  stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as server:
                tail = bytearray()
                reader = threading.Thread(target=capture_log, args=(server.stdout, tail), daemon=True)
                reader.start()
                failed = False
                try:
                    deadline = time.monotonic() + 8
                    while True:
                        connection = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                        connection.settimeout(2)
                        try:
                            connection.connect(str(root / "probe.sock"))
                            break
                        except (FileNotFoundError, ConnectionRefusedError):
                            connection.close()
                            if server.poll() is not None or time.monotonic() >= deadline:
                                raise RuntimeError("private Valkey socket not ready")
                            time.sleep(0.05)
                    with connection, connection.makefile("rwb") as client:
                        if not command(client, "PING").startswith(b"-NOAUTH"):
                            raise RuntimeError("server did not enforce authentication")
                        expect_equal(command(client, "AUTH", nonce), b"+OK")
                        expect_equal(command(client, "PING"), b"+PONG")
                        if cycle == 0:
                            expect_equal(command(client, "SET", "phase00", value), b"+OK")
                        expect_equal(command(client, "GET", "phase00"), value.encode())
                        expect_equal(command(client, "SHUTDOWN", "SAVE"), b"")
                    expect_equal(server.wait(timeout=8), 0)
                    if not (root / "probe.rdb").is_file():
                        raise RuntimeError("no RDB after successful shutdown")
                except Exception:
                    failed = True
                    raise
                finally:
                    exit_before_cleanup = server.poll()
                    if exit_before_cleanup is None:
                        server.kill()
                        server.wait(timeout=5)
                    reader.join(timeout=2)
                    if failed:
                        replacements = ((nonce, "<redacted>"), (value, "<redacted>"),
                                        (str(root), "<temporary-root>"), (str(Path.home()), "<user-home>"))
                        excerpt = safe_excerpt(tail, replacements) if not reader.is_alive() else ""
                        print(json.dumps({"cycle": cycle + 1, "exit_before_cleanup": exit_before_cleanup,
                                          "exit_after_cleanup": server.returncode,
                                          "log_tail": excerpt}, ensure_ascii=True), file=sys.stderr)
        print("two owned Unix-socket processes; unauthenticated=NOAUTH auth_ping=PONG persistent_get=match")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Native runner smoke check; never installs a database or a service.")
    parser.add_argument("--valkey", required=True, type=Path, help="absolute path to an approved valkey-server")
    args = parser.parse_args()
    if platform.system() not in {"Linux", "Darwin"} or os.geteuid() == 0:
        raise SystemExit("run as a non-root native Linux/macOS user")
    if not args.valkey.is_absolute() or args.valkey.name != "valkey-server" or not args.valkey.is_file():
        raise SystemExit("expected an existing, approved absolute valkey-server path")
    binary = str(args.valkey.resolve(strict=True))
    print(platform.system(), platform.release(), platform.machine(), platform.libc_ver(), flush=True)
    version = subprocess.run([binary, "--version"], check=True, capture_output=True, text=True, timeout=5)
    print(version.stdout.strip(), flush=True)
    viewer = shutil.which("readelf" if platform.system() == "Linux" else "otool")
    if viewer:
        subprocess.run([viewer, "-d" if platform.system() == "Linux" else "-L", binary], check=True, timeout=10)
    database_check(binary)
