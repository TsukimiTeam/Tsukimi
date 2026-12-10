"""Install only the pinned Windows x64 SQLite addon in a fresh Phase 00 scratch tree."""

import argparse
import hashlib
import io
import json
import tarfile
import urllib.request
from pathlib import Path


SOURCE = "https://github.com/TryGhost/node-sqlite3/releases/download/v6.0.1/sqlite3-v6.0.1-napi-v6-win32-x64.tar.gz"
ARCHIVE_HASH = "e0bbbb6e43b45378e6d6e2c5cc096e61e4c8932dbc2d2c9c08b8e3aaa80c9adf"
ADDON_HASH = "5e1d1275e126c3fc584bcf5752fbf747bff89454bfcf8bc76c982b24e7815057"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("scratch", type=Path)
    args = parser.parse_args()
    scratch = args.scratch.resolve(strict=True)
    pins = json.loads((scratch / "source-pins.json").read_text(encoding="utf-8"))
    if not any(item.get("commit") == "de0971381cc168038e740559be28cf354acf6985" for item in pins):
        raise ValueError("expected Phase 00 scratch only")
    lock = json.loads((scratch / "package-lock.json").read_text(encoding="utf-8"))
    if lock.get("name") != "tsukimi-phase00-framework-probe-deps":
        raise ValueError("not a Phase 00 dependency installation")
    root = (scratch / "node_modules" / "sqlite3").resolve(strict=True)
    if root != scratch / "node_modules" / "sqlite3":
        raise ValueError("unexpected SQLite package path")
    dest = root / "build" / "Release" / "node_sqlite3.node"
    if dest.resolve() != dest or dest.exists():
        raise ValueError("expected an empty non-linked native addon destination")
    with urllib.request.urlopen(SOURCE, timeout=30) as response:
        data = response.read(4 * 1024 * 1024 + 1)
    if len(data) > 4 * 1024 * 1024 or hashlib.sha256(data).hexdigest() != ARCHIVE_HASH:
        raise ValueError("wrong SQLite archive")
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
        members = [item for item in archive.getmembers() if item.isfile()]
        if len(members) != 1 or members[0].name.removeprefix("./") != "build/Release/node_sqlite3.node":
            raise ValueError("wrong SQLite archive layout")
        if members[0].size > 12 * 1024 * 1024:
            raise ValueError("oversized addon")
        addon = archive.extractfile(members[0]).read()
    if hashlib.sha256(addon).hexdigest() != ADDON_HASH:
        raise ValueError("wrong SQLite binary")
    dest.parent.mkdir(parents=True, exist_ok=True)
    with dest.open("xb") as handle:
        handle.write(addon)
    print(f"sqlite3@6.0.1 archiveSha256={ARCHIVE_HASH} addonSha256={ADDON_HASH}")


if __name__ == "__main__":
    main()
