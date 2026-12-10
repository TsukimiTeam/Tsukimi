import argparse
import base64
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tarfile
import time
import zipfile


ARTIFACTS = [
    ("node-24-14-1-win-x64", "node", "24.14.1", "node-v24.14.1-win-x64.zip", 36358527,
     "6e50ce5498c0cebc20fd39ab3ff5df836ed2f8a31aa093cecad8497cff126d70",
     "https://nodejs.org/dist/v24.14.1/node-v24.14.1-win-x64.zip", "node-v24.14.1-win-x64",
     {"node": "node.exe", "npm": "node_modules/npm/bin/npm-cli.js"}, "Node release SHASUMS256",
     "https://nodejs.org/dist/v24.14.1/SHASUMS256.txt", "MIT and bundled third-party licenses", ["LICENSE"], "v24.14.1"),
    ("git-2-56-1-windows-2-win-x64", "git", "2.56.1.windows.2", "MinGit-2.56.1.2-64-bit.zip", 52686313,
     "e9a9cad9be796c049d2bf709aadb728d85615011675b8e0c67548bda66f30d28",
     "https://github.com/git-for-windows/git/releases/download/v2.56.1.windows.2/MinGit-2.56.1.2-64-bit.zip", None,
     {"git": "cmd/git.exe"}, "GitHub release asset SHA-256",
     "https://github.com/git-for-windows/git/releases/expanded_assets/v2.56.1.windows.2",
     "Git GPL-2.0-only and bundled component licenses", ["LICENSE.txt", "usr/share/licenses"],
     "730154c22e58a84361cf27e1c3a7fdfaee756f69"),
    ("pnpm-10-32-1-node", "pnpm", "10.32.1", "pnpm-10.32.1.tgz", 4534444,
     "9b943b94bc8f55efb993aad8e44b538e6b091e60a9e4a944dcde869855f233e3",
     "https://registry.npmjs.org/pnpm/-/pnpm-10.32.1.tgz", "package", {"pnpm": "bin/pnpm.cjs"},
     "npm registry SHA-512 SRI; SHA-256 locally measured after SRI validation",
     "https://registry.npmjs.org/pnpm/10.32.1", "MIT and bundled third-party licenses", ["LICENSE"],
     "eaae772717d3d36903960af125a2a2ff9d34fe09"),
    ("redis-windows-8-12-1-msys2-win-x64", "redis_windows", "8.12.1", "Redis-8.12.1-Windows-x64-msys2.zip", 16071001,
     "4483fe095a9c72f1f2cded83e219a35e24d54edd2b5e36b25474823b5ba92723",
     "https://github.com/redis-windows/redis-windows/releases/download/8.12.1/Redis-8.12.1-Windows-x64-msys2.zip",
     "Redis-8.12.1-Windows-x64-msys2", {"redis_server": "redis-server.exe", "redis_cli": "redis-cli.exe"},
     "GitHub release asset SHA-256", "https://github.com/redis-windows/redis-windows/releases/expanded_assets/8.12.1",
     "Redis RSALv2/SSPLv1/AGPLv3 choice; MSYS2 and bundled DLL licenses require per-file review", [],
     "f6a763819d0fac4ea8dafcb6aee4f12eff0781a6"),
    ("browser-cft-158-0-8127-107-win-x64", "browser", "158.0.8127.107", "chrome-headless-shell-win64.zip", 129064493,
     "8d16d67cab7cd6a45a90af8cb56446c02afad7e5d6f2e3741f026054607b7de8",
     "https://storage.googleapis.com/chrome-for-testing-public/158.0.8127.107/win64/chrome-headless-shell-win64.zip",
     "chrome-headless-shell-win64", {"browser": "chrome-headless-shell.exe"},
     "Explicitly reviewed local SHA-256; not a publisher checksum or signature",
     "https://googlechromelabs.github.io/chrome-for-testing/known-good-versions-with-downloads.json",
     "Google Chrome terms and bundled third-party licenses", ["ABOUT", "LICENSE.headless_shell"], "1727472"),
]
SRI = "sha512-pwaTjw6JrBRWtlY+q07fHR+vM2jRGR/FxZeQ6W3JGORFarLmfWE94QQ9LoyB+HMD5rQNT/7KnfFe8a1Wc0jyvg=="


