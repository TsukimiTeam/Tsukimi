"""Recheck official fixed runtime metadata using normal TLS; never execute downloads."""

import base64
import datetime
import hashlib
from html.parser import HTMLParser
import json
from pathlib import Path
import urllib.request


ROOT = Path(__file__).resolve().parents[2]


class AssetDigests(HTMLParser):
    def __init__(self):
        super().__init__()
        self.digests = {}

    def handle_starttag(self, tag, attributes):
        fields = dict(attributes)
        if tag == "clipboard-copy":
            label = fields.get("aria-label", "")
            prefix = "Copy to clipboard digest for "
            if label.startswith(prefix):
                self.digests[label[len(prefix):]] = fields.get("value")


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": "Tsukimi-Phase02-Source-Audit", "Accept": "application/json"})
    with urllib.request.urlopen(request, timeout=35) as response:
        data = response.read(4 * 1024 * 1024 + 1)
        if len(data) > 4 * 1024 * 1024:
            raise ValueError("Official metadata exceeds audit limit")
        if not response.url.startswith("https://"):
            raise ValueError("Official metadata redirected away from HTTPS")
        return data


def main():
    manifests = json.loads((ROOT / "manifests/runtimes/reviewed-manifests.json").read_text("utf-8"))
    if isinstance(manifests, dict):
        manifests = manifests["manifests"]
    records = []
    for manifest in manifests:
        provider = manifest["provider"]
        try:
            if provider == "node":
                metadata_url = f"https://nodejs.org/dist/v{manifest['version']}/SHASUMS256.txt"
                data = fetch(metadata_url)
                rows = dict((name.strip().lstrip("*"), digest) for digest, name in
                            (line.split(maxsplit=1) for line in data.decode().splitlines()))
                observed = rows[manifest["source"].rsplit("/", 1)[1]]
                if observed != manifest["integrity"]["sha256"]:
                    raise ValueError("Node official checksum differs from pinned manifest")
                signature = fetch(metadata_url + ".sig")
                observation = {"sha256_match": True, "signature_bytes": len(signature),
                               "signature_sha256": hashlib.sha256(signature).hexdigest(),
                               "publisher_signature_verified": False,
                               "signature_limitation": "OpenPGP release-key trust bootstrap is not yet independently audited"}
            elif provider in ("git", "redis_windows"):
                repository = "git-for-windows/git" if provider == "git" else "redis-windows/redis-windows"
                tag = "v2.56.1.windows.2" if provider == "git" else "8.12.1"
                metadata_url = f"https://github.com/{repository}/releases/expanded_assets/{tag}"
                parser = AssetDigests()
                parser.feed(fetch(metadata_url).decode())
                name = manifest["source"].rsplit("/", 1)[1]
                if parser.digests.get(name) != "sha256:" + manifest["integrity"]["sha256"]:
                    raise ValueError("Official GitHub asset digest differs from pinned manifest")
                observation = {"asset": name, "tag": tag, "sha256_match": True, "size_rechecked": False}
            elif provider == "pnpm":
                metadata_url = f"https://registry.npmjs.org/pnpm/{manifest['version']}"
                metadata = json.loads(fetch(metadata_url))
                integrity = metadata["dist"]["integrity"]
                if integrity != manifest["integrity"]["sha512Sri"]:
                    raise ValueError("npm registry SRI differs from pinned manifest")
                base64.b64decode(integrity.split("-", 1)[1], validate=True)
                observation = {"registry_sri_match": True, "engines": metadata["engines"], "license": metadata["license"]}
            elif provider == "browser":
                metadata_url = f"https://googlechromelabs.github.io/chrome-for-testing/{manifest['version']}.json"
                version = json.loads(fetch(metadata_url))
                asset = next(asset for asset in version["downloads"]["chrome-headless-shell"] if asset["platform"] == "win64")
                if asset["url"] != manifest["source"]:
                    raise ValueError("CfT asset URL differs from reviewed manifest")
                observation = {"official_index_match": True, "revision": version["revision"],
                               "publisher_sha256_available": False, "trust": "Explicit local reviewed signed catalog; not a Google signature"}
            else:
                raise ValueError("Provider metadata audit is not implemented")
            records.append({"provider": provider, "status": "verified_metadata", "url": metadata_url, **observation})
        except Exception as error:
            records.append({"provider": provider, "status": "blocked", "error": type(error).__name__, "reason": str(error)[:300]})
    report = {"date": datetime.datetime.now(datetime.timezone.utc).isoformat(), "records": records}
    print(json.dumps(report, ensure_ascii=False, indent=2))
    if any(record["status"] == "blocked" for record in records):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
