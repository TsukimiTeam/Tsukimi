"""Read, verify and inventory the five pinned Phase 00 artifacts; never install them."""

import argparse
import base64
import datetime as dt
import hashlib
import json
from pathlib import Path
import tarfile
import zipfile


REDIS = "Redis-8.12.1-Windows-x64-msys2"
NODE = "node-v24.14.1-win-x64"
CHROME = "chrome-headless-shell-win64"
ARTIFACTS = {
    REDIS + ".zip": (
        "4483fe095a9c72f1f2cded83e219a35e24d54edd2b5e36b25474823b5ba92723",
        "GitHub release asset SHA-256",
        [f"{REDIS}/{name}" for name in ("redis-server.exe", "redis-cli.exe", "msys-2.0.dll", "redis.conf")],
    ),
    NODE + ".zip": (
        "6e50ce5498c0cebc20fd39ab3ff5df836ed2f8a31aa093cecad8497cff126d70",
        "Node release SHASUMS256",
        [f"{NODE}/{name}" for name in ("node.exe", "npm.cmd", "node_modules/npm/bin/npm-cli.js", "LICENSE")],
    ),
    "MinGit-2.56.1.2-64-bit.zip": (
        "e9a9cad9be796c049d2bf709aadb728d85615011675b8e0c67548bda66f30d28",
        "GitHub release asset SHA-256",
        ["cmd/git.exe", "ucrt64/bin/git.exe", "usr/bin/sh.exe", "etc/gitconfig", "LICENSE.txt"],
    ),
    "pnpm-10.32.1.tgz": (
        "9b943b94bc8f55efb993aad8e44b538e6b091e60a9e4a944dcde869855f233e3",
        "npm registry SHA-512 SRI; SHA-256 is locally measured",
        ["package/package.json", "package/bin/pnpm.cjs", "package/dist/pnpm.cjs", "package/LICENSE"],
    ),
    CHROME + ".zip": (
        "8d16d67cab7cd6a45a90af8cb56446c02afad7e5d6f2e3741f026054607b7de8",
        "locally measured SHA-256; Google Storage MD5 is only a transport checksum",
        [f"{CHROME}/{name}" for name in ("chrome-headless-shell.exe", "LICENSE.headless_shell",
                                          "ABOUT", "headless_lib_data.pak")],
    ),
}
SRI = "pwaTjw6JrBRWtlY+q07fHR+vM2jRGR/FxZeQ6W3JGORFarLmfWE94QQ9LoyB+HMD5rQNT/7KnfFe8a1Wc0jyvg=="
CHROME_MD5 = "MSfO2bXw+HQOxSciGdR7FQ=="


def require(condition, description):
    if not condition:
        raise ValueError(description)


def digest(path, algorithm):
    with path.open("rb") as source:
        return hashlib.file_digest(source, algorithm).digest()


def inspect(directory):
    for name, (expected, provenance, required) in ARTIFACTS.items():
        archive = directory / name
        require(archive.stat().st_size <= 150 * 1024 * 1024, f"Size limit: {name}")
        observed = digest(archive, "sha256").hex()
        require(observed == expected, f"SHA-256 mismatch: {name}")
        result = {"artifact": name, "bytes": archive.stat().st_size, "sha256": observed, "verification": provenance}
        if name.endswith(".tgz"):
            encoded = base64.b64encode(digest(archive, "sha512")).decode()
            require(encoded == SRI, "pnpm registry SRI mismatch")
            result["registry_sri"] = "sha512-" + encoded
            with tarfile.open(archive, "r:gz") as package:
                members = package.getmembers()
                require(len(members) <= 3000 and sum(entry.size for entry in members) <= 128 * 1024 * 1024,
                        "pnpm archive limits exceeded")
                require(all(package.getmember(entry).isfile() for entry in required), "pnpm member missing")
                with package.extractfile("package/package.json") as manifest:
                    data = json.load(manifest)
                require(data["name"] == "pnpm" and data["version"] == "10.32.1", "Unexpected npm package")
                result.update(members=len(members), bin=data["bin"], license=data["license"], engines=data["engines"])
        else:
            with zipfile.ZipFile(archive) as package:
                members = package.infolist()
                require(len(members) <= 8192 and sum(entry.file_size for entry in members) <= 1024**3,
                        "ZIP limits exceeded")
                require(all(not package.getinfo(entry).is_dir() for entry in required), "ZIP member missing")
                require(package.testzip() is None, "ZIP CRC mismatch")
                result["members"] = len(members)
            if name == CHROME + ".zip":
                checksum = base64.b64encode(digest(archive, "md5")).decode()
                require(checksum == CHROME_MD5, "Google Storage transport checksum mismatch")
                result["google_storage_md5"] = checksum
        result["observed_entries"] = required
        print(json.dumps(result), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="Directory holding all five official archives")
    print(json.dumps({"check": "started", "date": dt.datetime.now().astimezone().isoformat(timespec="seconds")}))
    inspect(parser.parse_args().directory)
