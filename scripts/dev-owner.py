"""Start a real development owner in a new root; never reuse or delete an existing project."""

import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]


def executable(directory, name):
    file = (directory / (name + (".exe" if os.name == "nt" else ""))).resolve(strict=True)
    if not file.is_file():
        raise ValueError("Build the executable described in docs/BUILD.md first")
    return file


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("daemon", "web", "desktop"))
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target/debug")
    parser.add_argument("--desktop-dir", type=Path, default=ROOT / "apps/desktop/target/debug")
    args = parser.parse_args()
    source = executable(args.bin_dir, "tsukimi-server" if args.mode == "web" else "tsukimi-daemon")
    desktop = executable(args.desktop_dir, "tsukimi-desktop") if args.mode == "desktop" else None
    directory = Path(tempfile.mkdtemp(prefix="tsukimi-dev-")).resolve(strict=True)
    data = directory / "owner"
    if desktop:
        shutil.copy2(source, directory / source.name)
        source = Path(shutil.copy2(desktop, directory / desktop.name))
    command = [str(source), "--data-dir", str(data)]
    if args.mode == "web":
        command.extend(["--host", "127.0.0.1", "--port", "0"])
    print(f"development_data_dir={data}", flush=True)
    print("This directory is not deleted automatically. Never use a production credential here.", flush=True)
    if args.mode == "desktop":
        print("Use the native stop-and-exit menu to shut down the owner; exiting only the GUI preserves it.", flush=True)
    else:
        print("Ctrl+C requests normal owner shutdown. Web listens only on the printed loopback origin.", flush=True)
    with subprocess.Popen(command, cwd=directory) as child:
        try:
            return child.wait()
        except KeyboardInterrupt:
            return child.wait()


if __name__ == "__main__":
    raise SystemExit(main())
