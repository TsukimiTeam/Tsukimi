"""Verify production HTTPS, RBAC and WebSocket behavior on two privately owned Windows servers."""

import argparse
import base64
from contextlib import ExitStack, closing, contextmanager
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import socket
import ssl
import struct
import subprocess
import sys
import tempfile

from desktop_remote_native import ROOT, Local, check, fixture_certificates, free_port, https_owner, origin, owned, private_owner, stop_owner

sys.path.insert(0, str(ROOT / "tests/phase05"))
from profile_owner import PHASE03, SECRET_FIELD, digest, git_runtime, outcome


class Https:
    def __init__(self, port, ca):
        self.port = port
        self.origin = origin(port)
        self.tls = ssl.create_default_context(cafile=str(ca))
        self.host = None
        self.cookie = None
        self.csrf = None

    def connect(self):
        return http.client.HTTPSConnection("127.0.0.1", self.port, context=self.tls, timeout=10)

    def request(self, method, route, body=None, status=200, **options):
        headers = {"Origin": self.origin, "X-Tsukimi-Protocol": "1"}
        if self.host:
            headers["X-Tsukimi-Host-Id"] = self.host
        if self.cookie:
            headers["Cookie"] = self.cookie
        if self.csrf:
            headers["X-CSRF-Token"] = self.csrf
        if body is not None:
            headers["Content-Type"] = "application/json"
            headers["Idempotency-Key"] = secrets.token_hex(16)
        headers.update(options.get("headers", {}))
        target = "/" if route == "" else "/api/v1/" + route
        with closing(self.connect()) as connection:
            connection.request(method, target, None if body is None else json.dumps(body).encode(),
                               {name: value for name, value in headers.items() if value is not None})
            response = connection.getresponse()
            payload = response.read(1 << 20)
            expected = status if isinstance(status, tuple) else (status,)
            check(response.status in expected, f"{method} {route}: expected {expected}, got {response.status}")
            check(response.getheader("cache-control") == "no-store", "Private responses must not be cached")
            host = response.getheader("X-Tsukimi-Host-Id")
            check(host is not None and re.fullmatch(r"[a-f0-9]{32}", host), "Invalid HTTPS identity header")
            check(self.host is None or self.host == host, "Wrong HTTPS response host")
            if not route:
                return payload
            result = json.loads(payload)
            if response.status >= 400:
                check(result["requestId"] == response.getheader("X-Request-Id"), "Error lacks the matching request identity")
            elif route in ("auth/setup", "auth/login"):
                cookie = response.getheader("set-cookie") or ""
                check(cookie.startswith(f"__Host-tsukimi_{host}=") and all(flag in cookie for flag in
                      ("; Secure", "; HttpOnly", "; SameSite=Strict", "; Path=/;")), "Unsafe HTTPS session cookie")
                check("Domain=" not in cookie and "__Host-" not in json.dumps(result), "Session cookie scope changed")
                self.cookie, self.csrf, self.host = cookie.split(";", 1)[0], result["csrfToken"], host
            return result

    def login(self, username, credential, **fields):
        return self.request("POST", "auth/login", {"username": username, SECRET_FIELD: credential, **fields})["role"]

    @contextmanager
    def stream(self, cursor, status=101, **options):
        host = options.get("host", self.host)
        key = base64.b64encode(secrets.token_bytes(16)).decode("ascii")
        headers = {"Host": f"127.0.0.1:{self.port}", "Origin": options.get("origin", self.origin),
                   "Cookie": self.cookie, "Connection": "Upgrade", "Upgrade": "websocket",
                   "Sec-WebSocket-Version": "13", "Sec-WebSocket-Key": key}
        lines = "".join(f"{name}: {value}\r\n" for name, value in headers.items() if value is not None)
        target = f"/api/v1/remote/events/ws?hostId={host}&after={cursor}"
        with socket.create_connection(("127.0.0.1", self.port), timeout=10) as tcp:
            with self.tls.wrap_socket(tcp, server_hostname="127.0.0.1") as tls:
                tls.sendall(f"GET {target} HTTP/1.1\r\n{lines}\r\n".encode("ascii"))
                with tls.makefile("rb") as response:
                    line = response.readline(1024)
                    check(line.split()[1:2] == [str(status).encode()], f"WSS expected {status}, got {line[:80]!r}")
                    headers = http.client.parse_headers(response)
                    if status == 101:
                        guid = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
                        accept = base64.b64encode(hashlib.sha1((key + guid).encode()).digest()).decode()
                        check(headers.get("Sec-WebSocket-Accept") == accept and headers.get("X-Tsukimi-Host-Id") == self.host,
                              "Wrong WSS accept or host identity")
                    yield response


