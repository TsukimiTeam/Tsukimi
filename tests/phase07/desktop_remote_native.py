"""Run the desktop connector against two private production HTTPS owners."""

import argparse
from contextlib import ExitStack, closing, contextmanager
import http.client
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import importlib.util
import json
import os
from pathlib import Path
import queue
import secrets
import shutil
import socket
import ssl
import subprocess
import tempfile
import threading


ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("desktop_remote_prerequisite", ROOT / "tests/phase03/e2e.py")
PREVIOUS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PREVIOUS)
Local, check, owned, wait_for = [getattr(PREVIOUS, name) for name in ("Local", "check", "owned", "wait_for")]


def fixture_certificates(openssl, base):
    ca = base / "test-ca.pem"
    ca_key = base / "test-ca.key"
    chain = base / "test-leaf.pem"
    key = base / "test-leaf.key"
    csr = base / "test-leaf.csr"
    extensions = base / "leaf-extensions.cnf"
    extensions.write_text("basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=serverAuth\nsubjectAltName=IP:127.0.0.1\n", encoding="ascii")
    commands = [
        ["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes", "-days", "2",
         "-subj", "/CN=Tsukimi Phase07 Desktop Temporary CA", "-addext", "basicConstraints=critical,CA:TRUE",
         "-addext", "keyUsage=critical,keyCertSign,cRLSign", "-keyout", ca_key, "-out", ca],
        ["req", "-new", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes", "-subj", "/CN=desktop-fixture",
         "-keyout", key, "-out", csr],
        ["x509", "-req", "-in", csr, "-CA", ca, "-CAkey", ca_key, "-CAcreateserial", "-days", "1",
         "-extfile", extensions, "-out", chain],
    ]
    for command in commands:
        result = subprocess.run([openssl, *command], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL, timeout=15, check=False)
        check(result.returncode == 0, "Temporary dedicated OpenSSL CA/leaf generation did not complete")
    return ca, chain, key


def free_port():
    with socket.socket() as reservation:
        reservation.bind(("127.0.0.1", 0))
        return reservation.getsockname()[1]


def until_ready(process, log, prefix):
    def ready():
        check(process.poll() is None, f"Own production owner ended before ready (exit {process.poll()})")
        return any(line.startswith(prefix) for line in log.read_text(encoding="utf8").splitlines())

    wait_for(ready, timeout=20)


def stop_owner(process, owner_root):
    check(Local(owner_root).request("POST", "owner/shutdown", {"confirmed": True}) == {"stopping": True}, "Owner shutdown receipt missing")
    check(process.wait(timeout=25) == 0, "Own production owner did not stop cleanly")


def private_owner(server, base, name, chain, key):
    owner_root = base / name
    log = base / f"{name}-initial.log"
    with owned(server, ["--data-dir", owner_root, "--port", "0"], log) as process:
        until_ready(process, log, "listening=http://127.0.0.1:")
        stop_owner(process, owner_root)
    for source, filename in [(chain, "tls-chain.pem"), (key, "tls-key.pem")]:
        target = owner_root / filename
        with source.open("rb") as incoming, os.fdopen(os.open(target, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600), "wb") as output:
            shutil.copyfileobj(incoming, output)
    return owner_root


def origin(port):
    return f"https://127.0.0.1:{port}"


def https_owner(stack, server, base, owner_root, port, suffix):
    log = base / f"{suffix}-https.log"
    process = stack.enter_context(owned(server, ["--data-dir", owner_root, "--host", "127.0.0.1", "--port", str(port), "--https-origin", origin(port)], log))
    until_ready(process, log, f"listening={origin(port)}")
    return process


def request(port, ca, method, resource, body=None, cookie=None):
    headers = {"Origin": origin(port), "Content-Type": "application/json", "X-Tsukimi-Protocol": "1"}
    if cookie is not None:
        headers["Cookie"] = cookie
    encoded = None if body is None else json.dumps(body).encode()
    with closing(http.client.HTTPSConnection("127.0.0.1", port, timeout=10, context=ssl.create_default_context(cafile=str(ca)))) as connection:
        connection.request(method, "/api/v1/" + resource, encoded, headers)
        response = connection.getresponse()
        return response.status, response.getheader("X-Tsukimi-Host-Id"), response.getheader("Set-Cookie"), json.loads(response.read(1048576))


def register(base, owner_root, label, name):
    project = base / label
    project.mkdir()
    return Local(owner_root).request("POST", "instances", {"name": name, "framework": "custom", "projectPath": str(project)}, status=201)["id"]


def prepare(base, owner_root, port, ca, label):
    secret = secrets.token_hex(24)
    bootstrap = (owner_root / "bootstrap.secret").read_text(encoding="ascii").strip()
    status, host_id, _, _ = request(port, ca, "POST", "auth/setup", {"token": bootstrap, "password": secret})
    check(status == 200 and isinstance(host_id, str) and len(host_id) == 32, "Private HTTPS bootstrap did not return host identity")
    instance_id = register(base, owner_root, label, "同名实例")
    return {"origin": origin(port), "hostId": host_id, "instanceId": instance_id, "secret": secret}


