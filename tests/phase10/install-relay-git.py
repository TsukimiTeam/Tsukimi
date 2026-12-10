"""Exercise the pinned Rust installer against Git's real Smart HTTP backend on loopback."""
import http.server
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import threading
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[2]
GIT = os.environ.get("TSUKIMI_FRAMEWORK_GIT") or shutil.which("git")
PREFIX = "/relay/https://github.com/fixture/relay-test.git"


def main():
    if not GIT:
        raise SystemExit("A local Git executable is required")
    with tempfile.TemporaryDirectory(prefix="tsukimi-relay-") as temporary:
        workspace = Path(temporary)
        checkout = workspace / "source"
        bare = workspace / "relay-test.git"
        env = dict(os.environ, GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1",
                   GIT_TERMINAL_PROMPT="0")

        def git(*args):
            return subprocess.check_output([GIT, *map(str, args)], env=env, text=True).strip()

        git("init", "--quiet", checkout)
        (checkout / "index.js").write_text("export const fixture = true;\n", encoding="utf-8")
        git("-C", checkout, "add", "index.js")
        git("-C", checkout, "-c", "user.name=Fixture", "-c", "user.email=fixture@localhost",
            "-c", "commit.gpgSign=false", "commit", "--quiet", "-m", "Inert relay fixture")
        pin = git("-C", checkout, "rev-parse", "HEAD")
        shutil.copytree(checkout / ".git", bare)
        git("--git-dir", bare, "config", "core.bare", "true")
        requests = []

        class Handler(http.server.BaseHTTPRequestHandler):
            def process(self):
                url = urlsplit(self.path)
                if url.path not in {PREFIX + "/info/refs", PREFIX + "/git-upload-pack"}:
                    self.send_error(404)
                    return
                size = int(self.headers.get("Content-Length", "0"))
                if size > 1048576 or self.headers.get("Authorization") or self.headers.get("Cookie"):
                    self.send_error(400)
                    return
                requests.append((self.command, url.path))
                backend = dict(env, GIT_PROJECT_ROOT=str(workspace), GIT_HTTP_EXPORT_ALL="1",
                               PATH_INFO="/relay-test.git" + url.path[len(PREFIX):],
                               QUERY_STRING=url.query, REQUEST_METHOD=self.command,
                               CONTENT_TYPE=self.headers.get("Content-Type", ""), CONTENT_LENGTH=str(size),
                               HTTP_GIT_PROTOCOL=self.headers.get("Git-Protocol", ""))
                data = subprocess.check_output([GIT, "http-backend"], env=backend, input=self.rfile.read(size))
                headers, payload = data.split(b"\r\n\r\n", 1)
                self.send_response(200)
                for line in headers.splitlines():
                    name, value = line.decode("ascii").split(":", 1)
                    self.send_header(name, value.strip())
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

            do_POST = do_GET = process

            def log_message(self, *_):
                pass

        with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                backend = dict(env, TSUKIMI_FRAMEWORK_GIT=GIT, TSUKIMI_TEST_INSTALL_PIN=pin,
                               TSUKIMI_TEST_INSTALL_RELAY=f"http://127.0.0.1:{server.server_port}/relay")
                subprocess.run(["cargo", "+stable", "test", "--offline", "--locked", "-p", "tsukimi-framework",
                                "--lib", "loopback_install_relay_preserves_git_origin_and_exact_pin",
                                "--", "--ignored", "--nocapture"], cwd=ROOT, env=backend, check=True)
                assert ("GET", PREFIX + "/info/refs") in requests
                assert ("POST", PREFIX + "/git-upload-pack") in requests
            finally:
                server.shutdown()
                thread.join()


if __name__ == "__main__":
    main()