def next_frame(reader):
    header = reader.read(2)
    if not header:
        return {"kind": "closed"}
    check(len(header) == 2 and header[0] in (0x81, 0x88) and header[1] < 128, "Unexpected WSS frame")
    size = header[1]
    if size == 126:
        size = struct.unpack(">H", reader.read(2))[0]
    check(size < 65536 and (header[0] != 0x88 or size <= 125), "Oversize WSS frame")
    payload = reader.read(size)
    check(len(payload) == size, "Incomplete WSS frame")
    return {"kind": "closed"} if header[0] == 0x88 else json.loads(payload)


def capture(results, name, value):
    results.setdefault(name, []).append(value)
    return value


def create_instance(source, local, project, name, git):
    project.mkdir(parents=True)
    pins = json.loads((ROOT / "packages/manager-bridge/framework-pins.json").read_text("utf8"))["trss"]
    for filename in ("app.js", "package.json"):
        input_file = source / filename
        check(input_file.resolve(strict=True) == input_file and not input_file.lstat().st_file_attributes & 0x400,
              "Source input was not a regular pinned fixture")
        if filename == "app.js":
            check(digest(input_file) == pins["files"][filename], "The pinned TRSS fixture changed")
        shutil.copyfile(input_file, project / filename)
    (project / "月见资料").mkdir()
    (project / "月见资料" / "readme.txt").write_text("PROJECTION-MUST-NOT-READ-CONTENT", encoding="utf8")
    (project / "config").mkdir()
    (project / ".env").write_text("ISOLATED-FIXTURE-SECRET", encoding="utf8")
    receipt = PHASE03.task(local, "instances/import", {"name": name, "projectPath": str(project),
                           "gitRuntimeId": git, "confirmed": True})["result"]
    check(receipt["inspection"]["provider"] == "trss", "Pinned source was not imported through the production task")
    return receipt["instanceId"]


def account_form(role, grants, credential=None, **change):
    form = {"confirmed": True, "enabled": True, "role": role, "grants": grants, **change}
    if credential is not None:
        form[SECRET_FIELD] = credential
    return form


def public_setup(client, root):
    bootstrap = (root / "bootstrap.secret").read_text("utf8").strip()
    client.request("POST", "auth/setup", {"token": bootstrap, SECRET_FIELD: secrets.token_urlsafe(27)})
    check(not (root / "bootstrap.secret").exists(), "Bootstrap secret was not consumed")


def rejects_untrusted_connection(port):
    with closing(http.client.HTTPSConnection("127.0.0.1", port, timeout=5, context=ssl.create_default_context())) as client:
        try:
            client.request("GET", "/")
        except ssl.SSLCertVerificationError:
            return
    raise AssertionError("Untrusted HTTPS certificate was accepted")


def rejects_cleartext_connection(port):
    with closing(http.client.HTTPConnection("127.0.0.1", port, timeout=5)) as client:
        try:
            client.request("GET", "/")
            client.getresponse()
        except (ConnectionError, http.client.BadStatusLine):
            return
    raise AssertionError("HTTPS port served a cleartext HTTP response")


