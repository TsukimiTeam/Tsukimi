import argparse
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parent
MUSL = "x86_64-unknown-linux-musl"


def main():
    arguments = argparse.ArgumentParser(description="Build and exercise only the Phase 00 probe.")
    arguments.add_argument("--musl", action="store_true", help="also inspect an installed x86_64 musl target")
    args = arguments.parse_args()
    with tempfile.TemporaryDirectory(prefix="tsukimi-headless-") as temp:
        env = dict(os.environ, CARGO_TARGET_DIR=temp, CARGO_NET_OFFLINE="true", CARGO_TERM_COLOR="never")

        def redact(text):
            for value, label in ((temp, "<temporary-target>"), (str(ROOT), "<probe-root>"),
                                 (str(Path.home()), "<user-home>"), (sys.executable, "<python>")):
                text = text.replace(value, label)
            return text

        def execute(command, quiet=False, command_env=None):
            print("+", redact(" ".join(command)), flush=True)
            result = subprocess.run(command, cwd=ROOT, env=env if command_env is None else command_env, capture_output=True,
                                    encoding="utf-8", errors="replace", timeout=360)
            text = redact(result.stdout + result.stderr)
            if not quiet or result.returncode:
                print(text.rstrip(), flush=True)
            result.check_returncode()
            return result.stdout

        print("host:", platform.system(), platform.release(), platform.machine(), flush=True)
        execute(["rustc", "-vV"])
        execute(["cargo", "fmt", "--all", "--", "--check"])
        execute(["cargo", "clippy", "--all-targets", "--locked", "--", "-D", "warnings"])
        execute(["cargo", "test", "--locked", "--", "--nocapture"])
        execute(["cargo", "run", "--locked", "--quiet"])
        if sys.platform.startswith("linux"):
            readelf = shutil.which("readelf")
            ldd = shutil.which("ldd")
            if not readelf or not ldd:
                raise RuntimeError("native Linux link audit requires readelf and ldd")
            execute(["cargo", "build", "--release", "--locked"])
            binary = str(Path(temp, "release", "tsukimi-headless-probe"))
            audit_env = dict(env, LC_ALL="C", LANGUAGE="C")
            dynamic = execute([readelf, "-d", binary], command_env=audit_env)
            closure = execute([ldd, binary], command_env=audit_env) if "(NEEDED)" in dynamic else ""
            if re.search(r"lib(?:gtk|gdk|webkit|javascriptcore|node)|not found", dynamic + closure, re.I):
                raise RuntimeError("unexpected or missing native dependency")
            saved_env = env.copy()
            try:
                env["PATH"] = ""
                env.pop("DISPLAY", None)
                env.pop("WAYLAND_DISPLAY", None)
                execute([binary])
            finally:
                env.clear()
                env.update(saved_env)
        targets = [(MUSL, ["--target", MUSL])] if args.musl else []
        for label, flags in [("native", []), *targets]:
            tree = execute(["cargo", "tree", "--locked", "-e", "normal", "--prefix", "none", *flags], quiet=True)
            names = {line.split()[0] for line in tree.splitlines() if line.strip()}
            forbidden = sorted(name for name in names if re.match(r"^(?:gtk|gdk|glib|webkit|javascriptcore|tauri|wry|nodejs)", name))
            print(f"{label}: normal_crates={len(names)} GUI_or_Node_crates={forbidden}", flush=True)
            if forbidden:
                raise RuntimeError("unexpected desktop dependency")
        if args.musl:
            env["CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER"] = "rust-lld"
            env["CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS"] = "-C linker-flavor=ld.lld"
            execute(["cargo", "build", "--locked", "--release", "--target", MUSL])
            binary = Path(temp, MUSL, "release", "tsukimi-headless-probe")
            execute([sys.executable, "inspect_elf.py", str(binary)])


if __name__ == "__main__":
    main()
