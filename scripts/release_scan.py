"""Report local build-path and private-key markers without printing matched bytes."""

import argparse
import hashlib
from io import BytesIO
import json
from pathlib import Path
import re
import stat
import tarfile
from zipfile import ZipFile


LIMIT = 256 * 1024 * 1024
PRIVATE_KEY = re.compile(rb"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----\r?\n[A-Za-z0-9+/=]{32,}")
PRIVATE_KEY_WIDE = re.compile(rb"-\x00(?:-\x00){4}B\x00E\x00G\x00I\x00N\x00[ A-Z0-9\x00]{0,100}P\x00R\x00I\x00V\x00A\x00T\x00E\x00 \x00K\x00E\x00Y\x00")
TOKEN = re.compile(rb"(?<![A-Za-z0-9_])(?:gh[pousr]_[A-Za-z0-9]{36,}|github_pat_[A-Za-z0-9_]{40,}|AKIA[A-Z0-9]{16})(?![A-Za-z0-9_])")
TEST_FEATURES = (b"TSUKIMI_R3_TEST_FEED", b"TSUKIMI_R3_TEST_PUBLIC_KEY", b"tsukimi-desktop-test-probe:")


def markers(root):
    for label, directory in (("workspacePath", root), ("builderHomePath", Path.home())):
        spelling = str(directory)
        variants = {spelling, spelling.replace("\\", "/"), spelling.replace("\\", "\\\\")}
        yield label, {variant.lower().encode(encoding) for variant in variants for encoding in ("utf-8", "utf-16-le")}


def scan(name, content, path_markers, test_markers=True):
    normalized = content.lower()
    findings = [label for label, needles in path_markers if any(needle in normalized for needle in needles)]
    if PRIVATE_KEY.search(content) or PRIVATE_KEY_WIDE.search(content):
        findings.append("privateKeyPemMarker")
    if TOKEN.search(content):
        findings.append("structuredCredentialMarker")
    if test_markers and any(marker in content or marker.decode("ascii").encode("utf-16-le") in content for marker in TEST_FEATURES):
        findings.append("testBuildMarker")
    return {"name": name, "bytes": len(content), "sha256": hashlib.sha256(content).hexdigest(), "findings": findings}


def payloads(root, artifact):
    metadata = artifact.lstat()
    if (not stat.S_ISREG(metadata.st_mode) or getattr(metadata, "st_file_attributes", 0) & 0x400
            or not 0 < metadata.st_size <= LIMIT):
        raise ValueError("Expected a regular, non-reparsed release file within the scan limit")
    path = artifact.resolve(strict=True)
    name = path.relative_to(root).as_posix()
    with path.open("rb") as stream:
        content = stream.read(LIMIT + 1)
    if len(content) != metadata.st_size:
        raise ValueError("Release file size changed during scanning")
    yield name, content
    if path.suffix.lower() == ".zip":
        with ZipFile(BytesIO(content)) as archive:
            entries = archive.infolist()
            if len(entries) > 100 or sum(entry.file_size for entry in entries) > LIMIT:
                raise ValueError("Release ZIP exceeds scan bounds")
            names = set()
            for entry in entries:
                if (entry.is_dir() or entry.flag_bits & 1 or not re.fullmatch(r"[A-Za-z0-9_.-]+", entry.filename)
                        or entry.filename in (".", "..") or entry.filename.casefold() in names
                        or not stat.S_ISREG(entry.external_attr >> 16)):
                    raise ValueError("Unexpected release ZIP member")
                names.add(entry.filename.casefold())
                yield f"{name}:{entry.filename}", archive.read(entry)
    elif path.name.endswith("-source.tar.gz"):
        with tarfile.open(fileobj=BytesIO(content), mode="r:gz") as archive:
            remaining = LIMIT
            names = set()
            for index, entry in enumerate(archive):
                parts = entry.name.rstrip("/").split("/")
                if (index >= 20000 or entry.name.startswith("/") or "\\" in entry.name
                        or any(part in ("", ".", "..") for part in parts)
                        or not (entry.isfile() or entry.isdir()) or entry.size > remaining
                        or entry.name.casefold() in names):
                    raise ValueError("Unsafe source archive member or expansion budget")
                names.add(entry.name.casefold())
                remaining -= entry.size
                if entry.isfile():
                    with archive.extractfile(entry) as stream:
                        yield f"{name}:{entry.name}", stream.read(entry.size + 1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("artifacts", type=Path, nargs="+")
    options = parser.parse_args()
    root = options.root.resolve(strict=True)
    path_markers = list(markers(root))
    results = [scan(name, content, path_markers, test_markers=not artifact.name.endswith("-source.tar.gz"))
               for artifact in options.artifacts for name, content in payloads(root, artifact)]
    hits = sum(bool(result["findings"]) for result in results)
    with options.output.open("x", encoding="utf8", newline="\n") as output:
        json.dump({"scanned": len(results), "withFindings": hits, "files": results}, output, indent=2, ensure_ascii=False)
        output.write("\n")
    print(f"Scanned {len(results)} file payloads; {hits} with markers requiring review")
    return 2 if hits else 0


if __name__ == "__main__":
    raise SystemExit(main())
