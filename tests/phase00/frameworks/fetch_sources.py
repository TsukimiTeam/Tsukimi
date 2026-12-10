"""Fetch only public Phase 00 source pins into a new, disposable directory."""

import argparse
import concurrent.futures
import hashlib
import json
import ntpath
import re
import shutil
import stat
import tempfile
import time
import urllib.error
import urllib.request
import zipfile
from pathlib import Path, PurePosixPath


PINS = {
    "trss": ("TimeRainStarSky/Yunzai", "main", "d94cb7f884b13206649b48701b1a9a5d47a2e2f4"),
    "miao": ("yoimiya-kokomi/Miao-Yunzai", "master", "de0971381cc168038e740559be28cf354acf6985"),
    "guoba": ("guoba-yunzai/guoba-plugin", "master", "eab9cb27c0a4af105307568a84fee33ba6413b95"),
    "trss-guoba": ("TimeRainStarSky/Yunzai-Guoba-Plugin", "master", "22f78a71b1d7ed2542be76aa464d3b42fc0f8bed"),
    "icqq": ("TimeRainStarSky/Yunzai-ICQQ-Plugin", "main", "27e1e430beb8157b81db007347ed278e4d63e920"),
    "qqbot": ("TimeRainStarSky/Yunzai-QQBot-Plugin", "main", "8aafca2d1db32d97271503b0c1d3265d99312f2e"),
}
ZIP_SHA256 = {
    "trss": "5d63e0b917be10730fd225fa961d5742aff72ab86362baa2a4fcede4006e68f3",
    "miao": "65ee63771a3359ea9f34e269feedd601fb7016a3bb1deec87c852a36bde097a7",
    "guoba": "138a48512263fbb8cb4cbb4a8776fb20cd4531f1bba81dde21212717cc3e804a",
    "trss-guoba": "6f056d387d6847d5ef1d1bbc4564a475d30cc29eeabf9401f34207f670dde488",
    "icqq": "533396c6482915f54e863a2a798f6421f01dd4360b65ebf41ef6904fc6728f8a",
    "qqbot": "e4ba837edd6cd4088eb90f7da17f84170f4d1e04de76ae008f3d50ccc37bfa4c",
}

MAX_ARCHIVE = 80 * 1024 * 1024
MAX_SOURCE = 16 * 1024 * 1024
MAX_TOTAL = 180 * 1024 * 1024
SOURCE_SUFFIXES = {".js", ".cjs", ".mjs", ".json", ".yaml", ".yml", ".ts", ".md"}


def fetch(target, entry):
    alias, (repo, branch, commit) = entry
    destination = target / alias
    destination.mkdir()
    repo_name = repo.split("/")[1]
    source = f"https://codeload.github.com/{repo}/zip/{commit}"
    digest = hashlib.sha256()
    with tempfile.TemporaryFile() as download:
        request = urllib.request.Request(source, headers={"User-Agent": "Tsukimi-Phase00-PoC"})
        for attempt in range(3):
            try:
                with urllib.request.urlopen(request, timeout=24) as response:
                    while chunk := response.read(128 * 1024):
                        if download.tell() + len(chunk) > MAX_ARCHIVE:
                            raise ValueError(f"{alias} exceeds archive limit")
                        download.write(chunk)
                        digest.update(chunk)
                break
            except (urllib.error.URLError, OSError):
                if attempt == 2:
                    raise
                download.seek(0)
                download.truncate()
                digest = hashlib.sha256()
                time.sleep(1 + attempt)
        size = download.tell()
        if digest.hexdigest() != ZIP_SHA256[alias]:
            raise ValueError(f"{alias} source archive changed; re-audit before use")
        download.seek(0)
        with zipfile.ZipFile(download) as archive:
            items = archive.infolist()
            if not items or len(items) > 16000 or archive.comment.decode("ascii") != commit:
                raise ValueError(f"{alias} archive commit or entry count mismatch")
            total = 0
            for item in items:
                relative = PurePosixPath(item.filename)
                if relative.parts[0] != f"{repo_name}-{commit}":
                    raise ValueError(f"{alias} unexpected source root")
                parts = relative.parts[1:]
                if item.is_dir() or not parts:
                    continue
                if not (relative.suffix.lower() in SOURCE_SUFFIXES or relative.name.startswith("LICENSE")):
                    continue
                if any(part in {".", ".."} or re.search(r'[\\:\x00-\x1f"<>\|\?\*]|[. ]$', part)
                       or ntpath.isreserved(part) for part in parts):
                    raise ValueError(f"{alias} unsupported source path")
                if stat.S_ISLNK(item.external_attr >> 16):
                    continue
                total += item.file_size
                if item.file_size > MAX_SOURCE or total > MAX_TOTAL:
                    raise ValueError(f"{alias} source size limit exceeded")
                path = destination.joinpath(*parts)
                path.parent.mkdir(parents=True, exist_ok=True)
                with path.open("xb") as output:
                    output.write(archive.read(item))
            archive_time = list(items[0].date_time)
    return dict(alias=alias, repository=repo, branch=branch, commit=commit,
                source=source, zipBytes=size, zipSha256=digest.hexdigest(), zipDate=archive_time)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path, help="A new directory for the public sources")
    args = parser.parse_args()
    args.directory.mkdir(parents=True, exist_ok=False)
    if shutil.disk_usage(args.directory).free < (MAX_TOTAL * len(PINS) + 3 * MAX_ARCHIVE):
        raise ValueError("insufficient scratch space for bounded parallel extraction")
    with concurrent.futures.ThreadPoolExecutor(max_workers=3) as pool:
        records = list(pool.map(lambda entry: fetch(args.directory, entry), PINS.items()))
    text = json.dumps(records, indent=2, ensure_ascii=False)
    (args.directory / "source-pins.json").write_text(text + "\n", encoding="utf-8")
    print(text)


if __name__ == "__main__":
    main()
