"""Reconcile the reviewed catalog with cached archives and fingerprint their native components."""

import argparse
import base64
import hashlib
import json
from pathlib import Path, PurePosixPath
import stat
import struct
from tarfile import open as open_tar
from zipfile import ZipFile


ROOT = Path(__file__).resolve().parents[1]


def require(condition, message):
    if not condition:
        raise ValueError(message)


def archive_records(path, manifest):
    def inspect(entries, reader):
        names, result = set(), []
        expanded = 0
        for name, length, directory in entries:
            leaf = PurePosixPath(name)
            require("\\" not in name and not leaf.is_absolute() and ".." not in leaf.parts and ":" not in name, "Unexpected archive path")
            require(name.casefold() not in names, "Case-insensitive archive collision")
            names.add(name.casefold())
            require(len(names) <= manifest["maxFiles"] + 4096, "Archive member limit exceeded")
            if directory:
                continue
            expanded += length
            require(expanded <= manifest["maxExpandedBytes"], "Archive byte limit exceeded")
            lower = leaf.name.lower()
            license_record = lower.startswith(("copying", "license", "notice", "about", "copyright")) or "/licenses/" in name.lower()
            native = lower.endswith((".exe", ".dll", ".node", ".wasm", ".pyd"))
            if not (native or license_record):
                continue
            with reader(name) as stream:
                prefix = stream.read(min(4096, length))
                digest = hashlib.sha256(prefix)
                while data := stream.read(1024 * 1024):
                    digest.update(data)
            machine = None
            if prefix.startswith(b"MZ") and len(prefix) >= 64:
                offset = struct.unpack_from("<I", prefix, 60)[0]
                if offset + 6 <= len(prefix) and prefix[offset:offset + 4] == b"PE\0\0":
                    machine = f"0x{struct.unpack_from('<H', prefix, offset + 4)[0]:04x}"
            result.append({"path": name, "role": "native" if native else "license-material", "bytes": length, "sha256": digest.hexdigest(), "peMachine": machine})
        return result

    if manifest["archiveFormat"] == "zip":
        with ZipFile(path) as archive:
            items = archive.infolist()
            require(len(items) <= manifest["maxFiles"] + 4096, "Unexpected ZIP member count")
            require(all(not item.flag_bits & 1 and not stat.S_ISLNK(item.external_attr >> 16) for item in items), "Invalid ZIP options")
            return inspect(((item.filename, item.file_size, item.is_dir()) for item in items), archive.open)
    with open_tar(path, "r:gz") as archive:
        members = archive.getmembers()
        require(all(item.isfile() or item.isdir() for item in members), "Unexpected member kind")
        return inspect(((item.name, item.size, item.isdir()) for item in members), archive.extractfile)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    options = parser.parse_args()
    location = ROOT / "manifests/runtimes"
    envelope = json.loads((location / "catalog.json").read_text("utf8"))
    payload = base64.b64decode(envelope["payload"], validate=True)
    catalog = json.loads(payload)
    require(catalog == json.loads((location / "reviewed-manifests.json").read_text("utf8")), "Reviewed catalog diverges from the signed payload")
    results = []
    for manifest in catalog["manifests"]:
        integrity = manifest["integrity"]
        path = options.cache / (integrity["sha256"] + ".archive")
        require(path.is_file() and path.stat().st_size == manifest["archiveBytes"], "Cached archive size mismatch")
        with path.open("rb") as stream:
            require(hashlib.file_digest(stream, "sha256").hexdigest() == integrity["sha256"], "Cached archive SHA-256 mismatch")
        if integrity.get("sha512Sri"):
            with path.open("rb") as stream:
                sri = "sha512-" + base64.b64encode(hashlib.file_digest(stream, "sha512").digest()).decode("ascii")
            require(sri == integrity["sha512Sri"], "Cached SRI mismatch")
        results.append({"id": manifest["id"], "source": manifest["source"], "digest": integrity["sha256"],
                        "independentPublisherSignatureAsserted": False,
                        "members": archive_records(path, manifest)})
    with options.output.open("x", encoding="utf8", newline="\n") as output:
        json.dump({"signedPayloadSha256": hashlib.sha256(payload).hexdigest(), "archives": results}, output, indent=2)
        output.write("\n")
    print(json.dumps({"archives": len(results), "selectedMembers": sum(len(item["members"]) for item in results)}))
