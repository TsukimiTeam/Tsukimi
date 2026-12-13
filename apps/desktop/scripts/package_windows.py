import argparse
import hashlib
import json
import os
from pathlib import Path
import stat
import struct
import tomllib
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo


DESKTOP = "tsukimi-desktop.exe"
DAEMON = "tsukimi-daemon.exe"
MARKER = "tsukimi.portable"
MANIFEST = "manifest.json"
FILES = (DESKTOP, DAEMON, MARKER, "README.txt")
NOTICE_FILES = ("NOTICE.txt", "THIRD-PARTY-LICENSES.txt")
LIMIT = 128 * 1024 * 1024
FORMAT = "tsukimi.windows.portable-test.v1"
RELEASE_FORMAT = "tsukimi.windows.portable.v1"
PROJECT_ROOT = Path(__file__).resolve().parents[3]
PROJECT_LICENSE = PROJECT_ROOT / "LICENSE"
VERSION = tomllib.loads((Path(__file__).parents[1] / "Cargo.toml").read_text("utf8"))["package"]["version"]
TESTER_PREVIEWS = json.loads((PROJECT_ROOT / "distribution/tester-previews.json").read_text("utf8"))
README = """Tsukimi（月见） Windows x64 本机测试包 / Local smoke package

未签名，非发布产物。当前用户运行，要求 Windows 已有 WebView2 Runtime。
解压到可写的本地目录，保留 tsukimi.portable 与两个 EXE 同级。
通过菜单停止实例及后台，再迁移整个目录。不要与正在运行的旧副本混用。

Unsigned, not for distribution. Requires an existing Windows WebView2 Runtime.
Extract to a writable local directory; keep tsukimi.portable beside both EXEs.
Stop the managed instances and daemon before moving the directory.
This ZIP does not install WebView2, managed runtimes, or services.
""".encode("utf8")

RELEASE_README = """Tsukimi（月见） Windows x64 / Portable edition

未进行 Authenticode 签名。Windows 可能显示未知发布者提示。
需要 WebView2 Runtime。将完整 ZIP 解压到可写目录，运行 tsukimi-desktop.exe。
保留 tsukimi.portable 与 EXE 同级；迁移前从菜单停止实例及后台。
卸载程序或移走程序不等于删除用户数据。请备份整个 data 目录。

Unsigned: Windows may show an unknown-publisher warning. Requires WebView2 Runtime.
Extract the entire ZIP to a writable directory and run tsukimi-desktop.exe.
Keep tsukimi.portable beside the executables. Stop instances and the daemon before moving.
Back up the entire data directory before upgrades or migration.
Source and build instructions: https://github.com/TsukimiTeam/Tsukim
Tsukimi is licensed GPL-3.0-only; see LICENSE and the third-party notices.
"""

if VERSION in TESTER_PREVIEWS:
    RELEASE_README += f"""
{VERSION} 未签名测试预览，请先安装微软 Visual C++ Redistributable x64。
Use a separate test data directory. The preview needs Microsoft's x64 Visual C++ Redistributable:
https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist
"""

RELEASE_README = RELEASE_README.encode("utf8")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def image_kind(payload):
    require(len(payload) >= 64 and payload[:2] == b"MZ", "expected a PE executable")
    offset = struct.unpack_from("<I", payload, 60)[0]
    require(64 <= offset <= len(payload) - 24 and payload[offset:offset + 4] == b"PE\0\0", "invalid PE header")
    machine, _, _, _, _, optional_size, characteristics = struct.unpack_from("<HHIIIHH", payload, offset + 4)
    require(machine == 0x8664 and characteristics & 0x0002 and not characteristics & 0x2000,
            "expected a Windows x64 executable, not a DLL")
    require(2 <= optional_size <= len(payload) - offset - 24 and
            struct.unpack_from("<H", payload, offset + 24)[0] == 0x20B, "expected a PE32+ executable")


def read_image(path, filename):
    path = path.absolute()
    require(path.name == filename and path.resolve(strict=True) == path, "use a normal expected build output")
    metadata = path.lstat()
    require(stat.S_ISREG(metadata.st_mode) and not getattr(metadata, "st_file_attributes", 0) & 0x400,
            "build output must be a regular, non-reparsed file")
    with path.open("rb") as stream:
        observed = os.fstat(stream.fileno())
        require((observed.st_dev, observed.st_ino) == (metadata.st_dev, metadata.st_ino),
                "build output changed before read")
        payload = stream.read(LIMIT + 1)
    require(0 < len(payload) <= LIMIT, "executable size exceeds package bounds")
    image_kind(payload)
    return payload


def checksum(payload):
    return hashlib.sha256(payload).hexdigest()


