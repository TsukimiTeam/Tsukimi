"""Verify same-version, Windows-only Redis AOF replay in an isolated fixture."""

import argparse
from contextlib import contextmanager
import importlib.util
import os
from pathlib import Path
import platform
import re
import secrets
import socket
import stat
import subprocess
import tempfile


VERSION = b"8.12.1"
MANIFEST_ENTRY = re.compile(
    r"file (appendonly\.aof\.[1-9][0-9]*\.(?:base|incr)\.aof) seq [1-9][0-9]*"
    r" type ([bi])(?: startoffset (-?[0-9]{1,20}))?"
)


def load_archive_probe():
    script = Path(__file__).resolve().parents[1] / "phase00" / "runtimes" / "redis_probe.py"
    spec = importlib.util.spec_from_file_location("phase00_redis_probe", script)
    if spec is None or spec.loader is None:
        raise RuntimeError("The reviewed Phase 00 Redis archive probe is unavailable")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def command(probe, connection, reader, *parts):
    data = b"".join(b"$%d\r\n" % len(part) + part + b"\r\n" for part in parts)
    connection.sendall(b"*%d\r\n" % len(parts) + data)
    return probe.read_reply(reader)


def info_fields(probe, connection, reader, section):
    response = command(probe, connection, reader, b"INFO", section)
    probe.require(isinstance(response, bytes), "Unexpected Redis INFO reply")
    return dict(line.split(b":", 1) for line in response.splitlines()
                if b":" in line and not line.startswith(b"#"))


@contextmanager
def server(probe, binary, workspace, data, cycle):
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as reservation:
        reservation.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
        reservation.bind(("127.0.0.1", 0))
        port = reservation.getsockname()[1]
    credential = secrets.token_bytes(32).hex()
    config = "\n".join((
        "bind 127.0.0.1", f"port {port}", "protected-mode yes", "daemonize no",
        f"requirepass {credential}", f'dir "./{data.name}"', "dbfilename probe.rdb",
        'save ""', "appendonly yes", "appendfsync always", "appenddirname appendonlydir",
        "aof-use-rdb-preamble no", "aof-load-truncated no", "auto-aof-rewrite-percentage 0", "",
    ))
    environment = {key: os.environ[key] for key in ("SystemRoot", "SystemDrive", "WINDIR") if key in os.environ}
    environment.update(PATH=str(Path(os.environ["SystemRoot"]) / "System32"),
                       TEMP=str(workspace), TMP=str(workspace), LANG="C.UTF-8", LC_ALL="C.UTF-8")
    process = subprocess.Popen(
        [binary, "-"], cwd=workspace, env=environment, stdin=subprocess.PIPE,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=subprocess.CREATE_NO_WINDOW,
    )
    try:
        with process.stdin as input_stream:
            input_stream.write(config.encode("utf-8"))
        with probe.connect_child(process, port) as connection, connection.makefile("rb") as reader:
            connection.settimeout(5)
            probe.verify_flow(process, connection)
            unauthenticated = command(probe, connection, reader, b"PING")
            probe.require(isinstance(unauthenticated, bytes) and unauthenticated.startswith(b"-NOAUTH"),
                          "Redis accepted unauthenticated traffic")
            probe.require(command(probe, connection, reader, b"AUTH", credential.encode("ascii")) == b"+OK",
                          "Redis authentication failed")
            actual = info_fields(probe, connection, reader, b"server").get(b"redis_version")
            probe.require(actual == VERSION, "Redis version differs from the pinned AOF fixture version")
            persistence = info_fields(probe, connection, reader, b"persistence")
            probe.require(persistence.get(b"aof_enabled") == b"1", "Redis did not enable AOF")
            for setting, expected in ((b"save", b""), (b"appendfsync", b"always"),
                                      (b"aof-use-rdb-preamble", b"no"), (b"aof-load-truncated", b"no")):
                probe.require(command(probe, connection, reader, b"CONFIG", b"GET", setting) == [setting, expected],
                              "Redis persistence options differ from the fixture settings")
            directory = command(probe, connection, reader, b"CONFIG", b"GET", b"dir")
            probe.require(isinstance(directory, list) and len(directory) == 2 and directory[0] == b"dir",
                          "Redis did not report its data directory")
            probe.require(probe.canonical_windows_path(directory[1].decode("utf-8"), workspace.parent) == data,
                          "Redis is not using the private fixture directory")
            probe.emit("aof-server", cycle=cycle, version=actual.decode(), loopback_owner_verified=True,
                       auth_required=True, rdb_snapshots_disabled=True, appendfsync="always", rdb_preamble=False)
            yield process, connection, reader
    finally:
        if process.poll() is None:
            process.kill()
            process.wait(timeout=10)


