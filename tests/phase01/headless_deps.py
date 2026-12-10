"""Audit the selected headless package's actual Cargo dependency closure and native image."""

import argparse
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[2]


def output(args):
    return subprocess.run(args, cwd=ROOT, capture_output=True, text=True, errors="replace", timeout=90,
                          env=dict(os.environ, LC_ALL="C", CARGO_TERM_COLOR="never", CARGO_NET_OFFLINE="true"), check=True).stdout


def pe_imports(binary):
    image = binary.read_bytes()
    pe = struct.unpack_from("<I", image, 60)[0]
    if image[:2] != b"MZ" or image[pe:pe+4] != b"PE\0\0":
        raise ValueError("not a PE image")
    sections = struct.unpack_from("<H", image, pe+6)[0]
    header_size = struct.unpack_from("<H", image, pe+20)[0]
    optional = pe+24
    magic = struct.unpack_from("<H", image, optional)[0]
    directories = optional + {0x20b:112, 0x10b:96}[magic]
    table = optional + header_size
    segments = [struct.unpack_from("<IIII", image, table+40*index+8) for index in range(sections)]

    def offset(rva):
        return next(raw + rva - start for _, start, size, raw in segments if start <= rva < start+size)

    def names(directory, stride, position):
        address, size = struct.unpack_from("<II", image, directories+8*directory)
        result = []
        if address:
            start = offset(address)
            for entry in range(start, start+size, stride):
                pointer = struct.unpack_from("<I", image, entry+position)[0]
                if not pointer:
                    break
                name = offset(pointer)
                result.append(image[name:image.index(b"\0", name, name+256)].decode("ascii"))
        return result
    return sorted(set(names(1, 20, 12) + names(13, 32, 4)), key=str.lower)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", type=Path)
    parser.add_argument("--target", help="Cargo target triple used to build the selected image")
    parser.add_argument("--toolchain", choices=["stable"], help="use installed stable matching rust-toolchain.toml")
    args = parser.parse_args()
    toolchain = ["+stable"] if args.toolchain else []
    target = ["--target", args.target] if args.target else []
    tree = output(["cargo", *toolchain, "tree", "--locked", "--offline", *target, "-p", "tsukimi-server", "--no-default-features",
                   "--features", "headless", "-e", "normal", "--prefix", "none", "--format", "{p}"])
    crates = {line.split()[0] for line in tree.splitlines() if line.strip()}
    forbidden = sorted(name for name in crates if re.match(r"^(?:gtk|gdk|webkit|javascriptcore|tauri|wry|webview2|nodejs|napi(?:-|$))", name, re.I))
    if not {"tsukimi-server", "tsukimi-core", "axum", "sqlx-sqlite"} <= crates or forbidden:
        raise SystemExit("unexpected dependency closure: " + str(forbidden))
    report = {"target": args.target or sys.platform, "runtimeCrates": len(crates), "forbidden": forbidden}
    if sys.platform.startswith("linux"):
        if not args.bin:
            parser.error("Linux native image path required")
        binary = args.bin.resolve(strict=True)
        dynamic = output(["readelf", "-d", str(binary)])
        closure = output(["ldd", str(binary)]) if "(NEEDED)" in dynamic else ""
        if re.search(r"lib(?:gtk|gdk|webkit|javascriptcore|node)|not found", dynamic+closure, re.I):
            raise SystemExit("unexpected or unresolved shared library")
        report["elfDirectLibraries"] = re.findall(r"Shared library: \[([^\]]+)\]", dynamic)
        interpreter = re.search(r"Requesting program interpreter: ([^\]]+)\]", output(["readelf", "-l", str(binary)]))
        report["elfInterpreter"] = interpreter.group(1) if interpreter else None
        if args.target and args.target.endswith("-musl") and (interpreter or report["elfDirectLibraries"]):
            raise SystemExit("the musl candidate unexpectedly requires a dynamic interpreter or shared libraries")
    if sys.platform == "win32" and args.bin:
        imports = pe_imports(args.bin.resolve(strict=True))
        report["directImports"] = imports
        if not imports or any(re.search(r"(?:gtk|webkit|webview|node\.dll)", name, re.I) for name in imports):
            raise SystemExit("unexpected desktop import")
    if sys.platform == "darwin":
        if not args.bin:
            parser.error("macOS native image path required")
        libraries = output(["otool", "-L", str(args.bin.resolve(strict=True))])
        imports = [line.strip().split(" (", 1)[0] for line in libraries.splitlines()[1:]]
        if not imports or any(re.search(r"(?:AppKit|Cocoa|WebKit|JavaScriptCore|libnode)", name, re.I) for name in imports):
            raise SystemExit("unexpected desktop import")
        report["machODirectLibraries"] = imports
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
