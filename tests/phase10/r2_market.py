"""Exercise the real market APIs against an isolated production owner and public community index."""

import argparse
import json
import socketserver
import tempfile
import threading
from pathlib import Path

import framework_defaults as harness


class DenyTrialProxy(socketserver.BaseRequestHandler):
    def handle(self):
        self.request.settimeout(5)
        with self.request.makefile("rb", buffering=0) as headers:
            request = headers.readline(256).split()
            if len(request) != 3 or request[0] != b"CONNECT" or request[1] not in (b"github.com:443", b"gitee.com:443"):
                return
            for _ in range(24):
                if headers.readline(4096) == b"\r\n":
                    break
            else:
                return
            self.server.requests.append(request[1].decode("ascii"))
            self.request.sendall(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")


def run(server, parent):
    with tempfile.TemporaryDirectory(prefix="月见 R2 market ", dir=parent) as temp:
        base = Path(temp).resolve(strict=True)
        assert base.parent == parent
        root = base / "private owner"
        check = harness.check
        with harness.isolated_owner(server, root, base / "owner.log") as (_, client):
            for channel in ["github", "gitee"]:
                source = next(item for item in client.request("GET", "plugins/market/sources")["items"] if item["id"] == "community")
                client.request("PUT", "plugins/market/sources", {**{name: source[name] for name in ("id", "kind", "location", "branch", "enabled", "ttlSeconds")}, "channel": channel, "confirmed": True})
                request = {"sourceId": "community", "confirmed": True}
                task_id = client.request("POST", "plugins/market/sync", request, status=202)["taskId"]
                second = client.request("POST", "plugins/market/sync", request, status=202)["taskId"]
                check(second == task_id, "Concurrent button requests did not join the active task")
                done, stages = harness.INSTANCE.PREVIOUS.terminal(client, task_id, timeout=230)
                source = next(item for item in client.request("GET", "plugins/market/sources")["items"] if item["id"] == "community")
                check(done["state"] == "succeeded", json.dumps(done["error"]))
                check(len(source["documents"]) == 5 and source["count"] > 4 and source["error"] is None, "Incomplete index")
                harness.outcome("market_synced", channel=channel, task_id=task_id, count=source["count"], stages=stages, documents=source["documents"])
            results = client.request("GET", "plugins/market?search=miao-plugin&limit=20")
            candidate = next(item for item in results["items"] if (item["coordinate"] or {}).get("repository") == "https://github.com/yoimiya-kokomi/miao-plugin")
            pin = candidate["id"]
            client.request("PUT", "plugins/market/personal", {"url": candidate["coordinate"]["repository"], "javascript": False, "name": "personal alias", "description": "", "categories": ["local"], "confirmed": True})
            client.request("PUT", "plugins/market/preferences", {"id": pin, "favorite": True, "personalTrust": True, "note": "local test"})
            merged = client.request("GET", f"plugins/market/items/{pin}")
            check(merged["personalTrust"] and merged["trust"]["state"] == "unverified" and {row["source"] for row in merged["origins"]} == {"community", "personal"}, "Personal metadata granted trust or lost provenance")
            documents = [(item["file"], item["sha256"], item["syncedAt"]) for item in source["documents"]]
            settings = client.request("GET", "network/settings")
            with socketserver.ThreadingTCPServer(("127.0.0.1", 0), DenyTrialProxy) as proxy:
                proxy.daemon_threads = True
                proxy.requests = []
                worker = threading.Thread(target=proxy.serve_forever, daemon=True)
                worker.start()
                try:
                    trial_settings = json.loads(json.dumps(settings))
                    trial_settings["manager"].setdefault("sourceProxies", {})["github"] = {"mode": "manual", "endpoint": {"url": f"http://127.0.0.1:{proxy.server_address[1]}", "credentialId": None}}
                    client.request("PUT", "network/settings", trial_settings)
                    client.request("PUT", "plugins/market/sources", {**{name: source[name] for name in ("id", "kind", "location", "branch", "enabled", "ttlSeconds")}, "channel": "auto", "confirmed": True})
                    task_id = client.request("POST", "plugins/market/sync", {"sourceId": "community", "confirmed": True}, status=202)["taskId"]
                    failed, _ = harness.INSTANCE.PREVIOUS.terminal(client, task_id, timeout=80)
                    after = next(item for item in client.request("GET", "plugins/market/sources")["items"] if item["id"] == "community")
                    check(failed["state"] == "failed" and len(proxy.requests) == 3 and set(proxy.requests) == {"github.com:443", "gitee.com:443"}, f"Offline fallback did not stay within three real CONNECT attempts: {proxy.requests}; {failed.get('error')}")
                    check(documents == [(item["file"], item["sha256"], item["syncedAt"]) for item in after["documents"]] and after["error"], "Failed refresh changed a valid cache or omitted the failure")
                    harness.outcome("market_offline_retained", attempts=proxy.requests, categories=5, cache_unchanged=True)
                finally:
                    client.request("PUT", "network/settings", settings)
                    proxy.shutdown()
                    worker.join(timeout=8)
        with harness.isolated_owner(server, root, base / "reopened.log") as (_, client):
            first = client.request("GET", "plugins/market?type=javascript&limit=12")
            second = client.request("GET", f"plugins/market?type=javascript&limit=12&after={first['cursor']}")
            check(first["hasMore"] and len({item["id"] for item in first["items"] + second["items"]}) == 24, "Persistent pagination repeated a plugin")
            harness.outcome("market_reopened", cached_javascript=True, merged_id=pin, local_favorite=client.request("GET", f"plugins/market/items/{pin}")["favorite"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", type=Path, required=True)
    parser.add_argument("--temp-parent", type=Path, required=True)
    args = parser.parse_args()
    run(args.server.resolve(strict=True), args.temp_parent.resolve(strict=True))
