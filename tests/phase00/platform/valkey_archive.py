import hashlib
import io
import json
import re
import struct
import tarfile
from pathlib import PurePosixPath

from upstreams import fetch


RELEASE = "https://valkey.io/download/releases/v9-2-1/"
ARCHIVE = "https://download.valkey.io/releases/valkey-9.2.1-jammy-x86_64.tar.gz"
CHECKSUM = "https://download.valkey.io/releases/valkey-9.2.1-jammy-x86_64.tar.gz.sha256"


def elf_info(image):
    if image[:6] != b"\x7fELF\x02\x01":
        raise ValueError("not little-endian ELF64")
    machine = struct.unpack_from("<H", image, 18)[0]
    offset = struct.unpack_from("<Q", image, 32)[0]
    stride, count = struct.unpack_from("<HH", image, 54)
    segments = [struct.unpack_from("<IIQQQQQQ", image, offset + index * stride) for index in range(count)]
    interp = next(image[row[2]:row[2] + row[5]].rstrip(b"\0").decode() for row in segments if row[0] == 3)
    dynamic = next(row for row in segments if row[0] == 2)
    tags = [struct.unpack_from("<qQ", image, pos) for pos in range(dynamic[2], dynamic[2] + dynamic[5], 16)]
    strtab = next(value for tag, value in tags if tag == 5)
    segment = next(row for row in segments if row[0] == 1 and row[3] <= strtab < row[3] + row[5])
    strings = segment[2] + strtab - segment[3]
    libraries = []
    for tag, value in tags:
        if tag == 1:
            start = strings + value
            libraries.append(image[start:image.index(b"\0", start)].decode())
    return {"machine": machine, "interpreter": interp, "direct_needed": libraries}


def main():
    expected = re.search(rb"\b[0-9a-fA-F]{64}\b", fetch(CHECKSUM))
    archive = fetch(ARCHIVE, limit=90 * 1024 * 1024)
    digest = hashlib.sha256(archive).hexdigest()
    if not expected or digest != expected[0].decode().lower():
        raise ValueError("archive digest did not match official checksum")
    found = {}
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r|gz") as package:
        expanded = 0
        for count, member in enumerate(package, start=1):
            expanded += member.size
            if count > 4000 or expanded > 320 * 1024 * 1024:
                raise ValueError("archive inspection budget exceeded")
            name = PurePosixPath(member.name)
            if name.name in ("valkey-server", "valkey-cli") and member.isfile():
                found[member.name] = elf_info(package.extractfile(member).read())
    if not any(PurePosixPath(name).name == "valkey-server" and meta["machine"] == 62 for name, meta in found.items()):
        raise ValueError("x86_64 valkey-server not found")
    print(json.dumps(dict(url=ARCHIVE, bytes=len(archive), sha256=digest, official_digest_match=True,
                          elf=found, execution="not run on Windows"), indent=2))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError) as error:
        print(json.dumps(dict(release=RELEASE, archive=ARCHIVE, checksum=CHECKSUM,
                              result="blocked", error=str(error))))
        raise SystemExit(1)