class ListenerHandler(BaseHTTPRequestHandler):
    def log_message(self, *_arguments):
        pass

    def do_GET(self):
        self.server.requests += 1
        self.send_response(302 if self.server.destination else 502)
        if self.server.destination:
            self.send_header("Location", self.server.destination)
        self.send_header("Content-Length", "0")
        self.end_headers()

    do_CONNECT = do_GET


@contextmanager
def listener(destination=None, tls=None):
    with ThreadingHTTPServer(("127.0.0.1", 0), ListenerHandler) as server:
        server.destination = destination
        server.requests = 0
        if tls is not None:
            context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            context.load_cert_chain(*tls)
            server.socket = context.wrap_socket(server.socket, server_side=True)
        thread = threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True)
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join(timeout=4)


def fixture_pipe(binary, scenario, proxy, transitions):
    proxy_url = f"http://127.0.0.1:{proxy.server_port}"
    environment = {**os.environ, "HTTPS_PROXY": proxy_url, "ALL_PROXY": proxy_url, "NO_PROXY": ""}
    process = subprocess.Popen([binary, "remote::tests::native_remote_production_owners", "--exact", "--ignored", "--nocapture"],
                               stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                               text=True, encoding="utf8", env=environment)
    lines = queue.Queue()

    def read_lines():
        for line in process.stdout:
            lines.put(line.rstrip())
        lines.put(None)

    reader = threading.Thread(target=read_lines, daemon=True)
    reader.start()
    try:
        process.stdin.write(json.dumps(scenario) + "\n")
        process.stdin.flush()
        observed = set()
        while (line := lines.get(timeout=60)) is not None:
            print(line, flush=True)
            if line.startswith("desktop-remote-checkpoint:"):
                checkpoint = line.partition(":")[2]
                check(checkpoint not in observed and checkpoint in transitions, "Unexpected native fixture checkpoint")
                observed.add(checkpoint)
                transitions[checkpoint]()
                process.stdin.write("continue\n")
                process.stdin.flush()
        check(process.wait(timeout=10) == 0 and observed == transitions.keys(), "Native two-owner connector test did not pass all checkpoints")
    finally:
        process.stdin.close()
        if process.poll() is None:
            process.terminate()
            process.wait(timeout=5)
        reader.join(timeout=4)
        process.stdout.close()


def run(args, base):
    ca, chain, key = fixture_certificates(args.openssl, base)
    alpha_root, beta_root, replacement_root = [private_owner(args.server, base, name, chain, key) for name in ("alpha", "beta", "replacement")]
    alpha_port, beta_port = free_port(), free_port()
    check(alpha_port != beta_port, "Temporary TLS ports were not distinct")
    with ExitStack() as stack:
        owners = {
            "alpha": https_owner(stack, args.server, base, alpha_root, alpha_port, "alpha-first"),
            "beta": https_owner(stack, args.server, base, beta_root, beta_port, "beta-first"),
        }
        alpha = prepare(base, alpha_root, alpha_port, ca, "alpha-project")
        beta = prepare(base, beta_root, beta_port, ca, "beta-project")
        proxy = stack.enter_context(listener())
        redirect = stack.enter_context(listener(beta["origin"] + "/api/v1/remote/host", tls=(chain, key)))
        wrong_name = stack.enter_context(listener(tls=(chain, key)))

        def restart():
            owners["alpha"] = https_owner(stack, args.server, base, alpha_root, alpha_port, "alpha-restarted")

        def replace():
            stop_owner(owners["alpha"], alpha_root)
            owners["replacement"] = https_owner(stack, args.server, base, replacement_root, alpha_port, "alpha-replaced")

        fixture_pipe(args.test_binary, {"alpha": alpha, "beta": beta, "ca": str(ca), "redirectOrigin": origin(redirect.server_port),
                                      "wrongNameOrigin": f"https://localhost:{wrong_name.server_port}"}, proxy,
                     {"append-alpha-event": lambda: register(base, alpha_root, "alpha-second-project", "新增实例"),
                      "stop-alpha": lambda: stop_owner(owners["alpha"], alpha_root), "restart-alpha": restart, "replace-alpha": replace})
        check(proxy.requests == 0 and redirect.requests == 1 and wrong_name.requests == 0, "Proxy, redirect or host verification was bypassed")
        audit = Local(replacement_root).request("GET", "remote/audit")
        check(not any(item["action"] == "auth.login" for item in audit["items"]), "Credentials were sent to the replacement host")
        stop_owner(owners["replacement"], replacement_root)
        stop_owner(owners["beta"], beta_root)
        print("desktop-remote: proxy unused; invalid hostname sent no HTTP; replacement received no login; owners exited cleanly", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ("server", "test-binary", "openssl"):
        parser.add_argument(f"--{option}", required=True, type=Path)
    args = parser.parse_args()
    for name in ("server", "test_binary", "openssl"):
        setattr(args, name, getattr(args, name).resolve(strict=True))
    parent = Path(tempfile.gettempdir()).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="Tsukimi phase07 desktop ", dir=parent) as temporary:
        base = Path(temporary).resolve(strict=True)
        check(base.parent == parent and base.name.startswith("Tsukimi phase07 desktop "), "Refuse unexpected test sandbox")
        run(args, base)
    print("desktop-remote: exclusive temporary tree removed", flush=True)


if __name__ == "__main__":
    main()
