import argparse
import hashlib
from io import BytesIO
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import tarfile
import zipfile

from package_windows import PROJECT_LICENSE, DAEMON, DESKTOP, checksum, notice_documents, read_image, require


DESKTOP_ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-pc-windows-msvc"
LIMIT = 128 * 1024 * 1024
NSIS_PLUGIN = Path("NSIS-plugins/nsis_tauri_utils-0.6.1")
TOOL_PINS = {
    "cli-2.13.0.tgz": "045adb1463fbe88cba468c32dc5cb8e9a33b39c5a8b62a030ae4b01fededcc3c",
    "tauri-apps-cli-win32-x64-msvc-2.13.0.tgz": "4b2dfe24538c94b13d47d3758c88d0a2769989c0e816169be5df808d8cd9f3e9",
    "nsis-3.13.zip": "ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8",
    "nsis_tauri_utils.zip": "83aede92017ac290a7f2bd606b01950cab2c0e88093d5f2dc9d2ae83bd94db96",
}


def read_pinned(directory, name):
    path = directory / name
    metadata = path.lstat()
    require(stat.S_ISREG(metadata.st_mode) and not metadata.st_file_attributes & 0x400,
            f"Refusing non-regular archive: {name}")
    with path.open("rb") as stream:
        payload = stream.read(LIMIT + 1)
    require(0 < len(payload) <= LIMIT and hashlib.sha256(payload).hexdigest() == TOOL_PINS[name],
            f"Installer tool digest mismatch: {name}")
    return payload


def output_member(destination, name, content, seen):
    parts = name.split("/")
    require("\\" not in name and all(part not in ("", ".", "..") and not os.path.isreserved(part) for part in parts),
            f"Unsafe installer tool path: {name}")
    folded = name.casefold()
    require(folded not in seen, f"Duplicate installer tool path: {name}")
    seen.add(folded)
    path = destination.joinpath(*parts)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("xb") as stream:
        stream.write(content)


def unzip(payload, destination):
    with zipfile.ZipFile(BytesIO(payload)) as archive:
        entries = archive.infolist()
        require(0 < len(entries) <= 2048 and sum(entry.file_size for entry in entries) <= LIMIT,
                "Installer ZIP exceeds expansion budget")
        seen = set()
        for entry in entries:
            mode = entry.external_attr >> 16
            require(not entry.flag_bits & 1 and not entry.external_attr & 0x400 and not stat.S_ISLNK(mode),
                    "Installer ZIP contains a protected or linked entry")
            if not entry.is_dir():
                output_member(destination, entry.filename, archive.read(entry), seen)


def untar(payload, destination):
    with tarfile.open(fileobj=BytesIO(payload), mode="r:gz") as archive:
        seen = set()
        remaining = LIMIT
        for index, entry in enumerate(archive):
            require(index < 64 and entry.name.startswith("package/") and entry.isfile()
                    and 0 <= entry.size <= remaining, "Unexpected installer CLI TAR entry")
            remaining -= entry.size
            with archive.extractfile(entry) as stream:
                output_member(destination, entry.name.removeprefix("package/"), stream.read(entry.size + 1), seen)