def review(cache):
    manifests = []
    timestamp = int(time.time())
    for identifier, provider, version, name, size, expected, source, prefix, entries, provenance, evidence, license_text, notices, revision in ARTIFACTS:
        archive = cache / name
        snapshot = archive.read_bytes()
        if len(snapshot) != size or hashlib.sha256(snapshot).hexdigest() != expected:
            raise ValueError(f"Previously reviewed archive no longer matches: {name}")
        if provider == "pnpm":
            observed_sri = "sha512-" + base64.b64encode(hashlib.sha512(snapshot).digest()).decode()
            if observed_sri != SRI:
                raise ValueError("pnpm registry integrity mismatch")
            with tarfile.open(fileobj=io.BytesIO(snapshot), mode="r:gz") as package:
                members = package.getmembers()
                expanded = sum(member.size for member in members)
                if any(not (member.isfile() or member.isdir()) for member in members):
                    raise ValueError("Reviewed npm artifact contains a nonregular entry")
        else:
            with zipfile.ZipFile(io.BytesIO(snapshot)) as package:
                members = package.infolist()
                expanded = sum(member.file_size for member in members)
                if package.testzip() is not None:
                    raise ValueError("ZIP CRC mismatch")
        manifests.append({
            "schemaVersion": 1, "id": identifier, "provider": provider, "version": version,
            "target": {"os": "any" if provider == "pnpm" else "windows",
                       "arch": "any" if provider == "pnpm" else "x86_64",
                       "abi": "node" if provider == "pnpm" else "windows",
                       "minimumOs": None if provider == "pnpm" else "10.0.17763"},
            "source": source, "mirrors": [], "archiveFormat": "tar_gz" if provider == "pnpm" else "zip",
            "archiveBytes": size, "expandedBytes": expanded, "maxFiles": len(members) + 64,
            "maxExpandedBytes": expanded + 16 * 1024 * 1024, "stripPrefix": prefix, "entrypoints": entries,
            "integrity": {"sha256": expected, "sha512Sri": SRI if provider == "pnpm" else None,
                          "provenance": provenance, "evidenceUrl": evidence, "publisherSignature": None},
            "license": {"summary": license_text, "notices": notices,
                        "reviewStatus": "distribution_blocked_pending_component_audit", "redistributionAllowed": False,
                        "personalOfflineBackupAllowed": True},
            "dependencies": ["node>=18.12.0"] if provider == "pnpm" else [],
            "environment": ["PUPPETEER_EXECUTABLE_PATH", "PUPPETEER_SKIP_DOWNLOAD"] if provider == "browser" else ["PATH"],
            "securityStatus": "reviewed_local_digest" if provider == "browser" else "reviewed_upstream_integrity",
            "reviewedAt": timestamp, "upstreamRevision": revision,
        })
        print(json.dumps({"artifact": name, "verifiedBytes": size, "expandedBytes": expanded,
                          "entries": len(members), "sha256": expected}), flush=True)
    payload = {"schemaVersion": 1, "sequence": 1, "channel": "development-reviewed",
               "issuedAt": timestamp, "expiresAt": timestamp + 180 * 86400, "manifests": manifests}
    signer = """
const crypto = require('node:crypto');
const fs = require('node:fs');
const payload = fs.readFileSync(0);
const keys = crypto.generateKeyPairSync('ed25519');
const publicKey = keys.publicKey.export({type:'spki',format:'der'}).subarray(-32).toString('hex');
const signature = crypto.sign(null,payload,keys.privateKey).toString('base64');
process.stdout.write(JSON.stringify({publicKey,signature,payload:payload.toString('base64')}));
"""
    result = subprocess.run(["node", "-e", signer], input=json.dumps(payload, separators=(",", ":")).encode(),
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=True)
    signed = json.loads(result.stdout)
    key_id = "tsukimi-local-review-2026-12-08"
    workspace = Path(__file__).resolve().parents[2]
    destination = workspace / "manifests" / "runtimes"
    destination.mkdir(parents=True, exist_ok=True)
    (destination / "catalog.json").write_text(json.dumps({"keyId": key_id, "payload": signed["payload"],
                                                       "signature": signed["signature"]}, indent=2) + "\n", encoding="utf-8")
    (destination / "trust.json").write_text(json.dumps({"schemaVersion": 1, "keys": [{"id": key_id,
        "publicKey": signed["publicKey"], "firstSequence": 1, "lastSequence": 1,
        "notBefore": timestamp, "notAfter": timestamp + 180 * 86400, "channel": "development-reviewed"}]}, indent=2) + "\n", encoding="utf-8")
    (destination / "reviewed-manifests.json").write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    print("real_ed25519_catalog_signed=true; private_key_was_memory_only=true; production_identity=false")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("cache", type=Path)
    review(parser.parse_args().cache.resolve(strict=True))
