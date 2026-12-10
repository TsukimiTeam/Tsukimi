"""Package optional Windows Server/CLI with their distribution materials."""
import argparse
from pathlib import Path
import stat
import sys
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "apps/desktop/scripts"))
from package_windows import VERSION, read_image, require


def package(images, materials, output):
    require(output.name == f"tsukimi-{VERSION}-windows-x64-tools.zip", "Unexpected tools archive name")
    contents = {name: read_image(images / name, name) for name in ("tsukimi-server.exe", "tsukimi.exe")}
    for name in ("LICENSE", "NOTICE.txt", "THIRD-PARTY-LICENSES.txt", "BUILDING.md"):
        source = materials / name
        require(source.is_file() and not source.is_symlink() and 0 < source.stat().st_size < 8 << 20, "Invalid distribution material")
        contents[name] = source.read_bytes()
    with output.open("xb") as stream, ZipFile(stream, "w") as archive:
        for name, data in contents.items():
            entry = ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
            entry.create_system = 3
            entry.external_attr = (stat.S_IFREG | 0o644) << 16
            archive.writestr(entry, data, compress_type=ZIP_DEFLATED)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("images", "materials", "output"):
        parser.add_argument(f"--{key}", required=True, type=Path)
    package(**vars(parser.parse_args()))