def aof_artifacts(probe, data):
    probe.require(not any(data.rglob("*.rdb")), "An RDB file would make the AOF replay evidence ambiguous")
    root = data / "appendonlydir"

    def regular(path):
        metadata = path.lstat()
        probe.require(stat.S_ISREG(metadata.st_mode)
                      and not metadata.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT,
                      "An AOF artifact is not a regular, unlinked fixture file")
        return metadata.st_size

    manifest = root / "appendonly.aof.manifest"
    probe.require(0 < regular(manifest) < 4096, "Invalid AOF manifest size")
    entries = [MANIFEST_ENTRY.fullmatch(line) for line in manifest.read_text(encoding="ascii").splitlines()]
    probe.require(len(entries) == 2 and all(entries), "Unexpected AOF manifest entries")
    segments = {}
    for entry in entries:
        name, kind, start_offset = entry.groups()
        incremental = kind == "i"
        probe.require(name.endswith(".incr.aof" if incremental else ".base.aof")
                      and incremental == (start_offset is not None), "AOF segment metadata is inconsistent")
        segments[kind] = regular(root / name)
    probe.require(set(segments) == {"b", "i"} and segments["i"] > 0, "AOF incremental segment is missing or empty")
    probe.emit("aof-artifacts", format="multipart-resp", rdb_files=0, base_bytes=segments["b"],
               incremental_bytes=segments["i"], manifest_bytes=regular(manifest))


def exercise(probe, binary, workspace, data):
    key = b"phase06:aof:binary\x00\xff\r\n"
    value = b"\x00\xff\r\n" + secrets.token_bytes(32)
    deleted = b"phase06:aof:deleted"
    with server(probe, binary, workspace, data, 1) as (child, connection, reader):
        probe.require(command(probe, connection, reader, b"SELECT", b"2") == b"+OK", "DB selection failed")
        probe.require(command(probe, connection, reader, b"SET", key, value) == b"+OK", "Binary SET failed")
        probe.require(command(probe, connection, reader, b"SET", deleted, b"fixture") == b"+OK", "Fixture SET failed")
        probe.require(command(probe, connection, reader, b"DEL", deleted) == b":1", "Fixture DEL failed")
        probe.require(command(probe, connection, reader, b"WAITAOF", b"1", b"0", b"3000") == [b":1", b":0"],
                      "Redis did not acknowledge local AOF fsync")
        probe.require(child.poll() is None, "Redis exited before the forced-stop fixture step")
        child.kill()
        probe.require(child.wait(timeout=10) != 0, "The fixture did not verify forced child termination")
        probe.emit("aof-commit", aof_local_fsync_confirmed=True, forced_owned_child_exit=child.returncode)

    aof_artifacts(probe, data)
    with server(probe, binary, workspace, data, 2) as (child, connection, reader):
        probe.require(command(probe, connection, reader, b"EXISTS", key) == b":0", "Key was restored in the wrong DB")
        probe.require(command(probe, connection, reader, b"SELECT", b"2") == b"+OK", "DB selection failed")
        probe.require(command(probe, connection, reader, b"GET", key) == value, "AOF replay changed or lost binary data")
        probe.require(command(probe, connection, reader, b"EXISTS", deleted) == b":0", "AOF replay lost the deletion")
        probe.require(command(probe, connection, reader, b"DBSIZE") == b":1", "Replay produced an unexpected key count")
        probe.require(command(probe, connection, reader, b"SHUTDOWN", b"NOSAVE") is None,
                      "SHUTDOWN NOSAVE did not close the test connection")
        probe.require(child.wait(timeout=10) == 0, "Redis did not shut down cleanly after replay")
        probe.require(not any(data.rglob("*.rdb")), "An RDB file appeared during replay")
        probe.emit("aof-replay", version=VERSION.decode(), logical_database=2, binary_value_bytes=len(value),
                   restored_exact=True, deletion_replayed=True, absent_from_db0=True, clean_exit=child.returncode)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    probe = load_archive_probe()
    probe.require(os.name == "nt" and platform.machine().upper() in {"AMD64", "X86_64"}, "Windows x64 required")
    with tempfile.TemporaryDirectory(prefix="tsukimi-phase06-redis-aof-") as scratch:
        workspace = Path(scratch).resolve(strict=True)
        binaries = workspace / "程序"
        binaries.mkdir()
        data = workspace / "持久化 数据"
        data.mkdir()
        probe.unpack(args.archive.resolve(strict=True), binaries)
        exercise(probe, binaries / "redis-server.exe", workspace, data)
    probe.require(not workspace.exists(), "AOF fixture temporary directory was not removed")
    probe.emit("completed", temp_tree_removed=True, version=VERSION.decode(), cross_version=False)


if __name__ == "__main__":
    main()