def stage(downloads, desktop, daemon, output, notices_dir=None, release=False):
    require(not release or notices_dir is not None, "Release layout requires notices")
    require(os.name == "nt", "Use a native Windows x64 packaging host")
    downloads = downloads.absolute()
    require(downloads.resolve(strict=True) == downloads, "Use a normal local tool directory")
    output = output.absolute()
    require(output.parent.resolve(strict=True) == output.parent and output.parent == DESKTOP_ROOT / "target",
            "Use a new directory immediately below the desktop target directory")
    assets = {name: read_pinned(downloads, name) for name in TOOL_PINS}
    gui, owner = read_image(desktop, DESKTOP), read_image(daemon, DAEMON)
    output.mkdir(exist_ok=False)
    cargo = output / "cargo"
    release_dir = cargo / TARGET / "release"
    release_dir.mkdir(parents=True)
    (release_dir / DESKTOP).write_bytes(gui)
    sidecars = output / "sidecars"
    sidecars.mkdir()
    sidecar = Path(DAEMON).stem
    (sidecars / f"{sidecar}-{TARGET}.exe").write_bytes(owner)
    unpacked = output / "tools"
    unzip(assets["nsis-3.13.zip"], unpacked)
    unzip(assets["nsis_tauri_utils.zip"], cargo / ".tauri" / NSIS_PLUGIN)
    npm = output / "node_modules" / "@tauri-apps"
    untar(assets["cli-2.13.0.tgz"], npm / "cli")
    untar(assets["tauri-apps-cli-win32-x64-msvc-2.13.0.tgz"], npm / "cli-win32-x64-msvc")
    config = json.loads((DESKTOP_ROOT / "tauri.nsis.conf.json").read_text("utf8"))
    config["bundle"]["externalBin"] = [(sidecars / sidecar).as_posix()]
    if notices_dir is not None:
        notices = output / "notice-inputs"
        notices.mkdir()
        resources = {}
        for name, data in notice_documents(notices_dir):
            source = notices / name
            with source.open("xb") as stream:
                stream.write(data)
            resources[source.as_posix()] = name
        if release:
            source = notices / "LICENSE"
            source.write_bytes(PROJECT_LICENSE.read_bytes())
            resources[source.as_posix()] = "LICENSE"
            config["bundle"]["windows"]["webviewInstallMode"] = {"type": "downloadBootstrapper", "silent": False}
        config["bundle"]["resources"] = resources
    overlay = output / "nsis.stage.conf.json"
    overlay.write_text(json.dumps(config, ensure_ascii=False) + "\n", encoding="utf8")
    return {"testOnly": not release, "cliScript": str(npm / "cli" / "tauri.js"), "cargoTargetDir": str(cargo),
            "nsisPath": str(unpacked / "nsis-3.13"), "overlay": str(overlay), "tools": TOOL_PINS,
            "application": {DESKTOP: checksum(gui), DAEMON: checksum(owner)}}


def bundle(staged, node):
    node = node.absolute()
    require(node.name.lower() == "node.exe" and node.resolve(strict=True) == node and node.is_file(),
            "Select a regular, local Node executable for the pinned bundler")
    environment = dict(os.environ, CARGO_NET_OFFLINE="true", RUSTUP_AUTO_INSTALL="0",
                       CARGO_TARGET_DIR=staged["cargoTargetDir"], NSIS_PATH=staged["nsisPath"])
    for variable in ("NODE_OPTIONS", "NODE_PATH"):
        environment.pop(variable, None)
    subprocess.run([node, staged["cliScript"], "bundle", "--target", TARGET, "--config", staged["overlay"],
                    "--bundles", "nsis", "--no-sign", "--no-binary-patching", "--ci"], cwd=DESKTOP_ROOT,
                   env=environment, timeout=300, check=True, stdout=sys.stderr)
    bundle_dir = Path(staged["cargoTargetDir"]) / TARGET / "release/bundle/nsis"
    installers = list(bundle_dir.glob("*_x64-setup.exe"))
    require(len(installers) == 1, "Expected one Windows x64 test installer")
    installer = installers[0]
    require(installer.resolve(strict=True) == installer and installer.is_file(), "Unexpected installer path")
    with installer.open("rb") as stream:
        byte_count = os.fstat(stream.fileno()).st_size
        require(0 < byte_count <= LIMIT and stream.read(2) == b"MZ", "Unexpected installer image")
        stream.seek(0)
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    return {**staged,
            "installer": {"path": str(installer), "bytes": byte_count, "sha256": digest}}


def main():
    parser = argparse.ArgumentParser(description="Stage pinned Windows x64 tools and optionally build an unsigned test installer")
    for key in ("downloads", "desktop", "daemon", "output"):
        parser.add_argument(f"--{key}", type=Path, required=True)
    parser.add_argument("--bundle-with-node", type=Path, metavar="NODE_EXE")
    parser.add_argument("--notices-dir", type=Path)
    parser.add_argument("--release", action="store_true")
    arguments = vars(parser.parse_args())
    node = arguments.pop("bundle_with_node")
    staged = stage(**arguments)
    print(json.dumps(bundle(staged, node) if node else staged))


if __name__ == "__main__":
    main()