def native_sdk(node, ca, client, credential, identifier):
    environment = {name: os.environ[name] for name in ("SystemRoot", "WINDIR", "TEMP", "TMP") if name in os.environ}
    environment["NODE_EXTRA_CA_CERTS"] = str(ca)
    result = subprocess.run([node, ROOT / "tests/phase07/sdk-live.mjs"], timeout=40, capture_output=True,
                            env=environment, text=True, encoding="utf8", input=json.dumps({"origin": client.origin,
                            "hostId": client.host, "instanceId": identifier, "credential": credential}))
    check(result.returncode == 0, f"Live Node SDK verification failed (exit {result.returncode})")
    print(result.stdout.strip(), flush=True)


def run(args, base):
    binary = base / args.server.name
    shutil.copyfile(args.server, binary)
    ca, chain, key = fixture_certificates(args.openssl, base)
    roots = [private_owner(binary, base, label, chain, key) for label in ("host-a", "host-b")]
    port_a, port_b = free_port(), free_port()
    check(port_a != port_b, "Could not reserve two distinct loopback authorities")
    local_a, local_b = map(Local, roots)
    admin_a, admin_b, user_a, user_b, viewer = [Https(port, ca) for port in (port_a, port_b, port_a, port_b, port_a)]
    credential_a, credential_b, credential_viewer = (secrets.token_urlsafe(27) for _ in range(3))
    results = {}
    with ExitStack() as processes:
        child_a = https_owner(processes, binary, base, roots[0], port_a, "first-a")
        child_b = https_owner(processes, binary, base, roots[1], port_b, "first-b")
        rejects_untrusted_connection(port_a)
        rejects_cleartext_connection(port_a)
        check(b"Tsukimi" in admin_a.request("GET", ""), "Embedded test page unavailable over HTTPS")
        public_setup(admin_a, roots[0])
        public_setup(admin_b, roots[1])
        check(admin_a.host != admin_b.host, "Two owner roots share a host identity")
        user_a.request("GET", "remote/snapshot", status=401)
        admin_a.request("GET", "remote/host", status=403, headers={"Host": "different.invalid"})
        admin_a.request("GET", "remote/host", status=403, headers={"Origin": "https://different.invalid"})
        admin_a.request("GET", "remote/host", status=403, headers={"Forwarded": "host=127.0.0.1"})
        admin_a.request("GET", "remote/host", status=426, headers={"X-Tsukimi-Protocol": "2"})
        with closing(admin_a.connect()) as connection:
            connection.putrequest("GET", "/api/v1/remote/host")
            connection.putheader("Origin", admin_a.origin)
            connection.putheader("Origin", admin_a.origin)
            connection.endheaders()
            check(connection.getresponse().status == 400, "Repeated Origin was accepted")
        admin_a.request("GET", "remote/accounts", status=403)
        admin_a.request("POST", "owner/shutdown", {"confirmed": True}, status=403)
        outcome("native_https_boundary", untrusted_certificate_refused=True, cleartext_refused=True, secure_cookie=True,
                anonymous_refused=True, wrong_host_and_origin_refused=True, forwarding_refused=True,
                duplicate_origin_refused=True, incompatible_protocol_refused=True, owner_actions_local_only=True)

        tool_a, tool_b = (git_runtime(local, local, root, args.runtime_cache) for local, root in zip((local_a, local_b), roots))
        source = args.framework_sources / "trss"
        alpha = create_instance(source, local_a, base / "project-a", "同名项目", tool_a)
        hidden = create_instance(source, local_a, base / "project-hidden", "仅本机项目", tool_a)
        transient = create_instance(source, local_a, base / "project-event", "仅事件项目", tool_a)
        beta = create_instance(source, local_b, base / "project-b", "同名项目", tool_b)
        check(alpha != beta, "Native instance identity unexpectedly conflicts")
        full_grant = {"instanceId": alpha, "modules": ["instances.read", "events.read", "files.list"]}
        grants_a = [full_grant, {"instanceId": transient, "modules": ["events.read"]}]
        grants_b = [{"instanceId": beta, "modules": ["instances.read", "events.read"]}]
        operator_key = secrets.token_hex(16)
        operator_form = account_form("operator", grants_a, credential_a)
        account_a = capture(results, "RemoteAccount", local_a.request("POST", "remote/accounts/operator", operator_form, status=201, key=operator_key))
        replay = local_a.request("POST", "remote/accounts/operator", operator_form, status=409, key=operator_key)
        check(replay["code"] == "REMOTE_ACCOUNT_KEY_USED", "Account creation replay did not require a fresh operation")
        capture(results, "RemoteAccount", local_b.request("POST", "remote/accounts/operator", account_form("operator", grants_b, credential_b), status=201))
        local_a.request("POST", "remote/accounts/viewer", account_form("viewer", [full_grant], credential_viewer), status=400)
        viewer_grant = [{"instanceId": alpha, "modules": ["instances.read"]}]
        capture(results, "RemoteAccount", local_a.request("POST", "remote/accounts/viewer", account_form("viewer", viewer_grant, credential_viewer), status=201))
        capture(results, "RemoteAccountList", local_a.request("GET", "remote/accounts"))
        check(user_a.login("operator", credential_a) == "operator" and user_b.login("operator", credential_b) == "operator"
              and viewer.login("viewer", credential_viewer) == "viewer", "Named HTTPS authentication returned the wrong role")
        check(user_a.host == admin_a.host and user_b.host == admin_b.host, "Login and setup identity differ")
        for client in (user_a, user_b, viewer):
            capture(results, "RemoteHost", client.request("GET", "remote/host"))
        snapshot_a = capture(results, "RemoteSnapshot", user_a.request("GET", "remote/snapshot"))
        snapshot_b = capture(results, "RemoteSnapshot", user_b.request("GET", "remote/snapshot"))
        check([item["id"] for item in snapshot_a["items"]] == [alpha] and [item["id"] for item in snapshot_b["items"]] == [beta]
              and snapshot_a["items"][0]["name"] == snapshot_b["items"][0]["name"], "Same-name instances crossed authorization or host boundaries")
        check(len(admin_a.request("GET", "remote/snapshot")["items"]) == 3, "Admin scope did not include all owned instances")
        check(user_a.request("GET", "remote/instances") == snapshot_a, "Snapshot alias disagrees")
        for host in (None, user_b.host):
            user_a.request("GET", "remote/snapshot", status=409, headers={"X-Tsukimi-Host-Id": host})
        user_b.request("GET", f"remote/events?after={snapshot_a['cursor']}", status=409, headers={"X-Tsukimi-Host-Id": user_a.host})
        invalid_cursor = user_a.request("GET", "remote/events?after=9007199254740991", status=409)
        check(invalid_cursor["code"] == "RESYNC_REQUIRED", "Future cursor did not require a new snapshot")
        user_b.request("GET", "remote/host", status=401, headers={"Cookie": user_a.cookie})
        user_b.request("POST", "auth/login", {"username": "operator", SECRET_FIELD: credential_a}, status=401)

        folder = f"remote/instances/{alpha}/files/list"
        viewer.request("POST", folder, {"path": "."}, status=403)
        viewer.request("GET", "remote/events", status=403)
        user_a.request("POST", folder, {"path": "."}, status=403, headers={"X-CSRF-Token": None})
        user_a.request("POST", folder, {"path": "."}, status=403, headers={"Origin": None})
        user_a.request("POST", f"remote/instances/{hidden}/files/list", {"path": "."}, status=403)
        user_a.request("POST", folder, {"path": "../project-hidden"}, status=(400, 422))
        user_a.request("POST", folder, {"path": "config"}, status=403)
        listing = capture(results, "RemoteDirectory", user_a.request("POST", folder, {"path": "."}))
        check({"name": "月见资料", "kind": "directory"} in listing["listing"]["entries"]
              and not {".env", "config"} & {entry["name"] for entry in listing["listing"]["entries"]}, "Directory projection disclosed a restricted entry")
        nested = capture(results, "RemoteDirectory", user_a.request("POST", folder, {"path": "月见资料"}))
        check(nested["listing"] == {"entries": [{"name": "readme.txt", "kind": "file"}]}, "Directory projection incorrectly read contents or paths")
        outcome("named_rbac_and_two_hosts", scoped_snapshot=True, same_display_name=True, scoped_directory=True,
                denied_cross_host_cookie_and_cursor=True, csrf_and_origin_refused=True, traversal_refused=True)

        with user_a.stream(snapshot_a["cursor"]) as stream:
            user_a.request("POST", "auth/login", {"username": "operator", SECRET_FIELD: secrets.token_urlsafe(27)}, status=401)
            check(user_a.request("GET", "remote/host")["role"] == "operator", "Failed login revoked the existing session")
            check(user_a.login("operator", credential_a, readOnly=True) == "viewer", "Re-login did not downgrade the role")
            user_a.request("POST", folder, {"path": "."}, status=403)
            check(next_frame(stream) == {"kind": "closed"}, "Replaced cookie retained its old WebSocket rights")
        check(user_a.login("operator", credential_a) == "operator", "Operator reauthentication failed")
        outcome("relogin_replaces_session", failed_login_preserves_session=True, prior_stream_closed=True,
                downgrade_denies_files=True)

        cursor = snapshot_a["cursor"]
        with user_a.stream(cursor, status=409, host=user_b.host), user_a.stream(cursor, status=403, origin="https://different.invalid"), viewer.stream(0, status=403):
            pass
        with user_a.stream(cursor) as stream:
            PHASE03.task(local_a, f"instances/{hidden}/forget", {"confirmed": True})
            PHASE03.task(local_a, f"instances/{transient}/forget", {"confirmed": True})
            message = capture(results, "RemoteStreamMessage", next_frame(stream))
            check(message["kind"] == "event" and message["event"]["hostId"] == user_a.host
                  and message["event"]["instanceId"] == transient and message["event"]["type"] == "instance.forgotten"
                  and message["event"]["data"] == {} and message["event"]["taskId"] is None, "Unexpected or unredacted WSS projection")
            event = message["event"]
            observed = []
            for _ in range(50):
                page = user_a.request("GET", f"remote/events?after={cursor}&limit=1")
                check(page["cursor"] >= cursor and (not page["hasMore"] or page["cursor"] > cursor), "Filtered scan cursor did not advance")
                cursor = page["cursor"]
                observed.extend(page["items"])
                if not page["hasMore"]:
                    break
            capture(results, "RemoteEventPage", page)
            check(observed == [event] and cursor > event["seq"], "REST replay did not advance through filtered durable events")
            revoked = account_form("operator", [full_grant], revision=account_a["revision"], enabled=False)
            disabled = capture(results, "RemoteAccount", local_a.request("PUT", "remote/accounts/operator", revoked))
            check(next_frame(stream) == {"kind": "closed"}, "Old WSS survived account disable")
            user_a.request("GET", "remote/snapshot", status=401)
        local_a.request("PUT", "remote/accounts/operator", revoked, status=409)
        with Https(port_a, ca).stream(0, status=401, host=user_a.host):
            pass
        check(user_b.request("GET", "remote/snapshot") == snapshot_b, "A's account change affected B")
        outcome("wss_resume_and_revocation", tls_verified=True, real_upgrade=True, scoped_replay=True,
                filtered_cursor_advances=True, old_session_and_stream_revoked=True, other_host_unaffected=True)

        replacement = secrets.token_urlsafe(27)
        capture(results, "RemoteAccount", local_a.request("PUT", "remote/accounts/operator",
                account_form("operator", [full_grant], replacement, revision=disabled["revision"])))
        user_a.request("POST", "auth/login", {"username": "operator", SECRET_FIELD: credential_a}, status=401)
        check(user_a.login("operator", replacement) == "operator", "Rotated credential did not work")
        native_sdk(args.node, ca, user_a, replacement, alpha)
        old = (user_a.cookie, user_a.csrf)
        user_a.request("POST", "auth/logout", {})
        user_a.request("GET", "remote/host", status=401)
        failures = 0
        for _ in range(21):
            reply = user_b.request("POST", "auth/login", {"username": "unknown", SECRET_FIELD: secrets.token_urlsafe(27)}, status=(401, 429))
            if reply["code"] == "auth_limit":
                break
            failures += 1
        check(reply["code"] == "auth_limit" and 1 <= failures <= 20, "Global authentication budget was not enforced")
        audit = capture(results, "RemoteAuditPage", local_a.request("GET", "remote/audit?limit=100"))
        check(all(item["hostId"] == admin_a.host for item in audit["items"]) and any(item["action"] == "files.list"
              and item["instanceId"] == hidden and item["subject"] == account_a["subject"] and item["outcome"] == "denied"
              for item in audit["items"]), "Missing host/subject/instance-bound denial audit")
        serialized = json.dumps(results, ensure_ascii=False)
        for private in (credential_a, credential_b, credential_viewer, replacement, operator_key, old[0], old[1], json.dumps(str(base), ensure_ascii=False)[1:-1],
                        "PROJECTION-MUST-NOT-READ-CONTENT", "ISOLATED-FIXTURE-SECRET", "$argon2"):
            check(private not in serialized, "Remote projection or audit capture exposed a private value")
        outcome("rotation_rate_limit_and_audit", stale_credential_refused=True, denied_before_throttle=failures,
                redacted=True, logout_revokes_cookie=True, stale_account_revision_refused=True)

        stop_owner(child_a, roots[0])
        try:
            user_a.request("GET", "remote/host")
        except ConnectionError:
            pass
        else:
            raise AssertionError("Stopped HTTPS owner remained reachable")
        check(user_b.request("GET", "remote/snapshot") == snapshot_b, "Stopping A affected B")
        child_a = https_owner(processes, binary, base, roots[0], port_a, "second-a")
        user_a.request("GET", "remote/host", status=401)
        check(user_a.login("operator", replacement) == "operator" and user_a.host == snapshot_a["hostId"], "Restart lost the account or host identity")
        resumed = capture(results, "RemoteSnapshot", user_a.request("GET", "remote/snapshot"))
        check(resumed["items"] == snapshot_a["items"] and resumed["cursor"] > snapshot_a["cursor"], "Restart did not restore durable projection and cursor")
        stop_owner(child_a, roots[0])
        stop_owner(child_b, roots[1])
        outcome("native_https_restart", network_disconnect_observed=True, peer_still_connected=True, independent_relogin=True,
                stable_identity=True, durable_cursor=True, server_sha256=digest(binary))
    with args.capture.open("x", encoding="utf8") as output:
        json.dump(results, output, ensure_ascii=False, indent=2)
        output.write("\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ("server", "openssl", "node", "runtime-cache", "framework-sources", "capture"):
        parser.add_argument(f"--{option}", required=True, type=Path)
    args = parser.parse_args()
    check(os.name == "nt" and not args.capture.exists(), "Use a current-user Windows runner and a new capture file")
    for option in ("server", "openssl", "node", "runtime_cache", "framework_sources"):
        setattr(args, option, getattr(args, option).resolve(strict=True))
    with tempfile.TemporaryDirectory(prefix="tsukimi-phase07-remote-") as directory:
        run(args, Path(directory).resolve(strict=True))


if __name__ == "__main__":
    main()
