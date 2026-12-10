import hashlib
import json
import struct
import sys
from pathlib import Path


def inspect(path):
    image = path.read_bytes()
    if image[:6] != b"\x7fELF\x02\x01":
        raise ValueError("expected a little-endian 64-bit ELF")
    machine = struct.unpack_from("<H", image, 18)[0]
    offset = struct.unpack_from("<Q", image, 32)[0]
    stride, count = struct.unpack_from("<HH", image, 54)
    segments = [
        struct.unpack_from("<IIQQQQQQ", image, offset + index * stride)
        for index in range(count)
    ]
    interpreters = []
    needed = []
    for kind, _flags, start, _address, _physical, size, _memory, _align in segments:
        if kind == 3:
            interpreters.append(image[start:start + size].rstrip(b"\0").decode())
        if kind == 2:
            for cursor in range(start, start + size, 16):
                tag, value = struct.unpack_from("<qQ", image, cursor)
                if tag == 0:
                    break
                if tag == 1:
                    needed.append(value)
    print(json.dumps(dict(machine=machine, pt_interp=interpreters, dt_needed_offsets=needed,
                          sha256=hashlib.sha256(image).hexdigest(), size=len(image))))
    if machine != 62 or interpreters or needed:
        raise ValueError("expected static x86_64 Linux probe (no load-time dependencies)")


if __name__ == "__main__":
    inspect(Path(sys.argv[1]))
