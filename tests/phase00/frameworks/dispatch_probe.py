"""Exercise the real TRSS stdin -> loader -> restart plugin -> Redis -> OS exit path."""

import argparse
import importlib.util
import json
import os
import secrets
import shutil
import socket
import subprocess
import tempfile
import time
from pathlib import Path


HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("private_redis_probe", HERE.parent / "runtimes" / "redis_probe.py")
runtime = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runtime)


def stage(sources, workspace, action):
    instance = workspace / action
    instance.mkdir()
    for item in ("config", "lib"):
        shutil.copytree(sources / item, instance / item)
    for item in ("package.json", "CHANGELOG.md", "plugins/other/restart.js", "plugins/adapter/stdin.js"):
        target = instance / item
        target.parent.mkdir(exist_ok=True, parents=True)
        shutil.copyfile(sources / item, target)
    for module in ("oicq", "md5", "node-fetch"):
        shutil.copytree(sources / "lib" / "modules" / module, instance / "node_modules" / module)
    (instance / "renderers").mkdir()
    return instance


def dispatch(node, sources, workspace, action, text, expected, code, env, connection, reader):
    instance = stage(sources, workspace, action)
    logfile = instance / "probe-output"
    with logfile.open("xb") as output:
        child = subprocess.Popen([node, HERE / "dispatch-child.mjs"], cwd=instance, env=env, stdin=subprocess.PIPE,
                                 stdout=output, stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW)
        try:
            deadline = time.monotonic() + 12
            while child.poll() is None and time.monotonic() < deadline:
                if b'DISPATCH {"ready":true' in logfile.read_bytes():
                    child.stdin.write(f"{text}\n".encode())
                    child.stdin.flush()
                    break
                time.sleep(0.05)
            child.wait(timeout=8)
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=5)
            child.stdin.close()
    details = [json.loads(line[9:]) for line in logfile.read_bytes().splitlines() if line.startswith(b"DISPATCH ")]
    runtime.emit("stdin-dispatch", action=text, code=child.returncode, observations=details)
    runtime.require(child.returncode == code and {"reason": expected} in details, "Wrong exit reason or OS status")
    runtime.require({"input": text, "adapter": "stdin"} in details, "Missing real stdin event")
    stored = json.loads(runtime.request(connection, reader, "GET", "Yz:restart"))
    runtime.require(stored.get("user_id") == "stdin" and stored.get("bot_id") == "stdin"
                    and bool(stored.get("isExit")) == (action == "stop"), "Missing upstream Redis lifecycle record")
    runtime.emit("persisted-intent", user=stored["user_id"], bot=stored["bot_id"], isExit=bool(stored.get("isExit")))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("scratch", type=Path)
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    root = args.scratch.resolve(strict=True)
    runtime.require(os.name == "nt" and json.loads((root / "package-lock.json").read_text("utf8")).get("name")
                    == "tsukimi-phase00-framework-probe-deps", "Windows and isolated dependency lock required")
    node = shutil.which("node")
    runtime.require(node and any(pin["commit"] == "d94cb7f884b13206649b48701b1a9a5d47a2e2f4"
                                for pin in json.loads((root / "source-pins.json").read_text("utf8"))), "Missing pins")
    with tempfile.TemporaryDirectory(dir=root, prefix="phase00-dispatch-") as generated:
        workspace = Path(generated).resolve(strict=True)
        binaries, state = workspace / "bin", workspace / "state"
        binaries.mkdir()
        state.mkdir()
        runtime.unpack(args.archive, binaries)
        with socket.socket() as reservation:
            reservation.bind(("127.0.0.1", 0))
            port = reservation.getsockname()[1]
        permit, password = secrets.token_hex(32), secrets.token_hex(32)
        (workspace / ".permit").write_text(permit, encoding="ascii")
        env = {key: os.environ[key] for key in ("SystemRoot", "SystemDrive", "WINDIR") if key in os.environ}
        env.update(TEMP=str(workspace), TMP=str(workspace), PATH=str(Path(node).parent),
                   DISPATCH_ROOT=str(workspace), DISPATCH_PERMIT=permit, DISPATCH_PORT=str(port), DISPATCH_SECRET=password)
        config = f'bind 127.0.0.1\nport {port}\nprotected-mode yes\ndaemonize no\nrequirepass {password}\ndir "./state"\nsave ""\nappendonly no\n'
        with (workspace / "redis.log").open("xb") as output:
            server = subprocess.Popen([binaries / "redis-server.exe", "-"], cwd=workspace, stdin=subprocess.PIPE,
                                      stdout=output, stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW)
            try:
                server.stdin.write(config.encode())
                server.stdin.close()
                with runtime.connect_child(server, port) as connection, connection.makefile("rb") as reader:
                    connection.settimeout(4)
                    runtime.verify_flow(server, connection)
                    runtime.require(runtime.request(connection, reader, "AUTH", password) == b"+OK", "AUTH failed")
                    reported = runtime.request(connection, reader, "CONFIG", "GET", "dir")[1].decode()
                    runtime.require(runtime.canonical_windows_path(reported, root) == state.resolve(), "Wrong Redis directory")
                    runtime.require(runtime.request(connection, reader, "SET", "phase00:owner", permit) == b"+OK", "Owner failed")
                    runtime.emit("private-redis", pidMatched=True, directoryMatched=True, port=port)
                    for action in (("restart", "#重启", "restart", 0), ("stop", "#停机", "exit", 255)):
                        dispatch(node, root / "trss", workspace, *action, env, connection, reader)
                    try:
                        runtime.request(connection, reader, "SHUTDOWN", "NOSAVE")
                    except EOFError:
                        pass
                    runtime.require(server.wait(timeout=5) == 0, "Redis shutdown failed")
            finally:
                if server.poll() is None:
                    server.kill()
                    server.wait(timeout=5)
    runtime.emit("completed", privateTreeRemoved=not workspace.exists())


if __name__ == "__main__":
    main()
