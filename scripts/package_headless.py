"""Make an unsigned native Linux headless test archive from the locked build."""

import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import struct
import subprocess
import tarfile
import tempfile
import tomllib


ROOT = Path(__file__).resolve().parents[1]
INPUTS = ROOT / "distribution" / "headless"
MACHINES = {"x86_64-unknown-linux-gnu": ("x86_64", 62), "aarch64-unknown-linux-gnu": ("aarch64", 183)}


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def readelf(binary, *args):
    return subprocess.run(["readelf", *args, str(binary)], check=True, stdout=subprocess.PIPE, text=True,
                          timeout=30, env={**os.environ, "LC_ALL": "C"}).stdout


def inspect(binary, target):
    architecture, machine = MACHINES[target]
    require(platform.system() == "Linux" and platform.machine() == architecture,
            "The packaging target requires a matching native Linux runner")
    require(binary.name == "tsukimi-server" and binary.is_file() and os.access(binary, os.X_OK),
            "The packaging input must be the selected executable server binary")
    with binary.open("rb") as source:
        header = source.read(64)
    require(len(header) == 64 and header[:7] == b"\x7fELF\x02\x01\x01", "Expected a little-endian ELF64 executable")
    kind, actual_machine = struct.unpack_from("<HH", header, 16)
    require(kind in {2, 3} and actual_machine == machine, "ELF target does not match the declared native target")
    dynamic = readelf(binary, "--dynamic")
    interpreter = re.search(r"Requesting program interpreter: ([^\]]+)\]", readelf(binary, "--program-headers"))
    needed = sorted(set(re.findall(r"Shared library: \[([^\]]+)\]", dynamic)))
    require(interpreter and "ld-linux" in interpreter[1] and "libc.so.6" in needed,
            "The native GNU test package needs actual glibc linkage evidence")
    require(not any(re.match(r"lib(?:gtk|gdk|webkit|javascriptcore|node)", item, re.I) for item in needed),
            "Unexpected desktop or Node ELF dependency")
    versions = re.findall(r"\bGLIBC_([0-9]+(?:\.[0-9]+)+)\b", readelf(binary, "--version-info"))
    require(versions, "The dynamic image did not expose versioned GLIBC symbols")
    return {"elfMachine": actual_machine, "interpreter": interpreter[1], "needed": needed,
            "highestGlibcSymbol": max(versions, key=lambda value: tuple(map(int, value.split("."))))}


def pack(binary, target, output):
    evidence = inspect(binary, target)
    with (ROOT / "Cargo.toml").open("rb") as manifest:
        version = tomllib.load(manifest)["workspace"]["package"]["version"]
    require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:-[a-z0-9.]+)?", version), "Invalid package version")
    name = f"tsukimi-server-{version}-{target}.tar.gz"
    output.mkdir(mode=0o700, exist_ok=False)
    with tempfile.TemporaryDirectory(prefix="staging-", dir=output) as scratch:
        staging = Path(scratch)
        archive = staging / name
        files = ((binary, "tsukimi-server", 0o755), (INPUTS / "README.md", "README.md", 0o644),
                 (INPUTS / "tsukimi-server.service", "tsukimi-server.service", 0o644),
                 (ROOT / "distribution" / "manager-updates.md", "manager-updates.md", 0o644))
        with archive.open("xb") as target_file, gzip.GzipFile(filename="", mode="wb", fileobj=target_file, mtime=0) as zipped:
            with tarfile.open(fileobj=zipped, mode="w", format=tarfile.USTAR_FORMAT) as tar:
                for path, relative, permissions in sorted(files, key=lambda item: item[1]):
                    with path.open("rb") as source:
                        entry = tarfile.TarInfo(relative)
                        entry.size = os.fstat(source.fileno()).st_size
                        entry.mode = permissions
                        tar.addfile(entry, source)
        with archive.open("rb") as source:
            digest = hashlib.file_digest(source, "sha256").hexdigest()
        evidence.update(name=name, bytes=archive.stat().st_size, sha256=digest, version=version,
                        target=target, unsigned=True, linuxRunner=platform.platform())
        (staging / (name + ".sha256")).write_text(f"{digest}  {name}\n", encoding="ascii")
        (staging / "image-audit.json").write_text(json.dumps(evidence, sort_keys=True) + "\n", encoding="ascii")
        for file in staging.iterdir():
            os.link(file, output / file.name)
    print(json.dumps(evidence, sort_keys=True))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", required=True, type=Path)
    parser.add_argument("--target", required=True, choices=MACHINES)
    parser.add_argument("--output", required=True, type=Path, help="a fresh directory under the operator's staging root")
    args = parser.parse_args()
    pack(args.bin.resolve(strict=True), args.target, args.output)


if __name__ == "__main__":
    main()
