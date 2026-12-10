"""Replay a truncated HTTPS pack and a retained shallow lock with the reviewed Windows MinGit."""

import argparse
import json
import os
from pathlib import Path
import select
import socket
import socketserver
import subprocess
import tempfile
import threading


REPO = "https://github.com/yoimiya-kokomi/miao-plugin.git"
PIN = "7eb13927ec6cc9b3d55516a61adfcd5de353656f"


class CutTransfer(socketserver.BaseRequestHandler):
    def handle(self):
        with self.request.makefile("rb", buffering=0) as incoming:
            if incoming.readline(256) != b"CONNECT github.com:443 HTTP/1.1\r\n":
                return
            for _ in range(32):
                if incoming.readline(4096) == b"\r\n":
                    break
            else:
                return
        with socket.create_connection(("github.com", 443), timeout=10) as upstream:
            self.request.sendall(b"HTTP/1.1 200 Connection established\r\n\r\n")
            count = 0
            while readable := select.select([upstream, self.request], [], [], 45)[0]:
                for source in readable:
                    chunk = source.recv(65536)
                    if not chunk:
                        return
                    if source is upstream:
                        count += len(chunk)
                        if count > 2 * 1024 * 1024:
                            self.server.cut.set()
                            return
                    (self.request if source is upstream else upstream).sendall(chunk)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--git", required=True, type=Path)
    parser.add_argument("--temp-parent", required=True, type=Path)
    args = parser.parse_args()
    git = args.git.resolve(strict=True)
    parent = args.temp_parent.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="月见 phase10-defaults ", dir=parent) as name:
        base = Path(name).resolve(strict=True)
        assert base.parent == parent and not base.is_symlink()
        repo = base / "miao 中文 项目/plugins/miao-plugin"
        repo.mkdir(parents=True)
        env = {key: os.environ[key] for key in ("SystemRoot", "WINDIR", "TEMP", "TMP") if key in os.environ}
        env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL="NUL", GIT_TERMINAL_PROMPT="0", LC_ALL="C.UTF-8")

        def run(*args):
            return subprocess.run([git, "-c", "credential.helper=", "-c", "core.hooksPath=NUL", "-c", "protocol.allow=never",
                                   "-c", "protocol.https.allow=always", "-c", "http.followRedirects=false", "-c", "http.sslVerify=true",
                                   "-c", "http.version=HTTP/1.1", "-c", "fetch.fsckObjects=true", *args], cwd=repo, env=env,
                                  stdin=subprocess.DEVNULL, capture_output=True, timeout=120, creationflags=subprocess.CREATE_NO_WINDOW)

        run("init", "--quiet", "--template=").check_returncode()
        args = ("fetch", "--quiet", "--no-tags", "--depth=1", "--no-recurse-submodules", REPO, PIN)
        with socketserver.ThreadingTCPServer(("127.0.0.1", 0), CutTransfer) as relay:
            relay.daemon_threads = True
            relay.cut = threading.Event()
            threading.Thread(target=relay.serve_forever, daemon=True).start()
            try:
                first = run("-c", f"http.proxy=http://127.0.0.1:{relay.server_address[1]}", *args)
                assert relay.cut.is_set() and first.returncode == 128, first.stderr
            finally:
                relay.shutdown()
        lock = repo / ".git/shallow.lock"
        retained = lock.exists()
        print(json.dumps({"probe": "truncated_pack", "exit": first.returncode, "stderr": first.stderr.decode().strip(), "shallow_lock_retained": retained}))
        if not retained:
            with lock.open("xb") as stream:
                stream.write((PIN + "\n").encode("ascii"))
        second = run(*args)
        diagnostic = second.stderr.decode().replace(str(base).replace("\\", "/"), "<isolated>")
        print(json.dumps({"probe": "retry_same_gitdir", "lock_from_first_fetch": retained, "exit": second.returncode,
                          "diagnostic_bytes": len(second.stderr), "stderr": diagnostic.strip()}))
        assert second.returncode == 128 and "shallow.lock" in diagnostic and "File exists" in diagnostic


if __name__ == "__main__":
    main()