def manifest(payloads, release=False):
    return {"format": RELEASE_FORMAT if release else FORMAT, "version": VERSION, "platform": "windows-x64", "testOnly": not release,
            "files": {name: {"bytes": len(payloads[name]), "sha256": checksum(payloads[name])}
                      for name in (*FILES, *NOTICE_FILES, "LICENSE") if name in payloads}}


def notice_documents(directory):
    root = directory.absolute()
    require(root.resolve(strict=True) == root and root.is_dir(), "Expected a normal notice directory")
    for name in NOTICE_FILES:
        file = root / name
        metadata = file.lstat()
        require(stat.S_ISREG(metadata.st_mode) and metadata.st_nlink == 1
                and not getattr(metadata, "st_file_attributes", 0) & 0x400
                and 0 < metadata.st_size <= 8 << 20, "Invalid notice input")
        with file.open("rb") as stream:
            opened = os.fstat(stream.fileno())
            require((opened.st_dev, opened.st_ino) == (metadata.st_dev, metadata.st_ino), "Notice input changed")
            data = stream.read((8 << 20) + 1)
            require(len(data) == metadata.st_size, "Notice size changed")
        yield name, data


def package(desktop, daemon, output, notices_dir=None, release=False):
    output = output.absolute()
    suffix = "" if release else "-test"
    require(output.name == f"tsukimi-{VERSION}-windows-x64-portable{suffix}.zip", "use the expected versioned ZIP name")
    require(not release or notices_dir is not None, "Release layout requires third-party notices")
    require(output.parent.resolve(strict=True) == output.parent, "output parent is not a normal directory")
    payloads = {DESKTOP: read_image(desktop, DESKTOP), DAEMON: read_image(daemon, DAEMON), MARKER: b"", "README.txt": RELEASE_README if release else README}
    if notices_dir is not None:
        payloads.update(notice_documents(notices_dir))
    if release:
        payloads["LICENSE"] = PROJECT_LICENSE.read_bytes()
    description = manifest(payloads, release)
    payloads[MANIFEST] = (json.dumps(description, indent=2, sort_keys=True) + "\n").encode("utf8")
    with output.open("xb") as stream, ZipFile(stream, "w", allowZip64=False) as archive:
        for name, payload in payloads.items():
            member = ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
            member.create_system = 3
            member.external_attr = (stat.S_IFREG | 0o644) << 16
            archive.writestr(member, payload, compress_type=ZIP_DEFLATED, compresslevel=6)
    with output.open("rb") as stream:
        archive_hash = hashlib.file_digest(stream, "sha256").hexdigest()
    return {"archive": output.name, "archiveSha256": archive_hash, **description}


def checked_payloads(archive_path):
    with ZipFile(archive_path, "r") as archive:
        members = archive.infolist()
        require([entry.filename for entry in members] in ([*FILES, MANIFEST], [*FILES, *NOTICE_FILES, MANIFEST], [*FILES, *NOTICE_FILES, "LICENSE", MANIFEST]),
                "unexpected package members")
        payloads = {}
        for member in members:
            maximum = LIMIT if member.filename in (DESKTOP, DAEMON) else (8 << 20) if member.filename in (*NOTICE_FILES, "LICENSE") else 16 * 1024
            require(stat.S_ISREG(member.external_attr >> 16) and member.compress_type == ZIP_DEFLATED
                    and not member.flag_bits & 1 and member.file_size <= maximum, "unexpected package member type or size")
            with archive.open(member) as stream:
                payload = stream.read(maximum + 1)
                require(len(payload) == member.file_size, "invalid package member size")
                payloads[member.filename] = payload
        description = json.loads(payloads[MANIFEST])
        release = description.get("format") == RELEASE_FORMAT
        require(not release or all(name in payloads for name in (*NOTICE_FILES, "LICENSE")), "Release notices missing")
        require(description == manifest(payloads, release), "portable file checksum or inventory mismatch")
        require(payloads[MARKER] == b"" and payloads["README.txt"] == (RELEASE_README if release else README), "unexpected marker or instructions")
        if release:
            require(payloads["LICENSE"] == PROJECT_LICENSE.read_bytes(), "Project license mismatch")
        for name in (DESKTOP, DAEMON):
            image_kind(payloads[name])
        return payloads


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Create an unsigned Windows x64 portable smoke package without replacing files.")
    parser.add_argument("--desktop", type=Path, required=True)
    parser.add_argument("--daemon", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--notices-dir", type=Path)
    parser.add_argument("--release", action="store_true", help="Use distribution layout; does not certify release readiness")
    options = parser.parse_args()
    print(json.dumps(package(options.desktop, options.daemon, options.output, options.notices_dir, options.release), sort_keys=True))
